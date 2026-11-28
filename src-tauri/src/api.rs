//! Testeur d'API (Outils dev, §11.3) : envoie une requête HTTP avec le curl.exe de Windows et renvoie la réponse.
//!
//! Sécurité : curl.exe de System32, sans shell ; méthode, adresse et en-têtes vérifiés. En-têtes et corps passent
//! par des fichiers temporaires (jamais sur la ligne de commande : un jeton serait visible des autres programmes),
//! supprimés après l'envoi. http et https seulement, redirections non suivies.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::services;

/// Corps de réponse affiché au plus (au-delà : `truncated`).
const MAX_BODY: usize = 2 * 1024 * 1024;
const METHODS: &[&str] = &["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];

#[derive(Deserialize)]
pub struct ApiCall {
    method: String,
    url: String,
    headers: Vec<(String, String)>,
    body: Option<String>,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ApiResponse {
    status: u16,
    status_text: String,
    headers: Vec<(String, String)>,
    body: String,
    truncated: bool,
    elapsed_ms: u64,
    size: u64,
}

fn validate(call: &ApiCall) -> Result<(), String> {
    if !METHODS.contains(&call.method.as_str()) {
        return Err("méthode inconnue".into());
    }
    let url = call.url.trim();
    let scheme = url.split_once("://").map(|(s, _)| s.to_ascii_lowercase());
    if !matches!(scheme.as_deref(), Some("http" | "https")) || url.len() > 8000 || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("adresse invalide : http:// ou https://, sans espace".into());
    }
    for (k, v) in &call.headers {
        if k.is_empty() || !k.chars().all(|c| c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c)) {
            return Err(format!("nom d'en-tête invalide : {k}"));
        }
        if v.contains(['\r', '\n']) {
            return Err(format!("valeur d'en-tête sur plusieurs lignes : {k}"));
        }
    }
    Ok(())
}

/// Dernier bloc d'en-têtes (après un éventuel `100 Continue`) : texte du statut et en-têtes.
fn parse_head(text: &str) -> (String, Vec<(String, String)>) {
    let block = text.split("\r\n\r\n").map(str::trim).filter(|b| !b.is_empty()).last().unwrap_or_default();
    let mut lines = block.lines();
    let status = lines.next().unwrap_or_default().splitn(3, ' ').nth(2).unwrap_or_default().trim().to_string();
    let headers = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).collect();
    (status, headers)
}

/// Dossier temporaire supprimé à la fin, même en cas d'erreur.
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[tauri::command(async)]
pub fn api_send(app: AppHandle, call: ApiCall) -> Result<ApiResponse, String> {
    validate(&call)?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    let dir = Scratch(app.path().app_data_dir().map_err(|e| e.to_string())?.join("api-tmp").join(stamp.to_string()));
    fs::create_dir_all(&dir.0).map_err(|e| e.to_string())?;
    let file = |n: &str| dir.0.join(n);

    let mut headers = call.headers.clone();
    let body = call.body.filter(|b| !b.is_empty() && !matches!(call.method.as_str(), "GET" | "HEAD"));
    // Corps JSON sans Content-Type : curl enverrait application/x-www-form-urlencoded
    if body.as_deref().is_some_and(|b| b.trim_start().starts_with(['{', '['])) && !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("content-type")) {
        headers.push(("Content-Type".into(), "application/json".into()));
    }
    fs::write(file("headers.txt"), headers.iter().map(|(k, v)| format!("{k}: {v}\n")).collect::<String>()).map_err(|e| e.to_string())?;

    let mut cmd = Command::new(services::system32("curl.exe"));
    cmd.args(["-sS", "--compressed", "--proto", "=http,https", "-m", "30", "-w", "%{http_code} %{time_total} %{size_download}"]);
    // HEAD : -I (avec -X HEAD, curl attendrait un corps)
    if call.method == "HEAD" { cmd.arg("-I") } else { cmd.arg("-X").arg(&call.method) };
    cmd.arg("-H").arg(format!("@{}", file("headers.txt").display()));
    if let Some(b) = &body {
        fs::write(file("body.txt"), b).map_err(|e| e.to_string())?;
        cmd.arg("--data-binary").arg(format!("@{}", file("body.txt").display()));
    }
    cmd.arg("-o").arg(file("out.body")).arg("-D").arg(file("out.head")).arg("--url").arg(call.url.trim());
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    services::win::no_window(&mut cmd);
    let out = cmd.output().map_err(|e| format!("curl.exe : {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(err.trim().trim_start_matches("curl: ").to_string());
    }

    let stats = String::from_utf8_lossy(&out.stdout).to_string();
    let mut it = stats.split_whitespace();
    let status = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let elapsed_ms = it.next().and_then(|s| s.parse::<f64>().ok()).map_or(0, |s| (s * 1000.0).round() as u64);
    let size = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let (status_text, headers) = parse_head(&fs::read_to_string(file("out.head")).unwrap_or_default());
    let raw = fs::read(file("out.body")).unwrap_or_default();
    let truncated = raw.len() > MAX_BODY;
    let body = if raw.contains(&0) { format!("(binaire, {} octets)", raw.len()) } else { String::from_utf8_lossy(&raw[..raw.len().min(MAX_BODY)]).into_owned() };
    Ok(ApiResponse { status, status_text, headers, body, truncated, elapsed_ms, size })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn head_after_continue() {
        let (status, headers) = parse_head("HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 404 Not Found\r\nContent-Type: application/json\r\nX-A: b:c\r\n\r\n");
        assert_eq!(status, "Not Found");
        assert_eq!(headers, [("Content-Type".to_string(), "application/json".to_string()), ("X-A".to_string(), "b:c".to_string())]);
        // HTTP/2 : pas de texte de statut
        assert_eq!(parse_head("HTTP/2 200\r\ndate: x\r\n\r\n").0, "");
    }

    #[test]
    fn checks() {
        let call = |method: &str, url: &str, h: (&str, &str)| ApiCall { method: method.into(), url: url.into(), headers: vec![(h.0.into(), h.1.into())], body: None };
        assert!(validate(&call("GET", "http://localhost:8000/api", ("Accept", "application/json"))).is_ok());
        assert!(validate(&call("GET", "file:///C:/Windows/win.ini", ("A", "b"))).is_err());
        assert!(validate(&call("GET", "http://x/ -o C:\\a", ("A", "b"))).is_err());
        assert!(validate(&call("TRACE", "http://x", ("A", "b"))).is_err());
        assert!(validate(&call("GET", "http://x", ("A", "b\r\nX-Injected: 1"))).is_err());
        assert!(validate(&call("GET", "http://x", ("Bad Name", "b"))).is_err());
    }
}
