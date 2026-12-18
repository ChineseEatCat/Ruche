//! GitHub (§11.3) : connexion OAuth « device flow », dépôts, pull requests, issues, notifications.
//!
//! Le jeton est rangé dans le Gestionnaire d'identification Windows. Il n'est jamais renvoyé à l'interface,
//! jamais écrit dans un fichier ni passé en ligne de commande : curl lit l'en-tête sur son entrée standard.
//! L'application OAuth est celle de l'utilisateur (Client ID public, saisi dans Ruche).

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager};

use crate::{secrets, services};

const SECRET: &str = "ruche/github/token";
const SCOPES: &str = "repo notifications read:user";

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    client_id: Option<String>,
    login: Option<String>,
}

fn config_file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("github.json"))
}

fn load(app: &AppHandle) -> Config {
    config_file(app).ok().and_then(|f| fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save(app: &AppHandle, c: &Config) -> Result<(), String> {
    let f = config_file(app)?;
    crate::write_json(&f, c)
}

/// Connexion en cours : device_code gardé côté Rust.
#[derive(Default)]
pub struct Login {
    device: Mutex<Option<(String, u64)>>,
    cancel: AtomicBool,
}

// ---------- HTTP ----------

enum Input<'a> {
    /// Requête anonyme (dépôt public).
    None,
    /// Jeton : en-tête Authorization lu par curl sur stdin.
    Token(&'a str),
    /// Formulaire envoyé par stdin (device_code…).
    Form(String),
}

/// Requête HTTPS : (statut, JSON).
fn request(method: &str, url: &str, input: Input) -> Result<(u16, Value), String> {
    let mut cmd = Command::new(services::system32("curl.exe"));
    cmd.args(["-sS", "--proto", "=https", "--proto-redir", "=https", "--max-time", "20", "-A", "Ruche", "-X", method])
        .args(["-H", if url.starts_with("https://api.github.com/") { "Accept: application/vnd.github+json" } else { "Accept: application/json" }])
        .args(["-H", "X-GitHub-Api-Version: 2022-11-28", "-w", "\n%{http_code}"]);
    let stdin = match input {
        Input::Token(t) => {
            cmd.args(["-H", "@-"]);
            if method != "GET" {
                cmd.args(["-d", ""]); // Content-Length: 0 (PUT / PATCH sans corps)
            }
            format!("Authorization: Bearer {t}\n")
        }
        Input::Form(body) => {
            cmd.args(["--data-binary", "@-"]);
            body
        }
        Input::None => String::new(),
    };
    cmd.arg(url).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    services::win::no_window(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).map_err(|e| e.to_string())?;
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("GitHub injoignable : {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    parse(&String::from_utf8_lossy(&out.stdout))
}

/// Sortie de curl : corps, puis le statut sur la dernière ligne (`-w`).
fn parse(text: &str) -> Result<(u16, Value), String> {
    let (body, code) = text.rsplit_once('\n').ok_or("réponse GitHub invalide")?;
    let status = code.trim().parse().map_err(|_| "réponse GitHub invalide")?;
    Ok((status, serde_json::from_str(body).unwrap_or(Value::Null)))
}

/// Un jeton GitHub est enregistré.
pub(crate) fn connected() -> bool {
    secrets::get(SECRET).is_some()
}

/// Télécharge un fichier de release par l'API vers `dest`, avec le jeton s'il y en a un (dépôt privé).
/// curl ne renvoie pas l'en-tête Authorization à l'hôte de stockage vers lequel GitHub redirige.
pub(crate) fn download(asset_url: &str, dest: &std::path::Path) -> Result<(), String> {
    let token = secrets::get(SECRET);
    let mut cmd = Command::new(services::system32("curl.exe"));
    cmd.args(["-sSfL", "--proto", "=https", "--proto-redir", "=https", "--max-time", "600", "-A", "Ruche"])
        .args(["-H", "Accept: application/octet-stream"]);
    if token.is_some() {
        cmd.args(["-H", "@-"]);
    }
    cmd.arg("-o")
        .arg(dest)
        .arg(asset_url)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    services::win::no_window(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let header = token.map(|t| format!("Authorization: Bearer {t}\n")).unwrap_or_default();
    child.stdin.take().unwrap().write_all(header.as_bytes()).map_err(|e| e.to_string())?;
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("téléchargement impossible : {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(())
}

/// GET anonyme de l'API (dépôt public) : limité à 60 requêtes par heure et par adresse IP.
pub(crate) fn public_get(path: &str) -> Result<Value, String> {
    match request("GET", &format!("https://api.github.com{path}"), Input::None)? {
        (200, v) => Ok(v),
        (status, v) => Err(v["message"].as_str().map_or_else(|| format!("GitHub : erreur {status}"), String::from)),
    }
}

/// Appel de l'API avec le jeton. 401 : jeton révoqué, on se déconnecte.
pub(crate) fn api(app: &AppHandle, method: &str, path: &str) -> Result<Value, String> {
    let token = secrets::get(SECRET).ok_or("non connecté à GitHub")?;
    let (status, v) = request(method, &format!("https://api.github.com{path}"), Input::Token(&token))?;
    if status == 401 {
        logout(app);
        return Err("session GitHub expirée : reconnecte-toi".into());
    }
    if status >= 400 {
        return Err(v["message"].as_str().map(|m| format!("GitHub : {m}")).unwrap_or_else(|| format!("GitHub : erreur {status}")));
    }
    Ok(v)
}

fn logout(app: &AppHandle) {
    secrets::delete(SECRET);
    let mut c = load(app);
    c.login = None;
    let _ = save(app, &c);
}

// ---------- Connexion ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    client_id: Option<String>,
    login: Option<String>,
}

#[tauri::command(async)]
pub fn github_status(app: AppHandle) -> Status {
    let c = load(&app);
    // Compte enregistré mais jeton disparu (Gestionnaire d'identification vidé) : déconnecté
    let login = c.login.filter(|_| secrets::get(SECRET).is_some());
    Status { client_id: c.client_id, login }
}

/// Client ID de l'application OAuth de l'utilisateur (`Ov23li…` ; valeur publique).
#[tauri::command(async)]
pub fn github_set_client_id(app: AppHandle, client_id: String) -> Result<(), String> {
    let id = client_id.trim();
    if !(8..=40).contains(&id.len()) || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '.') {
        return Err("Client ID invalide".into());
    }
    let mut c = load(&app);
    c.client_id = Some(id.to_string());
    save(&app, &c)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceCode {
    user_code: String,
    verification_uri: String,
    expires_in: u64,
}

/// Étape 1 : code à saisir sur github.com/login/device.
#[tauri::command(async)]
pub fn github_login_start(app: AppHandle) -> Result<DeviceCode, String> {
    let client_id = load(&app).client_id.ok_or("Client ID manquant")?;
    let (status, v) = request("POST", "https://github.com/login/device/code", Input::Form(format!("client_id={client_id}&scope={}", SCOPES.replace(' ', "%20"))))?;
    let s = |k: &str| v[k].as_str().map(String::from);
    let (Some(device), Some(user_code), Some(uri)) = (s("device_code"), s("user_code"), s("verification_uri")) else {
        return Err(match v["error"].as_str() {
            Some("device_flow_disabled") => "coche « Enable Device Flow » dans les réglages de ton application OAuth".into(),
            Some("unauthorized_client" | "incorrect_client_credentials") => "Client ID inconnu de GitHub".into(),
            _ => format!("GitHub : erreur {status}"),
        });
    };
    let state = app.state::<Login>();
    *state.device.lock().unwrap() = Some((device, v["interval"].as_u64().unwrap_or(5)));
    state.cancel.store(false, Ordering::SeqCst);
    Ok(DeviceCode { user_code, verification_uri: uri, expires_in: v["expires_in"].as_u64().unwrap_or(900) })
}

/// Étape 2 : attend que l'utilisateur autorise Ruche sur GitHub, range le jeton, renvoie le pseudo.
#[tauri::command(async)]
pub fn github_login_wait(app: AppHandle) -> Result<String, String> {
    let client_id = load(&app).client_id.ok_or("Client ID manquant")?;
    let state = app.state::<Login>();
    let (device, mut interval) = state.device.lock().unwrap().clone().ok_or("aucune connexion en cours")?;
    let start = Instant::now();
    let token = loop {
        // Attente par petits pas pour réagir vite à « Annuler »
        let until = Instant::now() + Duration::from_secs(interval);
        while Instant::now() < until {
            if state.cancel.load(Ordering::SeqCst) {
                return Err("connexion annulée".into());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        if start.elapsed() > Duration::from_secs(900) {
            return Err("code expiré : recommence".into());
        }
        let form = format!("client_id={client_id}&device_code={device}&grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Adevice_code");
        let (_, v) = request("POST", "https://github.com/login/oauth/access_token", Input::Form(form))?;
        if let Some(t) = v["access_token"].as_str() {
            break t.to_string();
        }
        match v["error"].as_str() {
            Some("authorization_pending") => {}
            Some("slow_down") => interval = v["interval"].as_u64().unwrap_or(interval + 5),
            Some("expired_token") => return Err("code expiré : recommence".into()),
            Some("access_denied") => return Err("connexion refusée sur GitHub".into()),
            other => return Err(format!("GitHub : {}", other.unwrap_or("réponse inattendue"))),
        }
    };
    *state.device.lock().unwrap() = None;
    secrets::set(SECRET, &token)?;
    let login = api(&app, "GET", "/user")?["login"].as_str().ok_or("compte GitHub illisible")?.to_string();
    let mut c = load(&app);
    c.login = Some(login.clone());
    save(&app, &c)?;
    Ok(login)
}

#[tauri::command]
pub fn github_login_cancel(app: AppHandle) {
    app.state::<Login>().cancel.store(true, Ordering::SeqCst);
}

#[tauri::command(async)]
pub fn github_logout(app: AppHandle) {
    logout(&app);
}

// ---------- Données ----------

fn s(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or_default().to_string()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Repo {
    name: String,
    description: String,
    private: bool,
    fork: bool,
    archived: bool,
    /// Dépôt d'une organisation ou d'un autre compte (collaborateur).
    owner: String,
    language: String,
    topics: Vec<String>,
    homepage: String,
    stars: u64,
    forks: u64,
    issues: u64,
    branch: String,
    updated: String,
    url: String,
}

#[tauri::command(async)]
pub fn github_repos(app: AppHandle) -> Result<Vec<Repo>, String> {
    let list = api(&app, "GET", "/user/repos?sort=pushed&per_page=100")?;
    Ok(list
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| Repo {
            name: s(r, "full_name"),
            description: s(r, "description"),
            private: r["private"].as_bool().unwrap_or(false),
            fork: r["fork"].as_bool().unwrap_or(false),
            archived: r["archived"].as_bool().unwrap_or(false),
            owner: s(&r["owner"], "login"),
            language: s(r, "language"),
            topics: r["topics"].as_array().into_iter().flatten().filter_map(|t| t.as_str().map(String::from)).collect(),
            homepage: s(r, "homepage"),
            stars: r["stargazers_count"].as_u64().unwrap_or(0),
            forks: r["forks_count"].as_u64().unwrap_or(0),
            issues: r["open_issues_count"].as_u64().unwrap_or(0),
            branch: s(r, "default_branch"),
            updated: s(r, "pushed_at"),
            url: s(r, "html_url"),
        })
        .collect())
}

#[derive(Serialize)]
pub struct Commit {
    sha: String,
    message: String,
    author: String,
    date: String,
    url: String,
}

#[derive(Serialize)]
pub struct RepoDetail {
    commits: Vec<Commit>,
    /// Langages et nombre d'octets, du plus utilisé au moins utilisé.
    languages: Vec<(String, u64)>,
    /// Pull requests ouvertes (les issues de GitHub les comptent aussi).
    pulls: u64,
}

/// Derniers commits, langages et pull requests ouvertes d'un dépôt.
#[tauri::command(async)]
pub fn github_repo_detail(app: AppHandle, repo: String) -> Result<RepoDetail, String> {
    let ok = repo.split('/').count() == 2 && repo.chars().all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c));
    if !ok {
        return Err("nom de dépôt invalide".into());
    }
    let commits = api(&app, "GET", &format!("/repos/{repo}/commits?per_page=8")).unwrap_or_default();
    let langs = api(&app, "GET", &format!("/repos/{repo}/languages")).unwrap_or_default();
    let pulls = api(&app, "GET", &format!("/search/issues?q=repo%3A{repo}+is%3Apr+is%3Aopen&per_page=1")).unwrap_or_default();
    let mut languages: Vec<(String, u64)> = langs.as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.as_u64().unwrap_or(0))).collect();
    languages.sort_by(|a, b| b.1.cmp(&a.1));
    Ok(RepoDetail {
        commits: commits
            .as_array()
            .into_iter()
            .flatten()
            .map(|c| Commit {
                sha: s(c, "sha").chars().take(7).collect(),
                message: s(&c["commit"], "message").lines().next().unwrap_or_default().to_string(),
                author: c["author"]["login"].as_str().map(String::from).unwrap_or_else(|| s(&c["commit"]["author"], "name")),
                date: s(&c["commit"]["author"], "date"),
                url: s(c, "html_url"),
            })
            .collect(),
        languages,
        pulls: pulls["total_count"].as_u64().unwrap_or(0),
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    number: u64,
    title: String,
    repo: String,
    author: String,
    comments: u64,
    draft: bool,
    updated: String,
    url: String,
}

/// Pull requests ou issues ouvertes qui me concernent (auteur, assigné, mentionné, relecteur).
#[tauri::command(async)]
pub fn github_items(app: AppHandle, kind: String) -> Result<Vec<Item>, String> {
    if kind != "pr" && kind != "issue" {
        return Err("type inconnu".into());
    }
    let login = load(&app).login.ok_or("non connecté à GitHub")?;
    let q = format!("is%3Aopen+is%3A{kind}+involves%3A{login}+archived%3Afalse");
    let v = api(&app, "GET", &format!("/search/issues?q={q}&sort=updated&per_page=30"))?;
    Ok(v["items"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|i| Item {
            number: i["number"].as_u64().unwrap_or(0),
            title: s(i, "title"),
            repo: s(i, "repository_url").trim_start_matches("https://api.github.com/repos/").to_string(),
            author: i["user"]["login"].as_str().unwrap_or_default().to_string(),
            comments: i["comments"].as_u64().unwrap_or(0),
            draft: i["draft"].as_bool().unwrap_or(false),
            updated: s(i, "updated_at"),
            url: s(i, "html_url"),
        })
        .collect())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notif {
    id: String,
    title: String,
    /// `PullRequest`, `Issue`, `Release`, `Discussion`, `CheckSuite`…
    kind: String,
    /// `review_requested`, `mention`, `assign`, `ci_activity`…
    reason: String,
    repo: String,
    updated: String,
    url: String,
}

/// Lien web d'une notification : l'API donne `api.github.com/repos/o/r/pulls/12`.
fn web_url(n: &Value) -> String {
    let repo = n["repository"]["html_url"].as_str().unwrap_or("https://github.com/notifications");
    match n["subject"]["url"].as_str() {
        Some(u) if u.contains("/pulls/") || u.contains("/issues/") => {
            u.replacen("https://api.github.com/repos/", "https://github.com/", 1).replacen("/pulls/", "/pull/", 1)
        }
        _ if n["subject"]["type"] == "Release" => format!("{repo}/releases"),
        _ if n["subject"]["type"] == "CheckSuite" => format!("{repo}/actions"),
        _ => repo.to_string(),
    }
}

/// Notifications non lues.
#[tauri::command(async)]
pub fn github_notifications(app: AppHandle) -> Result<Vec<Notif>, String> {
    let v = api(&app, "GET", "/notifications?per_page=50")?;
    Ok(v.as_array()
        .into_iter()
        .flatten()
        .map(|n| Notif {
            id: s(n, "id"),
            title: n["subject"]["title"].as_str().unwrap_or_default().to_string(),
            kind: n["subject"]["type"].as_str().unwrap_or_default().to_string(),
            reason: s(n, "reason"),
            repo: n["repository"]["full_name"].as_str().unwrap_or_default().to_string(),
            updated: s(n, "updated_at"),
            url: web_url(n),
        })
        .collect())
}

/// Marque une notification comme lue ; sans id, toutes.
#[tauri::command(async)]
pub fn github_mark_read(app: AppHandle, id: Option<String>) -> Result<(), String> {
    match id {
        Some(id) if !id.is_empty() && id.len() <= 30 && id.chars().all(|c| c.is_ascii_digit()) => api(&app, "PATCH", &format!("/notifications/threads/{id}")).map(|_| ()),
        Some(_) => Err("notification inconnue".into()),
        None => api(&app, "PUT", "/notifications").map(|_| ()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curl_output_and_links() {
        let (s, v) = parse("{\"login\":\"x\"}\n200").unwrap();
        assert_eq!((s, v["login"].as_str()), (200, Some("x")));
        assert_eq!(parse("\n205").unwrap().0, 205);
        let n: Value = serde_json::json!({ "repository": { "html_url": "https://github.com/o/r" }, "subject": { "type": "PullRequest", "url": "https://api.github.com/repos/o/r/pulls/12" } });
        assert_eq!(web_url(&n), "https://github.com/o/r/pull/12");
        let n: Value = serde_json::json!({ "repository": { "html_url": "https://github.com/o/r" }, "subject": { "type": "Release", "url": "https://api.github.com/repos/o/r/releases/1" } });
        assert_eq!(web_url(&n), "https://github.com/o/r/releases");
    }

    /// Requête réelle sans jeton : l'API répond (statut + JSON) via curl.
    #[test]
    #[ignore]
    fn real_request() {
        let (status, v) = request("GET", "https://api.github.com/users/octocat", Input::None).unwrap();
        assert_eq!((status, v["login"].as_str()), (200, Some("octocat")));
    }
}
