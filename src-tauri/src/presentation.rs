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
    let edge = ["ProgramFiles(x86)", "ProgramFiles"]
        .iter()
        .filter_map(|v| std::env::var_os(v).map(|d| PathBuf::from(d).join(r"Microsoft\Edge\Application\msedge.exe")))
        .find(|p| p.is_file())
        .ok_or("Microsoft Edge introuvable")?;
    let profile = app.path().app_data_dir().map_err(|e| e.to_string())?.join("soutenance");
    Command::new(edge)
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
}
