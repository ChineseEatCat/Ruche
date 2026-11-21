//! Partage sur Internet (tunnels) : expose un projet ou un port local avec Pinggy (client OpenSSH de Windows)
//! ou ngrok (ngrok.exe installé par l'utilisateur).
//!
//! Les jetons sont dans le Gestionnaire d'identification Windows, jamais sur une ligne de commande :
//! ngrok le lit dans `NGROK_AUTHTOKEN`, ssh dans un fichier de configuration temporaire supprimé dès la connexion.

use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

use crate::{projects, secrets, services};

const PROVIDERS: [&str; 2] = ["pinggy", "ngrok"];

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(rename_all = "camelCase")]
struct Config {
    provider: Option<String>,
    ngrok_path: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigView {
    provider: String,
    ngrok_path: Option<String>,
    /// Jeton enregistré, par fournisseur.
    tokens: HashMap<String, bool>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct TunnelInfo {
    id: String,
    provider: String,
    label: String,
    project_id: Option<String>,
    port: u16,
    /// Adresse publique (avec le chemin de l'URL locale du projet).
    url: String,
}

struct Running {
    child: Child,
    _job: services::win::Job,
    info: TunnelInfo,
    instance: u64,
}

#[derive(Default)]
pub struct Tunnels(Mutex<HashMap<String, Running>>);

static INSTANCE: AtomicU64 = AtomicU64::new(0);

fn token_key(provider: &str) -> String {
    format!("ruche/tunnel/{provider}")
}

fn config_file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("tunnels.json"))
}

fn load(app: &AppHandle) -> Config {
    config_file(app).ok().and_then(|f| fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save(app: &AppHandle, c: &Config) -> Result<(), String> {
    let f = config_file(app)?;
    fs::create_dir_all(f.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::write(f, serde_json::to_string_pretty(c).unwrap()).map_err(|e| e.to_string())
}

/// ngrok.exe dans le PATH (installation manuelle, winget, Microsoft Store).
fn detect_ngrok() -> Option<String> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(Path::new(&local).join(r"Microsoft\WindowsApps"));
    }
    dirs.into_iter().map(|d| d.join("ngrok.exe")).find(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned())
}

fn valid_ngrok(path: &str) -> bool {
    let p = Path::new(path);
    p.is_file() && p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("ngrok.exe"))
}

/// Jeton : caractères sûrs seulement (il est écrit dans un fichier de configuration ssh).
fn valid_token(t: &str) -> bool {
    (6..=200).contains(&t.len()) && t.chars().all(|c| c.is_ascii_alphanumeric() || "_-.+:".contains(c))
}

/// Hôte de l'URL locale : pas d'espace ni d'option déguisée pour ssh / ngrok.
fn valid_host(h: &str) -> bool {
    !h.is_empty() && !h.starts_with('-') && h.chars().all(|c| c.is_ascii_alphanumeric() || ".-".contains(c))
}

#[tauri::command]
pub fn tunnel_config(app: AppHandle) -> ConfigView {
    let mut c = load(&app);
    if c.ngrok_path.as_deref().is_none_or(|p| !valid_ngrok(p)) {
        c.ngrok_path = detect_ngrok();
    }
    ConfigView {
        provider: c.provider.filter(|p| PROVIDERS.contains(&p.as_str())).unwrap_or_else(|| "pinggy".into()),
        ngrok_path: c.ngrok_path,
        tokens: PROVIDERS.iter().map(|p| (p.to_string(), secrets::get(&token_key(p)).is_some())).collect(),
    }
}

/// Fournisseur choisi.
#[tauri::command]
pub fn tunnel_set_provider(app: AppHandle, provider: String) -> Result<(), String> {
    if !PROVIDERS.contains(&provider.as_str()) {
        return Err("fournisseur inconnu".into());
    }
    save(&app, &Config { provider: Some(provider), ..load(&app) })
}

/// ngrok.exe choisi avec le sélecteur de fichier (le chemin ne vient jamais de l'interface).
#[tauri::command(async)]
pub fn tunnel_pick_ngrok(app: AppHandle) -> Result<ConfigView, String> {
    use tauri_plugin_dialog::DialogExt;
    if let Some(picked) = app.dialog().file().add_filter("ngrok", &["exe"]).blocking_pick_file() {
        let path = picked.into_path().map_err(|e| e.to_string())?.to_string_lossy().into_owned();
        if !valid_ngrok(&path) {
            return Err("choisis le fichier ngrok.exe".into());
        }
        save(&app, &Config { ngrok_path: Some(path), ..load(&app) })?;
    }
    Ok(tunnel_config(app))
}

/// Enregistre (ou retire avec `None`) le jeton d'un fournisseur.
#[tauri::command]
pub fn tunnel_set_token(provider: String, token: Option<String>) -> Result<(), String> {
    if !PROVIDERS.contains(&provider.as_str()) {
        return Err("fournisseur inconnu".into());
    }
    match token.map(|t| t.trim().to_string()) {
        Some(t) if valid_token(&t) => secrets::set(&token_key(&provider), &t),
        Some(_) => Err("jeton invalide".into()),
        None => {
            secrets::delete(&token_key(&provider));
            Ok(())
        }
    }
}

/// Clé SSH jetable propre à Ruche : Pinggy exige une authentification par clé ou mot de passe,
/// mais n'identifie le compte que par le jeton. Les clés personnelles de l'utilisateur ne sont jamais envoyées.
fn pinggy_key(data: &Path) -> Result<PathBuf, String> {
    let key = data.join("pinggy_ed25519");
    if !key.is_file() {
        let mut cmd = Command::new(services::system32(r"OpenSSH\ssh-keygen.exe"));
        cmd.args(["-q", "-t", "ed25519", "-N", "", "-C", "ruche-pinggy", "-f"]).arg(&key).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        services::win::no_window(&mut cmd);
        let ok = cmd.status().map_err(|e| format!("ssh-keygen : {e}"))?.success();
        if !ok || !key.is_file() {
            return Err("création de la clé SSH impossible".into());
        }
    }
    Ok(key)
}

/// Destination : port local, hôte à demander au serveur local (vhost `.test`) et chemin de l'URL.
struct Target {
    id: String,
    label: String,
    project_id: Option<String>,
    host: String,
    port: u16,
    path: String,
}

fn target(app: &AppHandle, project: Option<String>, port: Option<u16>) -> Result<Target, String> {
    if let Some(id) = project {
        let p = projects::load(app)?.into_iter().find(|p| p.id == id).ok_or("projet inconnu")?;
        let raw = p.local_url.filter(|u| !u.trim().is_empty()).ok_or("ce projet n'a pas d'URL locale : partage plutôt un port")?;
        let url = url::Url::parse(raw.trim()).map_err(|_| "URL locale invalide")?;
        if url.scheme() != "http" {
            return Err("seules les URL locales en http:// peuvent être partagées".into());
        }
        let host = url.host_str().unwrap_or("localhost").to_string();
        if !valid_host(&host) {
            return Err("hôte de l'URL locale invalide".into());
        }
        let path = match (url.path(), url.query()) {
            ("/", None) => String::new(),
            (path, None) => path.to_string(),
            (path, Some(q)) => format!("{path}?{q}"),
        };
        return Ok(Target { id: format!("project:{id}"), label: p.name, project_id: Some(id), host, port: url.port_or_known_default().unwrap_or(80), path });
    }
    let port = port.filter(|p| *p > 0).ok_or("choisis un projet ou un port")?;
    Ok(Target { id: format!("port:{port}"), label: format!("Port {port}"), project_id: None, host: "localhost".into(), port, path: String::new() })
}

fn is_local(host: &str) -> bool {
    host == "localhost" || host == "127.0.0.1"
}

/// Adresse publique dans une ligne de sortie, selon le fournisseur.
fn public_url(provider: &str, line: &str) -> Option<String> {
    if provider == "ngrok" {
        let v: Value = serde_json::from_str(line).ok()?;
        return v["url"].as_str().filter(|u| u.starts_with("https://")).map(String::from);
    }
    line.split_whitespace()
        .filter_map(|w| w.find("https://").map(|i| &w[i..]))
        .map(|u| u.trim_end_matches(|c: char| !c.is_ascii_alphanumeric()))
        // Adresses du tunnel (`….pinggy.link`, `….free.pinggy.net`…), pas le site de Pinggy (`dashboard.pinggy.io`)
        .find(|u| {
            let host = u["https://".len()..].split('/').next().unwrap_or_default();
            host.contains("pinggy") && !host.ends_with("pinggy.io")
        })
        .map(String::from)
}

/// Message d'erreur utile dans une ligne de sortie (ngrok : JSON, ssh : texte).
fn error_line(provider: &str, line: &str) -> Option<String> {
    if provider == "ngrok" {
        let v: Value = serde_json::from_str(line).ok()?;
        return (v["lvl"] == "eror" || v["lvl"] == "crit").then(|| v["err"].as_str().or(v["msg"].as_str()).unwrap_or_default().to_string());
    }
    let l = line.trim();
    (!l.is_empty()).then(|| l.to_string())
}

/// Démarre le partage ; attend l'adresse publique (20 s au plus).
#[tauri::command(async)]
pub fn tunnel_start(app: AppHandle, project: Option<String>, port: Option<u16>) -> Result<TunnelInfo, String> {
    let t = target(&app, project, port)?;
    let state = app.state::<Tunnels>();
    if let Some(r) = state.0.lock().unwrap().get_mut(&t.id) {
        if r.child.try_wait().ok().flatten().is_none() {
            return Ok(r.info.clone());
        }
    }
    let config = tunnel_config(app.clone());
    let provider = config.provider.clone();
    let token = secrets::get(&token_key(&provider));
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&data).map_err(|e| e.to_string())?;

    // ssh : fichier de configuration temporaire (le jeton y est le nom d'utilisateur), supprimé dès la connexion
    let mut ssh_config: Option<PathBuf> = None;
    let mut cmd = match provider.as_str() {
        "ngrok" => {
            let exe = config.ngrok_path.ok_or("ngrok.exe introuvable : installe ngrok ou choisis ngrok.exe")?;
            let mut cmd = Command::new(exe);
            cmd.arg("http");
            if is_local(&t.host) {
                cmd.arg(t.port.to_string());
            } else {
                cmd.arg(format!("http://{}:{}", t.host, t.port)).arg("--host-header=rewrite");
            }
            cmd.args(["--log", "stdout", "--log-format", "json"]);
            if let Some(tok) = &token {
                cmd.env("NGROK_AUTHTOKEN", tok);
            }
            cmd
        }
        _ => {
            let tok = token.as_deref().ok_or("enregistre ton jeton Pinggy (dashboard.pinggy.io)")?;
            let file = data.join(format!("tunnel-{}.conf", INSTANCE.load(Ordering::Relaxed) + 1));
            let known = data.join("pinggy_known_hosts").to_string_lossy().replace('\\', "/");
            let key = pinggy_key(&data)?.to_string_lossy().replace('\\', "/");
            fs::write(
                &file,
                format!(
                    "Host ruche-pinggy\n  HostName pro.pinggy.io\n  Port 443\n  User {tok}\n  StrictHostKeyChecking accept-new\n  UserKnownHostsFile \"{known}\"\n  \
                     IdentityFile \"{key}\"\n  IdentitiesOnly yes\n  ServerAliveInterval 30\n  ServerAliveCountMax 3\n  ExitOnForwardFailure yes\n  \
                     BatchMode yes\n  PasswordAuthentication no\n  KbdInteractiveAuthentication no\n"
                ),
            )
            .map_err(|e| e.to_string())?;
            let mut cmd = Command::new(services::system32(r"OpenSSH\ssh.exe"));
            cmd.arg("-F").arg(&file).arg("-T").arg(format!("-R0:{}:{}", t.host, t.port)).arg("ruche-pinggy");
            if !is_local(&t.host) {
                // Vhost Apache (`mon-projet.test`) : Pinggy remplace l'en-tête Host des visiteurs
                cmd.arg(format!("u:Host:{}", t.host));
            }
            ssh_config = Some(file);
            cmd
        }
    };
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    services::win::no_window(&mut cmd);
    let spawned = cmd.spawn();
    let forget = |f: &Option<PathBuf>| {
        if let Some(f) = f {
            let _ = fs::remove_file(f);
        }
    };
    let mut child = match spawned {
        Ok(c) => c,
        Err(e) => {
            forget(&ssh_config);
            return Err(format!("lancement impossible : {e}"));
        }
    };
    let job = services::win::Job::assign(&child)?;
    job.set_kill_on_close(true);

    // Lecture des deux sorties ; elles restent lues après le démarrage pour ne pas bloquer le processus
    let (tx, rx) = mpsc::channel::<String>();
    let instance = INSTANCE.fetch_add(1, Ordering::Relaxed) + 1;
    let pipes: [Box<dyn Read + Send>; 2] = [Box::new(child.stdout.take().unwrap()), Box::new(child.stderr.take().unwrap())];
    for (i, pipe) in pipes.into_iter().enumerate() {
        let tx = tx.clone();
        let (app, id) = (app.clone(), t.id.clone());
        std::thread::spawn(move || {
            for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                let _ = tx.send(line);
            }
            // Fin de stdout : le processus est terminé. Retiré sans « Arrêter » : la connexion est tombée.
            if i == 0 {
                let removed = {
                    let state = app.state::<Tunnels>();
                    let mut map = state.0.lock().unwrap();
                    let ours = map.get(&id).is_some_and(|r| r.instance == instance);
                    if ours { map.remove(&id) } else { None }
                };
                if let Some(r) = removed {
                    let _ = app.emit_to(
                        "main",
                        "notification",
                        json!({ "module": "services", "title": format!("Partage de {} arrêté", r.info.label), "body": "La connexion au tunnel est tombée.", "level": "warning", "action": { "module": "services" } }),
                    );
                    let _ = app.emit_to("main", "tunnels-changed", ());
                }
            }
        });
    }
    drop(tx);

    let mut last_error = String::new();
    let found = loop {
        match rx.recv_timeout(Duration::from_secs(20)) {
            Ok(line) => {
                if let Some(url) = public_url(&provider, &line) {
                    break Some(url);
                }
                if let Some(e) = error_line(&provider, &line) {
                    last_error = token.as_deref().map_or(e.clone(), |tok| e.replace(tok, "***"));
                }
            }
            Err(_) => break None,
        }
    };
    forget(&ssh_config);
    let Some(url) = found else {
        let _ = child.kill();
        return Err(if last_error.is_empty() { "pas d'adresse publique reçue (délai dépassé)".into() } else { last_error });
    };
    let info = TunnelInfo { id: t.id.clone(), provider, label: t.label, project_id: t.project_id, port: t.port, url: format!("{url}{}", t.path) };
    state.0.lock().unwrap().insert(t.id, Running { child, _job: job, info: info.clone(), instance });
    let _ = app.emit_to("main", "tunnels-changed", ());
    Ok(info)
}

#[tauri::command]
pub fn tunnel_stop(app: AppHandle, id: String) {
    let removed = app.state::<Tunnels>().0.lock().unwrap().remove(&id);
    if let Some(mut r) = removed {
        let _ = r.child.kill();
        let _ = app.emit_to("main", "tunnels-changed", ());
    }
}

#[tauri::command]
pub fn tunnel_list(app: AppHandle) -> Vec<TunnelInfo> {
    let state = app.state::<Tunnels>();
    let mut map = state.0.lock().unwrap();
    map.retain(|_, r| r.child.try_wait().ok().flatten().is_none());
    let mut list: Vec<_> = map.values().map(|r| r.info.clone()).collect();
    list.sort_by(|a, b| a.label.cmp(&b.label));
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert_eq!(public_url("pinggy", "   https://rnxyz-1-2-3-4.a.pinggy.link   ").as_deref(), Some("https://rnxyz-1-2-3-4.a.pinggy.link"));
        assert_eq!(public_url("pinggy", "http://rnxyz.a.pinggy.link"), None);
        assert_eq!(public_url("pinggy", "https://eeeex-2a01.free.pinggy.net").as_deref(), Some("https://eeeex-2a01.free.pinggy.net"));
        assert_eq!(public_url("pinggy", "Upgrade to Pinggy Pro to get unrestricted tunnels. https://dashboard.pinggy.io"), None);
        let ngrok = r#"{"lvl":"info","msg":"started tunnel","url":"https://ab12.ngrok-free.app"}"#;
        assert_eq!(public_url("ngrok", ngrok).as_deref(), Some("https://ab12.ngrok-free.app"));
        assert_eq!(error_line("ngrok", r#"{"lvl":"eror","err":"authentication failed"}"#).as_deref(), Some("authentication failed"));
    }

    #[test]
    fn checks() {
        assert!(valid_token("abcDEF123") && !valid_token("abc\nHost x") && !valid_token("a b c d e f"));
        assert!(valid_host("mon-projet.test") && !valid_host("-oProxyCommand") && !valid_host("a b"));
    }
}
