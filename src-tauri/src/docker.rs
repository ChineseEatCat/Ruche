//! Conteneurs Docker (§11.3) : API du moteur Docker Desktop, sur le tube nommé `\\.\pipe\docker_engine`.
//!
//! Pas de crate `bollard` : quelques requêtes HTTP/1.0 sur le tube suffisent (liste, démarrer / arrêter /
//! redémarrer, logs). Le frontend ne donne qu'un id ou un nom de conteneur, vérifié ici.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::Value;

pub(crate) const PIPE: &str = r"\\.\pipe\docker_engine";

/// Id ou nom de conteneur : lettres, chiffres, `_ . -` (rien qui change le chemin de la requête).
fn valid_ref(s: &str) -> bool {
    !s.is_empty() && s.len() <= 128 && s.chars().all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
}

fn not_running() -> String {
    "Docker Desktop n'est pas lancé".into()
}

/// Requête HTTP/1.0 sur le tube : le moteur répond puis ferme, sans découpage en morceaux.
fn request(method: &str, path: &str) -> Result<(u16, Vec<u8>), String> {
    let mut pipe = None;
    for _ in 0..5 {
        match std::fs::OpenOptions::new().read(true).write(true).open(PIPE) {
            Ok(p) => {
                pipe = Some(p);
                break;
            }
            // ERROR_PIPE_BUSY : toutes les instances du tube sont occupées, on réessaie
            Err(e) if e.raw_os_error() == Some(231) => std::thread::sleep(Duration::from_millis(100)),
            Err(_) => return Err(not_running()),
        }
    }
    let mut pipe = pipe.ok_or_else(not_running)?;
    write!(pipe, "{method} {path} HTTP/1.0\r\nHost: docker\r\nContent-Length: 0\r\n\r\n").map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    pipe.read_to_end(&mut raw).map_err(|e| e.to_string())?;
    parse_response(&raw)
}

/// Statut et corps d'une réponse HTTP (corps « chunked » décodé au besoin).
fn parse_response(raw: &[u8]) -> Result<(u16, Vec<u8>), String> {
    let end = raw.windows(4).position(|w| w == b"\r\n\r\n").ok_or("réponse Docker invalide")?;
    let head = String::from_utf8_lossy(&raw[..end]);
    let status = head.split_whitespace().nth(1).and_then(|s| s.parse().ok()).ok_or("réponse Docker invalide")?;
    let body = &raw[end + 4..];
    let chunked = head.lines().any(|l| l.to_ascii_lowercase().starts_with("transfer-encoding:") && l.to_ascii_lowercase().contains("chunked"));
    Ok((status, if chunked { dechunk(body) } else { body.to_vec() }))
}

fn dechunk(mut body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(eol) = body.windows(2).position(|w| w == b"\r\n") {
        let size = usize::from_str_radix(String::from_utf8_lossy(&body[..eol]).split(';').next().unwrap_or("").trim(), 16).unwrap_or(0);
        if size == 0 || body.len() < eol + 2 + size {
            break;
        }
        out.extend_from_slice(&body[eol + 2..eol + 2 + size]);
        body = &body[(eol + 4 + size).min(body.len())..];
    }
    out
}

/// Logs sans TTY : trames [flux, 0, 0, 0, taille sur 4 octets] puis le texte. Avec TTY : texte brut.
fn demux(body: &[u8]) -> String {
    let framed = body.len() >= 8 && body[0] <= 2 && body[1..4] == [0, 0, 0];
    if !framed {
        return String::from_utf8_lossy(body).into_owned();
    }
    let mut out = Vec::new();
    let mut rest = body;
    while rest.len() >= 8 {
        let size = u32::from_be_bytes([rest[4], rest[5], rest[6], rest[7]]) as usize;
        let end = (8 + size).min(rest.len());
        out.extend_from_slice(&rest[8..end]);
        rest = &rest[end..];
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Erreur du moteur (`{"message": "…"}`) pour un statut ≥ 400.
fn check(status: u16, body: &[u8]) -> Result<(), String> {
    if status < 400 {
        return Ok(());
    }
    let msg = serde_json::from_slice::<Value>(body).ok().and_then(|v| v["message"].as_str().map(String::from));
    Err(msg.unwrap_or_else(|| format!("Docker : erreur {status}")))
}

fn desktop_exe() -> PathBuf {
    PathBuf::from(std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into())).join(r"Docker\Docker\Docker Desktop.exe")
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockerInfo {
    installed: bool,
    running: bool,
    version: Option<String>,
}

#[tauri::command(async)]
pub fn docker_info() -> DockerInfo {
    let version = request("GET", "/version").ok().filter(|(s, _)| *s < 400).and_then(|(_, b)| {
        serde_json::from_slice::<Value>(&b).ok().and_then(|v| v["Version"].as_str().map(String::from))
    });
    DockerInfo { installed: version.is_some() || desktop_exe().is_file(), running: version.is_some(), version }
}

/// Lance Docker Desktop (chemin fixe de l'installation).
#[tauri::command(async)]
pub fn docker_start_desktop() -> Result<(), String> {
    let exe = desktop_exe();
    if !exe.is_file() {
        return Err("Docker Desktop n'est pas installé".into());
    }
    std::process::Command::new(exe).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[derive(Serialize)]
pub struct Container {
    id: String,
    name: String,
    image: String,
    /// `running`, `exited`, `paused`, `created`, `restarting`…
    state: String,
    /// Texte du moteur : « Up 3 minutes », « Exited (0) 2 hours ago ».
    status: String,
    /// `8080→80/tcp`
    ports: Vec<String>,
    /// Projet Docker Compose (label `com.docker.compose.project`).
    compose: Option<String>,
}

fn container(v: &Value) -> Container {
    let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    let mut ports: Vec<String> = v["Ports"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let private = p["PrivatePort"].as_u64()?;
            let kind = p["Type"].as_str().unwrap_or("tcp");
            Some(match p["PublicPort"].as_u64() {
                Some(public) => format!("{public}→{private}/{kind}"),
                None => format!("{private}/{kind}"),
            })
        })
        .collect();
    ports.dedup(); // même port publié en IPv4 et IPv6
    Container {
        id: s("Id").chars().take(12).collect(),
        name: v["Names"][0].as_str().unwrap_or_default().trim_start_matches('/').to_string(),
        image: s("Image"),
        state: s("State"),
        status: s("Status"),
        ports,
        compose: v["Labels"]["com.docker.compose.project"].as_str().map(String::from),
    }
}

#[tauri::command(async)]
pub fn docker_containers() -> Result<Vec<Container>, String> {
    let (status, body) = request("GET", "/containers/json?all=1")?;
    check(status, &body)?;
    let list: Vec<Value> = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    let mut out: Vec<Container> = list.iter().map(container).collect();
    out.sort_by(|a, b| a.compose.cmp(&b.compose).then_with(|| a.name.cmp(&b.name)));
    Ok(out)
}

/// `start`, `stop` ou `restart` (304 = déjà dans cet état : pas une erreur).
pub(crate) fn action(target: &str, action: &str) -> Result<(), String> {
    if !valid_ref(target) || !["start", "stop", "restart"].contains(&action) {
        return Err("conteneur ou action invalide".into());
    }
    let (status, body) = request("POST", &format!("/containers/{target}/{action}"))?;
    check(status, &body)
}

#[tauri::command(async)]
pub fn docker_action(id: String, action: String) -> Result<(), String> {
    self::action(&id, &action)
}

/// 300 dernières lignes de logs (stdout et stderr).
#[tauri::command(async)]
pub fn docker_logs(id: String) -> Result<String, String> {
    if !valid_ref(&id) {
        return Err("conteneur invalide".into());
    }
    let (status, body) = request("GET", &format!("/containers/{id}/logs?stdout=1&stderr=1&tail=300"))?;
    check(status, &body)?;
    Ok(demux(&body))
}

/// Conteneur arrêté de lui-même (plantage, mémoire épuisée) : code de sortie non nul, sans `stop` ni `kill` demandé.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Died {
    name: String,
    exit_code: String,
}

/// Arrêts inattendus entre `since` (inclus) et maintenant (exclu), en secondes Unix. Renvoie aussi la fin de la fenêtre,
/// à redonner au prochain appel.
#[tauri::command(async)]
pub fn docker_died(since: i64) -> Result<(Vec<Died>, i64), String> {
    let until = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?.as_secs() as i64;
    if since >= until {
        return Ok((Vec::new(), since));
    }
    // 30 s de plus en arrière : `docker stop` attend jusqu'à 10 s entre `kill` et `die`
    // filters = {"type":["container"],"event":["die","kill","stop"]}
    let (status, body) = request(
        "GET",
        &format!(
            "/events?since={}&until={until}&filters=%7B%22type%22%3A%5B%22container%22%5D%2C%22event%22%3A%5B%22die%22%2C%22kill%22%2C%22stop%22%5D%7D",
            since - 30
        ),
    )?;
    check(status, &body)?;
    Ok((unexpected(&body, since, until), until))
}

/// Événements du moteur (un objet JSON par ligne) : `die` dans la fenêtre, code non nul, aucun `kill` / `stop` du même conteneur.
fn unexpected(body: &[u8], since: i64, until: i64) -> Vec<Died> {
    let events: Vec<Value> = serde_json::Deserializer::from_slice(body).into_iter().filter_map(Result::ok).collect();
    let asked = |id: &Value| events.iter().any(|e| &e["Actor"]["ID"] == id && matches!(e["Action"].as_str(), Some("kill" | "stop")));
    events
        .iter()
        .filter(|e| e["Action"] == "die" && (since..until).contains(&e["time"].as_i64().unwrap_or(0)) && !asked(&e["Actor"]["ID"]))
        .filter_map(|e| {
            let a = &e["Actor"]["Attributes"];
            let code = a["exitCode"].as_str().filter(|c| *c != "0")?;
            Some(Died { name: a["name"].as_str().unwrap_or("conteneur").to_string(), exit_code: code.to_string() })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_and_logs() {
        let (s, b) = parse_response(b"HTTP/1.0 200 OK\r\nContent-Type: application/json\r\n\r\n[]").unwrap();
        assert_eq!((s, b.as_slice()), (200, &b"[]"[..]));
        let (s, b) = parse_response(b"HTTP/1.1 404 Not Found\r\nTransfer-Encoding: chunked\r\n\r\n4\r\nabcd\r\n2\r\nef\r\n0\r\n\r\n").unwrap();
        assert_eq!((s, b.as_slice()), (404, &b"abcdef"[..]));
        let mut framed = vec![1, 0, 0, 0, 0, 0, 0, 3];
        framed.extend(b"ok\n");
        framed.extend([2, 0, 0, 0, 0, 0, 0, 4]);
        framed.extend(b"err\n");
        assert_eq!(demux(&framed), "ok\nerr\n");
        assert_eq!(demux(b"tty brut"), "tty brut");
        assert!(check(409, br#"{"message":"conflit"}"#).unwrap_err() == "conflit");
        assert!(valid_ref("ma-base_1.2") && !valid_ref("../x") && !valid_ref("a?b") && !valid_ref(""));
    }

    #[test]
    fn unexpected_deaths() {
        let ev = |id: &str, action: &str, code: &str, t: i64| {
            format!(r#"{{"Type":"container","Action":"{action}","Actor":{{"ID":"{id}","Attributes":{{"name":"c{id}","exitCode":"{code}"}}}},"time":{t}}}"#)
        };
        let body = [
            ev("1", "die", "1", 100),  // plantage : signalé
            ev("2", "kill", "", 95),   // docker stop : kill puis die, pas signalé
            ev("2", "die", "143", 101),
            ev("3", "die", "0", 102),  // fin normale : pas signalé
            ev("4", "die", "137", 90), // avant la fenêtre : déjà vu
        ]
        .join("
");
        let died = unexpected(body.as_bytes(), 100, 110);
        assert_eq!(died.iter().map(|d| (d.name.as_str(), d.exit_code.as_str())).collect::<Vec<_>>(), [("c1", "1")]);
    }

    #[test]
    fn container_json() {
        let v: Value = serde_json::from_str(
            r#"{"Id":"0123456789abcdef","Names":["/web"],"Image":"nginx","State":"running","Status":"Up 2 minutes",
            "Ports":[{"IP":"0.0.0.0","PrivatePort":80,"PublicPort":8080,"Type":"tcp"},{"IP":"::","PrivatePort":80,"PublicPort":8080,"Type":"tcp"}],
            "Labels":{"com.docker.compose.project":"site"}}"#,
        )
        .unwrap();
        let c = container(&v);
        assert_eq!((c.id.as_str(), c.name.as_str(), c.ports.clone(), c.compose.as_deref()), ("0123456789ab", "web", vec!["8080→80/tcp".to_string()], Some("site")));
    }
}
