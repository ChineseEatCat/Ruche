//! Mode soutenance : vérification de l'adresse locale du projet, puis affichage en plein écran.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use tauri::{AppHandle, Manager};

use crate::projects::find;

/// `http://hôte:port/chemin` → (hôte, port, chemin). Adresses https non prises en charge.
fn split_url(url: &str) -> Option<(String, u16, String)> {
    let rest = url.strip_prefix("http://")?;
    let (authority, path) = rest.split_once('/').map_or((rest, "/".to_string()), |(a, p)| (a, format!("/{p}")));
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, p.parse().ok()?),
        None => (authority, 80),
    };
    (!host.is_empty()).then(|| (host.to_string(), port, path))
}

/// Code HTTP renvoyé par l'adresse locale du projet (premier chargement : jusqu'à 30 s, le temps du cache).
#[tauri::command(async)]
pub fn project_http_check(app: AppHandle, id: String) -> Result<u16, String> {
    let p = find(&app, &id)?;
    let url = p.local_url.ok_or("aucune adresse locale dans la fiche du projet")?;
    let (host, port, path) = split_url(&url).ok_or("adresse locale en http:// uniquement")?;
    let addr = (host.as_str(), port).to_socket_addrs().map_err(|e| format!("{host} : {e}"))?.next().ok_or("adresse introuvable")?;
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).map_err(|_| format!("{url} ne répond pas"))?;
    s.set_read_timeout(Some(Duration::from_secs(30))).map_err(|e| e.to_string())?;
    write!(s, "GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: Ruche\r\nConnection: close\r\n\r\n").map_err(|e| e.to_string())?;
    let mut head = [0u8; 64];
    let n = s.read(&mut head).map_err(|_| format!("{url} ne répond pas à temps"))?;
    // HTTP/1.1 200 OK
    String::from_utf8_lossy(&head[..n]).split(' ').nth(1).and_then(|c| c.parse().ok()).ok_or_else(|| "réponse HTTP illisible".into())
}

/// Ouvre l'adresse locale en plein écran, dans une fenêtre Edge sans barre d'adresse ni onglets
/// (profil séparé : ni favoris ni extensions à l'écran). Alt+F4 pour la fermer.
#[tauri::command(async)]
pub fn project_present(app: AppHandle, id: String) -> Result<(), String> {
    let p = find(&app, &id)?;
    let url = p.local_url.filter(|u| u.starts_with("http://") || u.starts_with("https://")).ok_or("aucune adresse locale dans la fiche du projet")?;
    let profile = app.path().app_data_dir().map_err(|e| e.to_string())?.join("soutenance");
    Command::new(edge()?)
        .arg(format!("--app={url}"))
        .arg("--start-fullscreen")
        .arg("--no-first-run")
        .arg(format!("--user-data-dir={}", profile.display()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Navigateur Chromium installé : Edge, sinon Chrome, sinon Brave (même ligne de commande pour les trois).
fn edge() -> Result<PathBuf, String> {
    let exes = [r"Microsoft\Edge\Application\msedge.exe", r"Google\Chrome\Application\chrome.exe", r"BraveSoftware\Brave-Browser\Application\brave.exe"];
    exes.iter()
        .flat_map(|exe| ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"].iter().filter_map(move |v| std::env::var_os(v).map(|d| PathBuf::from(d).join(exe))))
        .find(|p| p.is_file())
        .ok_or_else(|| "aucun navigateur trouvé (Edge, Chrome ou Brave)".into())
}

/// Chemin de page à capturer : `/`, `/login`, `/produits?page=2`… (rien qui sorte de l'adresse du projet).
fn valid_page(path: &str) -> bool {
    path.starts_with('/') && !path.starts_with("//") && path.len() <= 200 && path.chars().all(|c| c.is_ascii_graphic() && c != '\\')
}

/// `/` → `accueil`, `/admin/users?x=1` → `admin-users-x-1`.
fn capture_name(path: &str) -> String {
    let slug: String = path.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    let slug = slug.split('-').filter(|s| !s.is_empty()).collect::<Vec<_>>().join("-");
    if slug.is_empty() { "accueil".into() } else { slug.chars().take(60).collect() }
}

/// Noms de fichier des pages, sans doublon : `/admin/users` et `/admin-users` donneraient le même.
fn capture_names(pages: &[String]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for page in pages {
        let base = capture_name(page);
        let mut name = base.clone();
        let mut n = 2;
        while names.contains(&name) {
            name = format!("{base}-{n}");
            n += 1;
        }
        names.push(name);
    }
    names
}

/// Captures d'écran des pages du projet (Edge sans fenêtre) dans `docs/captures` : pour le README, le dossier
/// écrit ou le zip du rendu. Ordinateur (1440×900) et, en option, téléphone (390×844). Renvoie les fichiers créés.
#[tauri::command(async)]
pub fn project_screenshots(app: AppHandle, id: String, pages: Vec<String>, mobile: bool) -> Result<Vec<String>, String> {
    let p = find(&app, &id)?;
    let base = p.local_url.filter(|u| u.starts_with("http://") || u.starts_with("https://")).ok_or("aucune adresse locale dans la fiche du projet")?;
    if pages.is_empty() || pages.len() > 20 || !pages.iter().all(|x| valid_page(x)) {
        return Err("pages invalides : une par ligne, commençant par /".into());
    }
    let edge = edge()?;
    let dir = PathBuf::from(&p.path).join(r"docs\captures");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let profile = app.path().app_data_dir().map_err(|e| e.to_string())?.join("captures");
    let sizes: &[(&str, &str)] = if mobile { &[("", "1440,900"), ("-mobile", "390,844")] } else { &[("", "1440,900")] };
    let mut done = Vec::new();
    for (page, name) in pages.iter().zip(capture_names(&pages)) {
        let url = format!("{}{page}", base.trim_end_matches('/'));
        for (suffix, size) in sizes {
            let file = dir.join(format!("{name}{suffix}.png"));
            let _ = std::fs::remove_file(&file);
            // ponytail: pas de délai max ; --virtual-time-budget laisse 5 s aux scripts de la page avant la capture
            let out = Command::new(&edge)
                .args(["--headless=new", "--disable-gpu", "--hide-scrollbars", "--no-first-run", "--virtual-time-budget=5000"])
                .arg(format!("--user-data-dir={}", profile.display()))
                .arg(format!("--window-size={size}"))
                .arg(format!("--screenshot={}", file.display()))
                .arg(&url)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .map_err(|e| e.to_string())?;
            if !file.is_file() {
                return Err(format!("capture de {url} impossible (code {:?})", out.status.code()));
            }
            done.push(file.strip_prefix(&p.path).unwrap_or(&file).to_string_lossy().to_string());
        }
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert_eq!(split_url("http://mon-projet.test/"), Some(("mon-projet.test".into(), 80, "/".into())));
        assert_eq!(split_url("http://localhost:8000"), Some(("localhost".into(), 8000, "/".into())));
        assert_eq!(split_url("http://localhost/mon-projet/public"), Some(("localhost".into(), 80, "/mon-projet/public".into())));
        assert_eq!(split_url("https://exemple.fr"), None);
    }

    #[test]
    fn capture_pages() {
        assert!(valid_page("/") && valid_page("/produits?page=2") && !valid_page("//evil.com") && !valid_page("login") && !valid_page("/a b"));
        assert_eq!(capture_name("/"), "accueil");
        assert_eq!(capture_name("/Admin/users?x=1"), "admin-users-x-1");
        let pages = ["/admin/users", "/admin-users", "/admin/users/"].map(String::from);
        assert_eq!(capture_names(&pages), ["admin-users", "admin-users-2", "admin-users-3"]);
    }
}
