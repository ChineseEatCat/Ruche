//! MCD / MLD intégré : Merise Studio (projet séparé, §11.3) livré avec Ruche (`src-tauri/mcd`, mis à jour par
//! `npm run mcd:sync`), servi en local et affiché dans une webview `web/mcd`, comme un site externe (aucune
//! commande Tauri, §9).
//!
//! Avec Node.js : `server.mjs` sert l'application et le partage sur 127.0.0.1:8787. Sans Node.js : Ruche sert
//! elle-même les fichiers sur le même port (même adresse : les modèles du navigateur restent), sans partage.

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

use crate::{node, services};

const PORT: u16 = 8787;
const ID: &str = "mcd";

/// Un seul démarrage à la fois : deux appels simultanés lançaient deux serveurs sur le même port.
static STARTING: Mutex<()> = Mutex::new(());

fn listening() -> bool {
    TcpStream::connect_timeout(&([127, 0, 0, 1], PORT).into(), Duration::from_millis(200)).is_ok()
}

/// Fichier de `dist` demandé, sinon index.html (application d'une seule page). Noms simples seulement.
fn file_for(dist: &Path, path: &str) -> PathBuf {
    let rel = path.split(['?', '#']).next().unwrap_or("").trim_start_matches('/');
    let safe = rel.split('/').all(|c| !c.is_empty() && c != ".." && c.chars().all(|ch| ch.is_ascii_alphanumeric() || "-_.".contains(ch)));
    Some(dist.join(rel)).filter(|f| safe && f.is_file()).unwrap_or_else(|| dist.join("index.html"))
}

fn respond(mut s: TcpStream, dist: &Path) -> std::io::Result<()> {
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut buf = [0u8; 4096];
    let n = s.read(&mut buf)?;
    let req = String::from_utf8_lossy(&buf[..n]);
    let path = req.split_whitespace().nth(1).unwrap_or("/");
    let (status, ctype, body) = if path.starts_with("/api/") {
        ("503 Service Unavailable", "application/json; charset=utf-8", br#"{"error":"partage indisponible sans Node.js"}"#.to_vec())
    } else {
        let f = file_for(dist, path);
        let ctype = match f.extension().and_then(|e| e.to_str()).unwrap_or("") {
            "html" => "text/html; charset=utf-8",
            "js" => "text/javascript",
            "css" => "text/css",
            "svg" => "image/svg+xml",
            "png" => "image/png",
            "txt" => "text/plain; charset=utf-8",
            "json" => "application/json",
            "ico" => "image/x-icon",
            _ => "application/octet-stream",
        };
        ("200 OK", ctype, fs::read(f)?)
    };
    write!(s, "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len())?;
    s.write_all(&body)
}

/// Serveur de fichiers sans Node.js, jusqu'à la fermeture de Ruche (peu de mémoire, rien à arrêter).
fn serve_static(dist: PathBuf) -> Result<(), String> {
    let listener = TcpListener::bind(("127.0.0.1", PORT)).map_err(|_| format!("port {PORT} déjà utilisé"))?;
    std::thread::spawn(move || {
        for s in listener.incoming().flatten() {
            let dist = dist.clone();
            std::thread::spawn(move || respond(s, &dist));
        }
    });
    Ok(())
}

/// Démarre Merise Studio si besoin et renvoie son adresse locale.
#[tauri::command(async)]
pub fn mcd_start(app: AppHandle) -> Result<String, String> {
    let _one = STARTING.lock().unwrap_or_else(|e| e.into_inner());
    let url = format!("http://localhost:{PORT}/");
    if listening() {
        return Ok(url); // déjà lancé
    }
    // Sans le préfixe `\\?\` : avec lui, server.mjs ne se reconnaît pas comme script lancé et s'arrête aussitôt
    let res = app.path().resource_dir().map_err(|e| e.to_string())?;
    let root = PathBuf::from(res.to_string_lossy().trim_start_matches(r"\\?\")).join("mcd");
    if !root.join("dist").join("index.html").is_file() {
        return Err("Merise Studio absent de cette installation de Ruche".into());
    }
    let node = node::resolve(&node::installs(), None, None);
    match &node {
        Some(n) if !services::is_running(&app, ID) => {
            let data = app.path().app_data_dir().map_err(|e| e.to_string())?.join("mcd");
            let mut cmd = Command::new(n.dir.join("node.exe"));
            cmd.arg(root.join("server.mjs")).current_dir(&root).env("PORT", PORT.to_string()).env("HOST", "127.0.0.1").env("MERISE_DATA", data);
            services::spawn_tracked(&app, ID, "Merise Studio", cmd, serde_json::json!({ "module": "mcd" }))?;
        }
        Some(_) => {}
        None => serve_static(root.join("dist"))?,
    }
    let start = Instant::now();
    while !listening() {
        if start.elapsed() > Duration::from_secs(20) || (node.is_some() && !services::is_running(&app, ID)) {
            return Err(format!("Merise Studio ne répond pas sur le port {PORT}"));
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    Ok(url)
}

/// Arrête le serveur Node.js de Merise Studio s'il a été lancé par Ruche.
#[tauri::command(async)]
pub fn mcd_stop(app: AppHandle) {
    services::stop(&app, ID);
}

#[cfg(test)]
mod tests {
    use super::file_for;
    use std::path::Path;

    #[test]
    fn only_files_of_dist() {
        let dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("mcd/dist");
        let index = dist.join("index.html");
        assert_eq!(file_for(&dist, "/"), index);
        assert_eq!(file_for(&dist, "/llms.txt?x=1"), dist.join("llms.txt"));
        assert_eq!(file_for(&dist, "/../Cargo.toml"), index);
        assert_eq!(file_for(&dist, "/assets/..%2F..%2FCargo.toml"), index);
        assert_eq!(file_for(&dist, "/model/123"), index);
    }

    /// Serveur sans Node.js : l'application servie, le partage refusé.
    #[test]
    fn static_server() {
        use std::io::{Read, Write};
        let dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("mcd/dist");
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for s in listener.incoming().flatten() {
                let _ = super::respond(s, &dist);
            }
        });
        let get = |path: &str| {
            let mut c = std::net::TcpStream::connect(addr).unwrap();
            write!(c, "GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
            let mut out = String::new();
            c.read_to_string(&mut out).unwrap();
            out
        };
        let page = get("/");
        assert!(page.starts_with("HTTP/1.1 200") && page.contains("text/html") && page.contains("<div id=\"root\""), "{page}");
        assert!(get("/api/rooms").starts_with("HTTP/1.1 503"));
    }
}
