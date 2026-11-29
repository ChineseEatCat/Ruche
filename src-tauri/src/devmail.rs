//! Boîte mail de dev : petit serveur SMTP sur 127.0.0.1:1025 qui garde les mails envoyés par les projets
//! (inscription, mot de passe oublié…) au lieu de les envoyer. `MAILER_DSN=smtp://localhost:1025`.
//!
//! Écoute uniquement en local, sans authentification ni TLS ; mails rangés en `.eml` dans `devmail/`.

use std::fs;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mail_parser::{Address, MessageParser, MimeHeaders};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

pub const PORT: u16 = 1025;
const MAX_MAILS: usize = 200;
const MAX_SIZE: usize = 25 * 1024 * 1024;

#[derive(Default)]
pub struct DevMail {
    stop: Mutex<Option<Arc<AtomicBool>>>,
}

fn dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("devmail"))
}

#[tauri::command]
pub fn devmail_status(app: AppHandle) -> bool {
    app.state::<DevMail>().stop.lock().unwrap().is_some()
}

#[tauri::command]
pub fn devmail_start(app: AppHandle) -> Result<(), String> {
    let handle = app.clone();
    let state = handle.state::<DevMail>();
    let mut running = state.stop.lock().unwrap();
    if running.is_some() {
        return Ok(());
    }
    let listener = TcpListener::bind(("127.0.0.1", PORT)).map_err(|_| format!("port {PORT} déjà utilisé (Mailpit, MailHog… déjà lancé ?)"))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let folder = dir(&app)?;
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let stop = Arc::new(AtomicBool::new(false));
    *running = Some(stop.clone());
    std::thread::spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((stream, _)) => {
                    let (app, folder) = (app.clone(), folder.clone());
                    std::thread::spawn(move || {
                        // Mails gardés même si la connexion finit en erreur (délai dépassé d'un worker qui la garde ouverte)
                        let mut saved = Vec::new();
                        let _ = session(stream, &folder, &mut saved);
                        for file in saved {
                            prune(&folder);
                            if let Some(m) = summary(&file) {
                                let _ = app.emit_to("main", "devmail", m);
                            }
                        }
                    });
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(150)),
                Err(_) => std::thread::sleep(Duration::from_millis(500)),
            }
        }
    });
    Ok(())
}

#[tauri::command]
pub fn devmail_stop(app: AppHandle) {
    if let Some(stop) = app.state::<DevMail>().stop.lock().unwrap().take() {
        stop.store(true, Ordering::Relaxed);
    }
}

/// Dialogue SMTP minimal (HELO/EHLO, MAIL, RCPT, DATA, RSET, NOOP, QUIT). Fichiers enregistrés ajoutés à `saved`.
fn session(stream: TcpStream, folder: &Path, saved: &mut Vec<PathBuf>) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(60)))?;
    let mut w = stream.try_clone()?;
    let mut r = BufReader::new(stream);
    w.write_all(b"220 ruche ESMTP\r\n")?;
    loop {
        let mut buf = Vec::new();
        if r.by_ref().take(4096).read_until(b'\n', &mut buf)? == 0 {
            break;
        }
        let cmd = String::from_utf8_lossy(&buf).trim().to_ascii_uppercase();
        let verb = cmd.split_whitespace().next().unwrap_or_default();
        let reply: &[u8] = match verb {
            "EHLO" => b"250-ruche\r\n250-SIZE 26214400\r\n250 8BITMIME\r\n",
            "HELO" => b"250 ruche\r\n",
            "MAIL" | "RCPT" | "RSET" | "NOOP" => b"250 OK\r\n",
            "DATA" => {
                w.write_all(b"354 Fin avec <CRLF>.<CRLF>\r\n")?;
                match read_data(&mut r)? {
                    Some(data) => {
                        saved.push(save(folder, &data)?);
                        b"250 OK\r\n"
                    }
                    None => b"552 Message trop gros\r\n",
                }
            }
            "QUIT" => {
                w.write_all(b"221 Au revoir\r\n")?;
                break;
            }
            _ => b"502 Commande non prise en charge\r\n",
        };
        w.write_all(reply)?;
    }
    // Fermeture propre (FIN) : sans elle, Windows peut couper par un RST avant que le client lise « 221 »
    let _ = w.shutdown(std::net::Shutdown::Write);
    Ok(())
}

/// Corps du message jusqu'à la ligne `.` ; points doublés retirés. None si trop gros.
fn read_data(r: &mut impl BufRead) -> std::io::Result<Option<Vec<u8>>> {
    let mut out = Vec::new();
    let mut too_big = false;
    loop {
        let mut line = Vec::new();
        if r.by_ref().take(1 << 20).read_until(b'\n', &mut line)? == 0 {
            return Err(ErrorKind::UnexpectedEof.into());
        }
        if line == b".\r\n" || line == b".\n" {
            break;
        }
        let line = if line.starts_with(b"..") { &line[1..] } else { &line[..] };
        if out.len() + line.len() > MAX_SIZE {
            too_big = true;
        } else {
            out.extend_from_slice(line);
        }
    }
    Ok((!too_big).then_some(out))
}

static SEQ: AtomicU32 = AtomicU32::new(0);

fn save(folder: &Path, data: &[u8]) -> std::io::Result<PathBuf> {
    let ms = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
    let file = folder.join(format!("{ms}-{}.eml", SEQ.fetch_add(1, Ordering::Relaxed) % 1000));
    fs::write(&file, data)?;
    Ok(file)
}

/// Mails du dossier, du plus récent au plus ancien.
fn files(folder: &Path) -> Vec<PathBuf> {
    let mut list: Vec<PathBuf> = fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| valid_id(&name(p))).collect();
    list.sort_by_key(|p| std::cmp::Reverse(name(p).split('-').next().and_then(|t| t.parse::<u128>().ok()).unwrap_or(0)));
    list
}

/// Derniers mails (résumé et début du texte), pour `ruche agent mails`.
pub(crate) fn latest(folder: &Path, n: usize) -> Vec<serde_json::Value> {
    files(folder)
        .into_iter()
        .take(n)
        .filter_map(|f| {
            let s = summary(&f)?;
            let data = fs::read(&f).ok()?;
            let text = MessageParser::default().parse(&data).and_then(|m| m.body_text(0).map(|t| t.chars().take(3000).collect::<String>()));
            Some(serde_json::json!({ "summary": s, "text": text }))
        })
        .collect()
}

fn prune(folder: &Path) {
    for old in files(folder).into_iter().skip(MAX_MAILS) {
        let _ = fs::remove_file(old);
    }
}

fn name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// `1732190000000-3.eml`
fn valid_id(id: &str) -> bool {
    id.strip_suffix(".eml").and_then(|s| s.split_once('-')).is_some_and(|(a, b)| !a.is_empty() && !b.is_empty() && a.chars().chain(b.chars()).all(|c| c.is_ascii_digit()))
}

fn addresses(a: Option<&Address>) -> String {
    a.map(|a| a.iter().map(|x| match (x.name(), x.address()) {
        (Some(n), Some(m)) => format!("{n} <{m}>"),
        (n, m) => n.or(m).unwrap_or_default().to_string(),
    }).collect::<Vec<_>>().join(", "))
    .unwrap_or_default()
}

#[derive(Serialize, Clone)]
pub struct MailSummary {
    id: String,
    from: String,
    to: String,
    subject: String,
    /// Réception (ms).
    time: u64,
    size: u64,
}

fn summary(file: &Path) -> Option<MailSummary> {
    let id = name(file);
    let data = fs::read(file).ok()?;
    let m = MessageParser::default().parse(&data)?;
    Some(MailSummary {
        time: id.split('-').next()?.parse().ok()?,
        id,
        from: addresses(m.from()),
        to: addresses(m.to()),
        subject: m.subject().unwrap_or("(sans objet)").to_string(),
        size: data.len() as u64,
    })
}

#[tauri::command(async)]
pub fn devmail_list(app: AppHandle) -> Result<Vec<MailSummary>, String> {
    Ok(files(&dir(&app)?).iter().filter_map(|f| summary(f)).collect())
}

#[derive(Serialize)]
pub struct MailDetail {
    #[serde(flatten)]
    summary: MailSummary,
    html: Option<String>,
    text: Option<String>,
    /// Liens http(s) du mail (lien de confirmation, de réinitialisation…).
    links: Vec<String>,
    attachments: Vec<(String, u64)>,
    /// Source brute (200 premiers Ko).
    raw: String,
}

/// Liens http(s) d'un texte ou d'un HTML (`&amp;` décodé), sans doublons.
fn links(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (i, _) in text.match_indices("http") {
        let rest = &text[i..];
        if !(rest.starts_with("http://") || rest.starts_with("https://")) {
            continue;
        }
        let end = rest.find(|c: char| c.is_whitespace() || "\"'<>()[]".contains(c)).unwrap_or(rest.len());
        let url = rest[..end].replace("&amp;", "&").trim_end_matches(['.', ',', ';']).to_string();
        if url.len() > 10 && !out.contains(&url) && out.len() < 30 {
            out.push(url);
        }
    }
    out
}

#[tauri::command(async)]
pub fn devmail_get(app: AppHandle, id: String) -> Result<MailDetail, String> {
    if !valid_id(&id) {
        return Err("mail inconnu".into());
    }
    let file = dir(&app)?.join(&id);
    let data = fs::read(&file).map_err(|_| "mail introuvable".to_string())?;
    let m = MessageParser::default().parse(&data).ok_or("mail illisible")?;
    let html = m.body_html(0).map(|s| s.into_owned());
    let text = m.body_text(0).map(|s| s.into_owned());
    let found = links(&format!("{} {}", html.as_deref().unwrap_or_default(), text.as_deref().unwrap_or_default()));
    let attachments = m.attachments().map(|a| (a.attachment_name().unwrap_or("pièce jointe").to_string(), a.len() as u64)).collect();
    Ok(MailDetail {
        summary: summary(&file).ok_or("mail illisible")?,
        html,
        text,
        links: found,
        attachments,
        raw: String::from_utf8_lossy(&data[..data.len().min(200 * 1024)]).into_owned(),
    })
}

/// Supprime un mail, ou tous si `id` est absent.
#[tauri::command(async)]
pub fn devmail_delete(app: AppHandle, id: Option<String>) -> Result<(), String> {
    let folder = dir(&app)?;
    match id {
        Some(id) if valid_id(&id) => fs::remove_file(folder.join(id)).map_err(|e| e.to_string()),
        Some(_) => Err("mail inconnu".into()),
        None => {
            files(&folder).into_iter().for_each(|f| drop(fs::remove_file(f)));
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vrai dialogue SMTP sur une socket : le mail arrive dans le dossier, points doublés retirés.
    #[test]
    fn smtp_dialog() {
        let folder = std::env::temp_dir().join(format!("ruche-devmail-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let f2 = folder.clone();
        let server = std::thread::spawn(move || {
            let mut saved = Vec::new();
            session(listener.accept().unwrap().0, &f2, &mut saved).unwrap();
            saved
        });
        let mut c = TcpStream::connect(addr).unwrap();
        let mail = "From: Ruche <app@exemple.fr>\r\nTo: noann@exemple.fr\r\nSubject: =?UTF-8?B?UsOpaW5pdGlhbGlzYXRpb24=?=\r\n\
                    Content-Type: text/html; charset=utf-8\r\n\r\n<a href=\"http://mon-projet.test/reset?t=1&amp;u=2\">Lien</a>\r\n..point\r\n";
        write!(c, "EHLO test\r\nMAIL FROM:<app@exemple.fr>\r\nRCPT TO:<noann@exemple.fr>\r\nDATA\r\n{mail}.\r\nQUIT\r\n").unwrap();
        let mut replies = String::new();
        let mut chunk = [0u8; 512];
        while let Ok(n @ 1..) = c.read(&mut chunk) {
            replies.push_str(&String::from_utf8_lossy(&chunk[..n]));
        }
        let saved = server.join().unwrap();
        assert!(replies.starts_with("220") && replies.contains("354") && replies.contains("221"), "{replies}");
        assert_eq!(saved.len(), 1);
        let s = summary(&saved[0]).unwrap();
        assert_eq!(s.subject, "Réinitialisation");
        assert_eq!(s.from, "Ruche <app@exemple.fr>");
        let body = fs::read_to_string(&saved[0]).unwrap();
        assert!(body.contains("\r\n.point") && !body.contains("..point"));
        assert_eq!(links(&body), ["http://mon-projet.test/reset?t=1&u=2"]);
        assert!(valid_id(&s.id) && !valid_id("../x.eml"));
        let _ = fs::remove_dir_all(&folder);
    }
}
