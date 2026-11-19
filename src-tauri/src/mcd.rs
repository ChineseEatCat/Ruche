//! MCD / MLD intégré : Merise Studio (projet séparé de l'utilisateur, §11.3) servi en local et affiché
//! dans une webview `web/mcd`, comme un site externe (aucune commande Tauri, §9).
//!
//! `npm run server` sert la version compilée (`dist/`) et le partage sur le port 8787 : un seul processus
//! Node, plus léger que le serveur de dev Vite. `dist/` est recompilé quand les sources sont plus récentes.

use std::path::Path;
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};
use tauri::AppHandle;

use crate::services;

const DIR: &str = r"A:\Prog\Outils\WinDesign\app";
const PORT: u16 = 8787;
const ID: &str = "mcd";

/// Un seul démarrage à la fois : deux appels simultanés compilaient et lançaient deux serveurs sur le même port.
static STARTING: Mutex<()> = Mutex::new(());

fn listening() -> bool {
    std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], PORT).into(), Duration::from_millis(200)).is_ok()
}

/// Date de modification la plus récente sous `p` (sans `node_modules`).
fn newest(p: &Path) -> SystemTime {
    let own = p.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
    if !p.is_dir() {
        return own;
    }
    std::fs::read_dir(p)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name() != "node_modules")
        .map(|e| newest(&e.path()))
        .fold(own, SystemTime::max)
}

fn npm(dir: &Path, script: &str) -> Command {
    let mut cmd = Command::new("cmd.exe");
    // Noms de scripts fixes : rien d'interprétable par cmd
    cmd.args(["/D", "/C", "npm", "run", script]).current_dir(dir).env("NO_COLOR", "1");
    cmd
}

/// Démarre Merise Studio si besoin et renvoie son adresse locale.
#[tauri::command(async)]
pub fn mcd_start(app: AppHandle) -> Result<String, String> {
    let _one = STARTING.lock().unwrap_or_else(|e| e.into_inner());
    let url = format!("http://localhost:{PORT}/");
    if listening() {
        return Ok(url); // déjà lancé (par Ruche ou à la main)
    }
    let dir = Path::new(DIR);
    if !dir.join("package.json").is_file() {
        return Err(format!("Merise Studio introuvable ({DIR})"));
    }
    let built = dir.join("dist").join("index.html");
    let stale = ["src", "index.html", "public"].iter().map(|f| newest(&dir.join(f))).max().unwrap_or(SystemTime::UNIX_EPOCH);
    if !built.is_file() || built.metadata().and_then(|m| m.modified()).is_ok_and(|t| t < stale) {
        services::log(&app, ID, "» compilation (npm run build)".into());
        let mut cmd = npm(dir, "build");
        services::win::no_window(&mut cmd);
        let out = cmd.output().map_err(|e| format!("npm run build : {e}"))?;
        if !out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
            let tail: Vec<&str> = text.lines().rev().take(6).collect();
            return Err(format!("échec de la compilation : {}", tail.into_iter().rev().collect::<Vec<_>>().join(" ")));
        }
    }
    if !services::is_running(&app, ID) {
        services::spawn_tracked(&app, ID, "Merise Studio", npm(dir, "server"), serde_json::json!({ "module": "mcd" }))?;
    }
    let start = Instant::now();
    while !listening() {
        if start.elapsed() > Duration::from_secs(20) || !services::is_running(&app, ID) {
            return Err("Merise Studio ne répond pas sur le port 8787".into());
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    Ok(url)
}

/// Arrête Merise Studio s'il a été lancé par Ruche.
#[tauri::command(async)]
pub fn mcd_stop(app: AppHandle) {
    services::stop(&app, ID);
}
