//! Déploiement d'un projet sur un hébergeur (fiche projet) : envoi des seuls fichiers changés depuis le dernier envoi.
//!
//! - SFTP : `sftp.exe` d'OpenSSH (Windows) en mode batch, avec une clé privée choisie par l'utilisateur. Empreinte
//!   du serveur acceptée au premier envoi puis vérifiée (`deploy_known_hosts` dans le dossier de données).
//! - FTPS : `curl.exe` de Windows, TLS obligatoire (`--ssl-reqd`). Mot de passe dans le Gestionnaire
//!   d'identification (`ruche/deploy/<projet>`), passé par un fichier de configuration temporaire, jamais sur
//!   la ligne de commande.
//!
//! Fichiers : ceux du rendu (`deliverable_files` : suivis par Git et nouveaux non ignorés, jamais de `.env*`),
//! plus `vendor/` si demandé. Rien n'est supprimé sur le serveur.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::{projects, secrets, services};

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    /// `sftp` ou `ftps`.
    protocol: String,
    host: String,
    port: u16,
    user: String,
    /// Dossier distant, absolu (`/www`, `/home/moi/public_html`).
    remote_dir: String,
    /// SFTP : clé privée.
    #[serde(default)]
    key: Option<String>,
    /// Envoyer aussi `vendor/` (hébergement sans Composer).
    #[serde(default)]
    vendor: bool,
    /// Adresse publique du site, surveillée toutes les 10 min (site tombé, certificat bientôt expiré).
    #[serde(default)]
    site_url: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetView {
    #[serde(flatten)]
    target: Target,
    has_password: bool,
}

/// Fichier envoyé : taille et date de modification au moment de l'envoi.
type Manifest = HashMap<String, (u64, u64)>;

fn secret_key(id: &str) -> String {
    format!("ruche/deploy/{id}")
}

fn data(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_data_dir().map_err(|e| e.to_string())
}

fn targets(app: &AppHandle) -> Result<HashMap<String, Target>, String> {
    Ok(fs::read(data(app)?.join("deploy.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default())
}

fn manifest_file(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
    let name: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    Ok(data(app)?.join("deploy").join(format!("{name}.json")))
}

/// Rien qui puisse devenir une option ou sortir d'une ligne de commande / de configuration.
fn check(t: &Target) -> Result<(), String> {
    let plain = |s: &str, extra: &str| !s.is_empty() && !s.starts_with('-') && s.chars().all(|c| c.is_ascii_alphanumeric() || extra.contains(c));
    if !matches!(t.protocol.as_str(), "sftp" | "ftps") {
        return Err("protocole inconnu".into());
    }
    if !plain(&t.host, ".-") {
        return Err("hôte invalide".into());
    }
    if !plain(&t.user, "._@-") {
        return Err("utilisateur invalide".into());
    }
    if !t.remote_dir.starts_with('/') || t.remote_dir.split('/').any(|c| c == "..") || t.remote_dir.chars().any(|c| c.is_control() || "\"\\".contains(c)) {
        return Err("dossier distant invalide (chemin absolu, sans « .. » ni guillemets)".into());
    }
    if let Some(url) = &t.site_url {
        let ok = (url.starts_with("https://") || url.starts_with("http://")) && url.len() <= 300 && !url.chars().any(|c| c.is_whitespace() || c.is_control() || "\"'`".contains(c));
        if !ok {
            return Err("adresse du site invalide (http:// ou https://)".into());
        }
    }
    if t.protocol == "sftp" && !t.key.as_deref().is_some_and(|k| Path::new(k).is_file()) {
        return Err("choisis la clé privée SSH".into());
    }
    Ok(())
}

#[tauri::command(async)]
pub fn deploy_get(app: AppHandle, id: String) -> Result<Option<TargetView>, String> {
    Ok(targets(&app)?.remove(&id).map(|target| TargetView { target, has_password: secrets::get(&secret_key(&id)).is_some() }))
}

/// Enregistre la cible ; `password` : nouveau mot de passe FTPS (`None` = inchangé, vide = retiré).
#[tauri::command(async)]
pub fn deploy_set(app: AppHandle, id: String, target: Target, password: Option<String>) -> Result<(), String> {
    projects::find(&app, &id)?;
    check(&target)?;
    let mut all = targets(&app)?;
    all.insert(id.clone(), target);
    fs::write(data(&app)?.join("deploy.json"), serde_json::to_vec_pretty(&all).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    match password.as_deref() {
        Some("") => secrets::delete(&secret_key(&id)),
        Some(p) => secrets::set(&secret_key(&id), p)?,
        None => {}
    }
    Ok(())
}

/// Clé privée SSH choisie avec le sélecteur (dossier `.ssh` proposé). None = annulé.
#[tauri::command(async)]
pub fn deploy_pick_key(app: AppHandle) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    let mut dialog = app.dialog().file().set_title("Clé privée SSH");
    if let Ok(home) = app.path().home_dir() {
        dialog = dialog.set_directory(home.join(".ssh"));
    }
    dialog.blocking_pick_file().and_then(|p| p.into_path().ok()).map(|p| p.to_string_lossy().into_owned())
}

/// Fichiers du déploiement (chemins relatifs avec `/`).
fn files(dir: &Path, vendor: bool) -> Vec<String> {
    let mut set: BTreeSet<String> = projects::deliverable_files(dir).into_iter().collect();
    if vendor {
        let mut stack = vec![dir.join("vendor")];
        while let Some(d) = stack.pop() {
            for e in fs::read_dir(&d).into_iter().flatten().flatten() {
                match e.file_type() {
                    Ok(t) if t.is_dir() => stack.push(e.path()),
                    Ok(t) if t.is_file() => {
                        if let Ok(rel) = e.path().strip_prefix(dir) {
                            set.insert(rel.to_string_lossy().replace('\\', "/"));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    set.into_iter().collect()
}

fn stamp(path: &Path) -> Option<(u64, u64)> {
    let m = fs::metadata(path).ok()?;
    Some((m.len(), m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs()))
}

/// Fichiers changés depuis le dernier envoi (`all` : tous).
fn changed(dir: &Path, vendor: bool, manifest: &Manifest, all: bool) -> Vec<(String, (u64, u64))> {
    files(dir, vendor)
        .into_iter()
        .filter_map(|f| stamp(&dir.join(&f)).map(|s| (f, s)))
        .filter(|(f, s)| all || manifest.get(f) != Some(s))
        .collect()
}

#[derive(Serialize)]
pub struct Plan {
    changed: Vec<String>,
    total: usize,
}

#[tauri::command(async)]
pub fn deploy_plan(app: AppHandle, id: String, all: bool) -> Result<Plan, String> {
    let p = projects::find(&app, &id)?;
    let t = targets(&app)?.remove(&id).ok_or("déploiement non configuré")?;
    let dir = PathBuf::from(&p.path);
    let manifest: Manifest = fs::read(manifest_file(&app, &id)?).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    Ok(Plan { changed: changed(&dir, t.vendor, &manifest, all).into_iter().map(|(f, _)| f).collect(), total: files(&dir, t.vendor).len() })
}

/// Dossiers parents d'une liste de fichiers, du plus court au plus long (`a`, `a/b`).
fn parents(files: &[String]) -> Vec<String> {
    let mut dirs = BTreeSet::new();
    for f in files {
        let parts: Vec<&str> = f.split('/').collect();
        for i in 1..parts.len() {
            dirs.insert(parts[..i].join("/"));
        }
    }
    let mut dirs: Vec<String> = dirs.into_iter().collect();
    dirs.sort_by_key(|d| d.matches('/').count());
    dirs
}

/// Script `sftp -b` : dossiers créés (erreur ignorée s'ils existent), puis fichiers envoyés.
fn sftp_batch(dir: &Path, remote: &str, files: &[String]) -> String {
    let remote = remote.trim_end_matches('/');
    let mut out = format!("-mkdir \"{remote}\"\n");
    for d in parents(files) {
        out += &format!("-mkdir \"{remote}/{d}\"\n");
    }
    for f in files {
        out += &format!("put \"{}\" \"{remote}/{f}\"\n", dir.join(f).to_string_lossy().replace('\\', "/"));
    }
    out
}

/// Segment d'adresse encodé (espaces, accents…).
fn encode(path: &str) -> String {
    path.split('/')
        .map(|seg| seg.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>())
        .collect::<Vec<_>>()
        .join("/")
}

/// Valeur entre guillemets pour un fichier de configuration curl.
fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

fn curl_config(t: &Target, password: &str, dir: &Path, files: &[String]) -> String {
    let mut out = String::from("ssl-reqd\nftp-create-dirs\nconnect-timeout = 20\nsilent\nshow-error\n");
    out += &format!("user = {}\n", quoted(&format!("{}:{password}", t.user)));
    let remote = t.remote_dir.trim_end_matches('/');
    for f in files {
        out += &format!("upload-file = {}\nurl = {}\n", quoted(&dir.join(f).to_string_lossy()), quoted(&format!("ftp://{}:{}{}/{}", t.host, t.port, encode(remote), encode(f))));
    }
    out
}

/// Fichier temporaire supprimé quoi qu'il arrive (il peut contenir le mot de passe).
struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Envoie les fichiers changés (`all` : tous). Renvoie le nombre de fichiers envoyés.
#[tauri::command(async)]
pub fn deploy_run(app: AppHandle, id: String, all: bool) -> Result<usize, String> {
    let p = projects::find(&app, &id)?;
    let t = targets(&app)?.remove(&id).ok_or("déploiement non configuré")?;
    check(&t)?;
    let dir = PathBuf::from(&p.path);
    let mfile = manifest_file(&app, &id)?;
    let mut manifest: Manifest = fs::read(&mfile).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let todo = changed(&dir, t.vendor, &manifest, all);
    if todo.is_empty() {
        return Ok(0);
    }
    let names: Vec<String> = todo.iter().map(|(f, _)| f.clone()).collect();
    if let Some(bad) = names.iter().find(|f| f.contains('"') || f.chars().any(char::is_control)) {
        return Err(format!("nom de fichier non pris en charge : {bad}"));
    }
    let tmp = data(&app)?.join("deploy");
    fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let mut cmd = if t.protocol == "sftp" {
        let batch = Temp(tmp.join(format!("{}.batch", std::process::id())));
        fs::write(&batch.0, sftp_batch(&dir, &t.remote_dir, &names)).map_err(|e| e.to_string())?;
        let mut cmd = Command::new(services::system32(r"OpenSSH\sftp.exe"));
        cmd.arg("-b").arg(&batch.0).arg("-P").arg(t.port.to_string()).arg("-i").arg(t.key.as_deref().unwrap_or_default());
        cmd.args(["-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=accept-new", "-o", "ConnectTimeout=20", "-o"]);
        cmd.arg(format!("UserKnownHostsFile={}", data(&app)?.join("deploy_known_hosts").display()));
        cmd.arg(format!("{}@{}", t.user, t.host));
        return finish(cmd, batch, &mut manifest, &mfile, todo);
    } else {
        Command::new(services::system32("curl.exe"))
    };
    let password = secrets::get(&secret_key(&id)).ok_or("mot de passe FTPS non enregistré")?;
    let config = Temp(tmp.join(format!("{}.curl", std::process::id())));
    fs::write(&config.0, curl_config(&t, &password, &dir, &names)).map_err(|e| e.to_string())?;
    cmd.arg("-K").arg(&config.0);
    finish(cmd, config, &mut manifest, &mfile, todo)
}

fn finish(mut cmd: Command, _temp: Temp, manifest: &mut Manifest, mfile: &Path, todo: Vec<(String, (u64, u64))>) -> Result<usize, String> {
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    services::win::no_window(&mut cmd);
    let out = cmd.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        // Envoi partiel possible : le manifeste n'est pas mis à jour, tout sera renvoyé la prochaine fois
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("Envoi interrompu : {}", err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("erreur inconnue").trim()));
    }
    let n = todo.len();
    manifest.extend(todo);
    if let Some(parent) = mfile.parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(mfile, serde_json::to_vec(manifest).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(n)
}

// ---------- Surveillance du site en ligne ----------

/// Dernière vérification de l'adresse publique d'un projet.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SiteStatus {
    /// Code HTTP, 0 si le site ne répond pas.
    code: u16,
    error: Option<String>,
    /// Jours avant l'expiration du certificat HTTPS.
    cert_days: Option<i64>,
    ms: u64,
    /// Secondes Unix.
    #[serde(default)]
    checked: u64,
}

impl SiteStatus {
    fn down(&self) -> bool {
        self.code == 0 || self.code >= 500
    }
}

/// État par projet : dernière vérification et jour (Unix / 86 400) du dernier rappel de certificat.
static SITES: std::sync::LazyLock<std::sync::Mutex<HashMap<String, (SiteStatus, u64)>>> = std::sync::LazyLock::new(Default::default);

/// Requête GET (.NET de Windows, 15 s au plus) : code HTTP et certificat. L'adresse passe par une variable
/// d'environnement, jamais dans le script.
const CHECK: &str = r#"$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.Encoding]::UTF8
try { [Net.ServicePointManager]::SecurityProtocol='Tls12, Tls13' } catch { [Net.ServicePointManager]::SecurityProtocol='Tls12' }
$sw=[Diagnostics.Stopwatch]::StartNew(); $code=0; $err=$null; $days=$null
$r=[Net.HttpWebRequest]::Create($env:RUCHE_SITE_URL); $r.Timeout=15000; $r.UserAgent='Ruche'
try { $resp=$r.GetResponse(); $code=[int]$resp.StatusCode; $resp.Close() }
catch [Net.WebException] { if ($_.Exception.Response) { $code=[int]$_.Exception.Response.StatusCode; $_.Exception.Response.Close() } else { $err=$_.Exception.Message } }
catch { $err=$_.Exception.Message }
try { $c=$r.ServicePoint.Certificate; if ($c) { $days=[int][Math]::Floor(([Security.Cryptography.X509Certificates.X509Certificate2]::new($c).NotAfter-(Get-Date)).TotalDays) } } catch {}
[pscustomobject]@{code=$code;error=$err;certDays=$days;ms=$sw.ElapsedMilliseconds} | ConvertTo-Json -Compress"#;

fn site_check(url: &str) -> SiteStatus {
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", CHECK]).env("RUCHE_SITE_URL", url).stdin(Stdio::null());
    services::win::no_window(&mut cmd);
    let mut status = cmd
        .output()
        .ok()
        .and_then(|o| serde_json::from_slice::<SiteStatus>(&o.stdout).ok())
        .unwrap_or(SiteStatus { code: 0, error: Some("vérification impossible".into()), cert_days: None, ms: 0, checked: 0 });
    status.checked = std::time::SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    status
}

/// Vérifie le site du projet `id`, garde le résultat et notifie : site tombé, revenu, certificat expirant (≤ 15 j, une fois par jour).
fn check_site(app: &AppHandle, id: &str, url: &str) -> SiteStatus {
    let now = site_check(url);
    let name = projects::find(app, id).map(|p| p.name).unwrap_or_else(|_| id.to_string());
    let action = serde_json::json!({ "module": "projects", "sub": id });
    let mut sites = SITES.lock().unwrap_or_else(|e| e.into_inner());
    let (before, cert_day) = sites.get(id).cloned().map_or((None, 0), |(s, d)| (Some(s), d));
    let was_down = before.as_ref().is_some_and(SiteStatus::down);
    if now.down() && !was_down {
        let why = now.error.clone().unwrap_or_else(|| format!("erreur HTTP {}", now.code));
        services::notify(app, format!("{name} : site en ligne injoignable"), format!("{url} : {why}"), "error", action.clone());
    } else if !now.down() && was_down {
        services::notify(app, format!("{name} : site de retour"), url.to_string(), "info", action.clone());
    }
    let today = now.checked / 86_400;
    let mut cert_day = cert_day;
    if let Some(days) = now.cert_days.filter(|d| *d <= 15) {
        if cert_day != today {
            cert_day = today;
            let body = if days < 0 { "Le certificat HTTPS a expiré.".to_string() } else { format!("Le certificat HTTPS expire dans {days} jour(s).") };
            services::notify(app, format!("{name} : certificat HTTPS"), body, "warning", action);
        }
    }
    sites.insert(id.to_string(), (now.clone(), cert_day));
    now
}

/// Surveillance de fond : toutes les 10 min, chaque projet dont la cible de déploiement a une adresse publique.
pub fn watch(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(60));
        for (id, t) in targets(&app).unwrap_or_default() {
            if let Some(url) = t.site_url.filter(|u| !u.is_empty()) {
                check_site(&app, &id, &url);
            }
        }
        std::thread::sleep(std::time::Duration::from_secs(9 * 60));
    });
}

/// Dernière vérification du site en ligne du projet ; `now` : vérifier tout de suite.
#[tauri::command(async)]
pub fn deploy_site_status(app: AppHandle, id: String, now: bool) -> Result<Option<SiteStatus>, String> {
    let url = targets(&app)?.remove(&id).and_then(|t| t.site_url).filter(|u| !u.is_empty());
    let Some(url) = url else { return Ok(None) };
    if now {
        return Ok(Some(check_site(&app, &id, &url)));
    }
    Ok(SITES.lock().unwrap_or_else(|e| e.into_inner()).get(&id).map(|(s, _)| s.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn site_urls() {
        let mut t = target("ftps");
        t.site_url = Some("https://mon-site.fr/".into());
        assert!(check(&t).is_ok());
        for bad in ["ftp://x.fr", "https://x.fr/a b", "https://x.fr/\"'"] {
            t.site_url = Some(bad.into());
            assert!(check(&t).is_err(), "{bad}");
        }
    }

    fn target(protocol: &str) -> Target {
        Target { protocol: protocol.into(), host: "ftp.example.com".into(), port: 21, user: "moi@site.fr".into(), remote_dir: "/www".into(), key: None, vendor: false, site_url: None }
    }

    #[test]
    fn checks() {
        assert!(check(&target("ftps")).is_ok());
        assert!(check(&target("ftp")).is_err());
        assert!(check(&target("sftp")).is_err()); // clé manquante
        let mut t = target("ftps");
        t.host = "-oProxyCommand=x".into();
        assert!(check(&t).is_err());
        t = target("ftps");
        t.remote_dir = "/www/../etc".into();
        assert!(check(&t).is_err());
        t.remote_dir = "www".into();
        assert!(check(&t).is_err());
    }

    #[test]
    fn scripts() {
        let files = vec!["index.php".to_string(), "src/a b.php".to_string(), "src/sub/c.php".to_string()];
        assert_eq!(parents(&files), ["src", "src/sub"]);
        let batch = sftp_batch(Path::new("C:/p"), "/www/", &files);
        assert!(batch.starts_with("-mkdir \"/www\"\n-mkdir \"/www/src\"\n-mkdir \"/www/src/sub\"\n"));
        assert!(batch.contains("put \"C:/p/src/a b.php\" \"/www/src/a b.php\"\n"));
        let cfg = curl_config(&target("ftps"), "p\"w", Path::new("C:/p"), &files[1..2]);
        assert!(cfg.contains("user = \"moi@site.fr:p\\\"w\"\n"));
        assert!(cfg.contains("url = \"ftp://ftp.example.com:21/www/src/a%20b.php\"\n"));
    }
}
