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
/// écrit ou le zip du rendu. Page entière, ordinateur (1440 px) et, en option, téléphone (390 px). Renvoie les fichiers créés.
#[tauri::command(async)]
pub fn project_screenshots(app: AppHandle, id: String, pages: Vec<String>, mobile: bool) -> Result<Vec<String>, String> {
    let p = find(&app, &id)?;
    let base = p.local_url.filter(|u| u.starts_with("http://") || u.starts_with("https://")).ok_or("aucune adresse locale dans la fiche du projet")?;
    if pages.is_empty() || pages.len() > 20 || !pages.iter().all(|x| valid_page(x)) {
        return Err("pages invalides : une par ligne, commençant par /".into());
    }
    let dir = PathBuf::from(&p.path).join(r"docs\captures");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let profile = app.path().app_data_dir().map_err(|e| e.to_string())?.join("captures");
    let mut cdp = Cdp::launch(&edge()?, &profile)?;
    let sizes: &[(&str, u32, u32, bool)] = if mobile { &[("", 1440, 900, false), ("-mobile", 390, 844, true)] } else { &[("", 1440, 900, false)] };
    let mut done = Vec::new();
    for (page, name) in pages.iter().zip(capture_names(&pages)) {
        let url = format!("{}{page}", base.trim_end_matches('/'));
        for &(suffix, width, height, phone) in sizes {
            let file = dir.join(format!("{name}{suffix}.png"));
            let png = cdp.full_page(&url, width, height, phone)?;
            std::fs::write(&file, png).map_err(|e| e.to_string())?;
            done.push(file.strip_prefix(&p.path).unwrap_or(&file).to_string_lossy().to_string());
        }
    }
    Ok(done)
}

/// Navigateur sans fenêtre piloté par le protocole DevTools (seul moyen de capturer la page entière),
/// sur 127.0.0.1 et un port choisi par le navigateur ; arrêté avec cette valeur.
struct Cdp {
    _browser: Browser,
    ws: TcpStream,
    id: u64,
    /// Événements reçus (domaines activés : console, erreurs…), vidés par l'appelant.
    events: Vec<serde_json::Value>,
}

/// Navigateur arrêté dès qu'il n'est plus utilisé, même après une erreur.
struct Browser(std::process::Child);

impl Drop for Browser {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Cdp {
    fn launch(browser: &std::path::Path, profile: &std::path::Path) -> Result<Self, String> {
        let port_file = profile.join("DevToolsActivePort");
        let _ = std::fs::remove_file(&port_file);
        let browser = Browser(Command::new(browser)
            .args(["--headless=new", "--disable-gpu", "--hide-scrollbars", "--no-first-run", "--remote-debugging-port=0"])
            .arg(format!("--user-data-dir={}", profile.display()))
            .arg("about:blank")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?);
        // Port écrit par le navigateur une fois prêt
        let port: u16 = (0..75)
            .find_map(|_| {
                std::thread::sleep(Duration::from_millis(200));
                std::fs::read_to_string(&port_file).ok()?.lines().next()?.trim().parse().ok()
            })
            .ok_or("le navigateur sans fenêtre n'a pas démarré")?;
        let list: serde_json::Value = serde_json::from_str(&http_get(port, "/json/list")?).map_err(|e| e.to_string())?;
        let ws_url = list.as_array().and_then(|l| l.iter().find(|t| t["type"] == "page")).and_then(|t| t["webSocketDebuggerUrl"].as_str()).ok_or("onglet du navigateur introuvable")?;
        let path = ws_url.splitn(4, '/').nth(3).map(|p| format!("/{p}")).ok_or("adresse DevTools illisible")?;
        Ok(Cdp { ws: ws_connect(port, &path)?, _browser: browser, id: 0, events: Vec::new() })
    }

    /// Appelle une méthode et attend sa réponse (les événements reçus entre-temps sont ignorés).
    fn call(&mut self, method: &str, params: serde_json::Value) -> Result<serde_json::Value, String> {
        self.id += 1;
        let msg = serde_json::json!({ "id": self.id, "method": method, "params": params }).to_string();
        self.ws.write_all(&ws_frame(msg.as_bytes())).map_err(|e| e.to_string())?;
        loop {
            let reply: serde_json::Value = serde_json::from_slice(&ws_read(&mut self.ws)?).map_err(|e| e.to_string())?;
            if reply["id"] == self.id {
                return match reply.get("error") {
                    Some(e) => Err(format!("{method} : {}", e["message"].as_str().unwrap_or("erreur"))),
                    None => Ok(reply["result"].clone()),
                };
            }
            if reply.get("method").is_some() && self.events.len() < 500 {
                self.events.push(reply);
            }
        }
    }

    /// Ouvre `url` dans un écran de `width` × `height` px, attend le chargement puis 1,5 s pour les scripts.
    fn open(&mut self, url: &str, width: u32, height: u32, mobile: bool) -> Result<(), String> {
        use serde_json::json;
        self.call("Emulation.setDeviceMetricsOverride", json!({ "width": width, "height": height, "deviceScaleFactor": 1, "mobile": mobile }))?;
        let nav = self.call("Page.navigate", json!({ "url": url }))?;
        if let Some(err) = nav["errorText"].as_str().filter(|e| !e.is_empty()) {
            return Err(format!("{url} : {err}"));
        }
        // Chargée, puis 1,5 s pour les scripts et les animations d'arrivée
        for _ in 0..80 {
            let r = self.call("Runtime.evaluate", json!({ "expression": "document.readyState", "returnByValue": true }))?;
            if r["result"]["value"] == "complete" {
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        std::thread::sleep(Duration::from_millis(1500));
        Ok(())
    }

    /// PNG de la page entière (hauteur limitée à 16 000 px), largeur `width`, écran de `height` px.
    fn full_page(&mut self, url: &str, width: u32, height: u32, mobile: bool) -> Result<Vec<u8>, String> {
        use base64::Engine;
        use serde_json::json;
        self.open(url, width, height, mobile)?;
        let metrics = self.call("Page.getLayoutMetrics", json!({}))?;
        let full = metrics["cssContentSize"]["height"].as_f64().or(metrics["contentSize"]["height"].as_f64()).unwrap_or(height as f64);
        let h = full.ceil().clamp(height as f64, 16_000.0);
        let shot = self.call(
            "Page.captureScreenshot",
            json!({ "format": "png", "captureBeyondViewport": true, "clip": { "x": 0, "y": 0, "width": width, "height": h, "scale": 1 } }),
        )?;
        base64::engine::general_purpose::STANDARD.decode(shot["data"].as_str().unwrap_or_default()).map_err(|e| e.to_string())
    }
}
// ---------- Dossier écrit en PDF ----------

/// Section « Captures d'écran » : images de `docs/captures` (adresses file://, page chargée en local).
fn captures_section(dir: &std::path::Path) -> String {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir.join(r"docs\captures"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|f| f.extension().is_some_and(|x| x.eq_ignore_ascii_case("png")))
        .collect();
    files.sort();
    let figures: String = files
        .iter()
        .filter_map(|f| {
            let url = tauri::Url::from_file_path(f).ok()?;
            let name = f.file_stem()?.to_string_lossy().replace('&', "&amp;").replace('<', "&lt;");
            let class = if name.ends_with("-mobile") { " class=\"phone\"" } else { "" };
            Some(format!("<figure{class}><img src=\"{url}\"><figcaption>{name}</figcaption></figure>"))
        })
        .collect();
    if figures.is_empty() {
        return String::new();
    }
    format!("<section class=\"captures\"><h2>Captures d'écran</h2>{figures}</section>")
}

/// Imprime en PDF le dossier préparé par l'interface (`html` : document complet, `<!--captures-->` remplacé par
/// les images de `docs/captures`) dans `docs/dossier.pdf` du projet ; chemin relatif du fichier.
#[tauri::command(async)]
pub fn project_dossier_pdf(app: AppHandle, id: String, html: String) -> Result<String, String> {
    use base64::Engine;
    use serde_json::json;
    let p = find(&app, &id)?;
    let dir = PathBuf::from(&p.path);
    let base = tauri::Url::from_directory_path(&dir).map_err(|_| "dossier du projet invalide")?;
    let html = html
        .replacen("<!--captures-->", &captures_section(&dir), 1)
        .replacen("<head>", &format!("<head><base href=\"{base}\">"), 1);
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let page = data.join("dossier.html");
    std::fs::write(&page, html).map_err(|e| e.to_string())?;
    let url = tauri::Url::from_file_path(&page).map_err(|_| "chemin invalide")?;
    let mut cdp = Cdp::launch(&edge()?, &data.join("captures"))?;
    // A4 à 96 ppp
    cdp.open(url.as_str(), 794, 1123, false)?;
    let footer = "<div style=\"font:9px Segoe UI,sans-serif;width:100%;text-align:center;color:#888\"><span class=\"pageNumber\"></span> / <span class=\"totalPages\"></span></div>";
    let pdf = cdp.call(
        "Page.printToPDF",
        json!({ "printBackground": true, "preferCSSPageSize": true, "displayHeaderFooter": true, "headerTemplate": "<span></span>", "footerTemplate": footer }),
    )?;
    let _ = std::fs::remove_file(&page);
    let bytes = base64::engine::general_purpose::STANDARD.decode(pdf["data"].as_str().unwrap_or_default()).map_err(|e| e.to_string())?;
    let file = dir.join(r"docs\dossier.pdf");
    std::fs::create_dir_all(dir.join("docs")).map_err(|e| e.to_string())?;
    std::fs::write(&file, bytes).map_err(|_| "écriture de docs\\dossier.pdf impossible (fichier ouvert ailleurs ?)".to_string())?;
    Ok(r"docs\dossier.pdf".into())
}

// ---------- Vérification du site du projet ----------

/// Problèmes d'une page du site local.
#[derive(serde::Serialize, Default, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PageReport {
    path: String,
    /// Code HTTP de la page (0 = inconnu).
    status: u16,
    /// Temps de chargement complet.
    ms: u64,
    /// Erreurs JavaScript et ressources introuvables (console).
    errors: Vec<String>,
    broken_images: Vec<String>,
    /// Images sans attribut `alt` (accessibilité).
    missing_alt: u32,
    /// Pages qui ont un lien vers celle-ci (pour retrouver un lien cassé).
    linked_from: Vec<String>,
}

/// Liens que la vérification ne suit jamais : en GET, ils peuvent modifier la base ou fermer la session.
fn risky_link(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    ["delete", "supprim", "remove", "destroy", "logout", "deconnex", "déconnex", "signout", "sign-out", "reset", "drop", "truncate", "/admin/"]
        .iter()
        .any(|w| p.contains(w))
}

/// `http://localhost/projet/produits?page=2#haut` → `/produits?page=2` si l'adresse est dans le site, sinon None.
fn local_path(base: &str, href: &str) -> Option<String> {
    let rest = href.strip_prefix(base.trim_end_matches('/'))?;
    let rest = rest.split('#').next().unwrap_or_default();
    let path = if rest.is_empty() { "/".to_string() } else { rest.to_string() };
    (path.starts_with('/') || path.starts_with('?')).then(|| if path.starts_with('?') { format!("/{path}") } else { path })
}

/// Informations lues dans la page ouverte.
const PAGE_INFO: &str = r#"(() => {
  const nav = performance.getEntriesByType('navigation')[0];
  const imgs = [...document.images];
  return JSON.stringify({
    status: nav ? nav.responseStatus || 0 : 0,
    ms: nav ? Math.round(nav.duration) : 0,
    links: [...document.querySelectorAll('a[href]')].map(a => a.href),
    broken: imgs.filter(i => i.complete && i.naturalWidth === 0 && i.currentSrc).map(i => i.currentSrc),
    missingAlt: imgs.filter(i => !i.hasAttribute('alt')).length,
  });
})()"#;

/// Erreurs de la console : exceptions, `console.error`, ressources introuvables (404…).
fn console_errors(events: &[serde_json::Value]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for e in events {
        let p = &e["params"];
        let text = match e["method"].as_str() {
            Some("Runtime.exceptionThrown") => {
                let d = &p["exceptionDetails"];
                d["exception"]["description"].as_str().or(d["text"].as_str()).map(|t| t.lines().next().unwrap_or(t).to_string())
            }
            Some("Runtime.consoleAPICalled") if p["type"] == "error" => {
                Some(p["args"].as_array().into_iter().flatten().filter_map(|a| a["value"].as_str().or(a["description"].as_str())).collect::<Vec<_>>().join(" "))
            }
            Some("Log.entryAdded") if p["entry"]["level"] == "error" => {
                let entry = &p["entry"];
                Some(match entry["url"].as_str() {
                    Some(url) if !url.is_empty() => format!("{} ({url})", entry["text"].as_str().unwrap_or_default()),
                    _ => entry["text"].as_str().unwrap_or_default().to_string(),
                })
            }
            _ => None,
        };
        if let Some(t) = text.filter(|t| !t.is_empty()) {
            let t: String = t.chars().take(300).collect();
            if !out.contains(&t) {
                out.push(t);
            }
        }
    }
    out
}

/// Parcourt le site local du projet depuis `/` (liens internes, 30 pages au plus) et relève par page :
/// code HTTP, temps de chargement, erreurs de la console, images cassées, images sans `alt`.
/// Les liens qui ressemblent à une action (supprimer, déconnexion…) ne sont jamais suivis.
#[tauri::command(async)]
pub fn project_site_check(app: AppHandle, id: String) -> Result<Vec<PageReport>, String> {
    use serde_json::json;
    let p = find(&app, &id)?;
    let base = p.local_url.filter(|u| u.starts_with("http://") || u.starts_with("https://")).ok_or("aucune adresse locale dans la fiche du projet")?;
    let profile = app.path().app_data_dir().map_err(|e| e.to_string())?.join("captures");
    let mut cdp = Cdp::launch(&edge()?, &profile)?;
    cdp.call("Runtime.enable", json!({}))?;
    cdp.call("Log.enable", json!({}))?;
    let mut queue = vec!["/".to_string()];
    let mut reports: Vec<PageReport> = Vec::new();
    let mut origins: Vec<(String, String)> = Vec::new();
    let mut i = 0;
    while i < queue.len() && reports.len() < 30 {
        let path = queue[i].clone();
        i += 1;
        let url = format!("{}{path}", base.trim_end_matches('/'));
        cdp.events.clear();
        let mut report = PageReport { path: path.clone(), ..Default::default() };
        if let Err(e) = cdp.open(&url, 1440, 900, false) {
            report.errors.push(e);
            reports.push(report);
            continue;
        }
        let info = cdp.call("Runtime.evaluate", json!({ "expression": PAGE_INFO, "returnByValue": true }))?;
        let info: serde_json::Value = serde_json::from_str(info["result"]["value"].as_str().unwrap_or("{}")).unwrap_or_default();
        report.status = info["status"].as_u64().unwrap_or(0) as u16;
        report.ms = info["ms"].as_u64().unwrap_or(0);
        report.missing_alt = info["missingAlt"].as_u64().unwrap_or(0) as u32;
        report.broken_images = info["broken"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).take(20).collect();
        report.errors = console_errors(&cdp.events);
        for href in info["links"].as_array().into_iter().flatten().filter_map(|v| v.as_str()) {
            let Some(target) = local_path(&base, href) else { continue };
            if risky_link(&target) || target.len() > 200 {
                continue;
            }
            if !queue.contains(&target) {
                queue.push(target.clone());
            }
            // Origine du lien, pour retrouver un lien cassé
            if !origins.contains(&(target.clone(), path.clone())) {
                origins.push((target, path.clone()));
            }
        }
        reports.push(report);
    }
    for r in &mut reports {
        r.linked_from = origins.iter().filter(|(t, f)| *t == r.path && *f != r.path).map(|(_, f)| f.clone()).take(5).collect();
    }
    Ok(reports)
}

/// GET sur le serveur DevTools local ; corps de la réponse.
fn http_get(port: u16, path: &str) -> Result<String, String> {
    let mut s = TcpStream::connect(("127.0.0.1", port)).map_err(|e| e.to_string())?;
    s.set_read_timeout(Some(Duration::from_secs(10))).map_err(|e| e.to_string())?;
    write!(s, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n").map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let n = s.read(&mut buf).map_err(|e| e.to_string())?;
        raw.extend_from_slice(&buf[..n]);
        let text = String::from_utf8_lossy(&raw);
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let len = head.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").and_then(|v| v.trim().parse::<usize>().ok()));
            if n == 0 || len.is_some_and(|len| body.len() >= len) {
                return Ok(body.to_string());
            }
        } else if n == 0 {
            return Err("réponse DevTools illisible".into());
        }
    }
}

/// Connexion WebSocket (RFC 6455) au serveur DevTools local.
fn ws_connect(port: u16, path: &str) -> Result<TcpStream, String> {
    let mut s = TcpStream::connect(("127.0.0.1", port)).map_err(|e| e.to_string())?;
    s.set_read_timeout(Some(Duration::from_secs(60))).map_err(|e| e.to_string())?;
    write!(
        s,
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
    )
    .map_err(|e| e.to_string())?;
    // En-tête de la réponse, octet par octet pour ne rien lire au-delà
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        s.read_exact(&mut byte).map_err(|e| e.to_string())?;
        head.push(byte[0]);
    }
    if !head.starts_with(b"HTTP/1.1 101") {
        return Err("connexion DevTools refusée".into());
    }
    Ok(s)
}

/// Trame texte masquée (obligatoire du client vers le serveur).
fn ws_frame(payload: &[u8]) -> Vec<u8> {
    const MASK: [u8; 4] = [0x52, 0x75, 0x63, 0x68];
    let mut f = vec![0x81];
    match payload.len() {
        n if n < 126 => f.push(0x80 | n as u8),
        n if n <= 0xFFFF => {
            f.push(0x80 | 126);
            f.extend_from_slice(&(n as u16).to_be_bytes());
        }
        n => {
            f.push(0x80 | 127);
            f.extend_from_slice(&(n as u64).to_be_bytes());
        }
    }
    f.extend_from_slice(&MASK);
    f.extend(payload.iter().enumerate().map(|(i, b)| b ^ MASK[i % 4]));
    f
}

/// Message complet du serveur (trames de suite rassemblées, ping ignorés).
fn ws_read(s: &mut TcpStream) -> Result<Vec<u8>, String> {
    let mut msg = Vec::new();
    loop {
        let mut h = [0u8; 2];
        s.read_exact(&mut h).map_err(|e| format!("DevTools : {e}"))?;
        let len = match h[1] & 0x7F {
            126 => {
                let mut b = [0u8; 2];
                s.read_exact(&mut b).map_err(|e| e.to_string())?;
                u16::from_be_bytes(b) as usize
            }
            127 => {
                let mut b = [0u8; 8];
                s.read_exact(&mut b).map_err(|e| e.to_string())?;
                u64::from_be_bytes(b) as usize
            }
            n => n as usize,
        };
        if len > 200 << 20 {
            return Err("réponse DevTools trop grande".into());
        }
        let mut payload = vec![0u8; len];
        s.read_exact(&mut payload).map_err(|e| e.to_string())?;
        match h[0] & 0x0F {
            0x8 => return Err("connexion DevTools fermée".into()),
            0x9 | 0xA => continue,
            _ => msg.extend_from_slice(&payload),
        }
        if h[0] & 0x80 != 0 {
            return Ok(msg);
        }
    }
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
    fn ws_frames() {
        let f = ws_frame(b"abc");
        assert_eq!(&f[..2], &[0x81, 0x83]);
        assert_eq!(f.len(), 2 + 4 + 3);
        assert_eq!(&ws_frame(&[0; 300])[1..4], &[0x80 | 126, 1, 44]);
        assert_eq!(ws_frame(&[0; 70_000])[1], 0x80 | 127);
    }

    #[test]
    fn site_paths() {
        let base = "http://localhost/projet";
        assert_eq!(local_path(base, "http://localhost/projet/produits?page=2#haut").as_deref(), Some("/produits?page=2"));
        assert_eq!(local_path(base, "http://localhost/projet").as_deref(), Some("/"));
        assert_eq!(local_path(base, "http://localhost/projet?x=1").as_deref(), Some("/?x=1"));
        assert_eq!(local_path(base, "http://localhost/projet2/x"), None);
        assert_eq!(local_path(base, "https://github.com/x"), None);
        assert!(risky_link("/produit/5/delete") && risky_link("/logout") && risky_link("/Supprimer?id=2") && !risky_link("/produits"));
    }

    #[test]
    fn console() {
        let ev = serde_json::json!([
            { "method": "Runtime.exceptionThrown", "params": { "exceptionDetails": { "exception": { "description": "TypeError: x is null\n    at app.js:3" } } } },
            { "method": "Log.entryAdded", "params": { "entry": { "level": "error", "text": "Failed to load resource: 404", "url": "http://localhost/a.css" } } },
            { "method": "Runtime.consoleAPICalled", "params": { "type": "log", "args": [{ "value": "ok" }] } },
            { "method": "Runtime.consoleAPICalled", "params": { "type": "error", "args": [{ "value": "boum" }] } },
        ]);
        assert_eq!(console_errors(ev.as_array().unwrap()), ["TypeError: x is null", "Failed to load resource: 404 (http://localhost/a.css)", "boum"]);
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
