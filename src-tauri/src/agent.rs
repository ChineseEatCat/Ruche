//! Lien avec les assistants de code (Claude Code, Codex, Copilot…) : `ruche.exe agent <commande>` écrit en JSON
//! le contexte de développement que Ruche connaît (projets, services, erreurs PHP, dumps, requêtes SQL, mails de
//! dev), et une compétence (Agent Skill : `SKILL.md`) installée dans le dossier de l'assistant lui apprend ces
//! commandes. Lecture seule : rien n'est démarré ni modifié, jamais de mot de passe ni de valeur de `.env`.

use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

use crate::projects::Project;
use crate::services::ServiceConfig;

/// Mode ligne de commande : `Some(code de sortie)` si Ruche a été lancée avec `agent` ou `mcp`.
pub fn entry() -> Option<i32> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("mcp") {
        mcp();
        return Some(0);
    }
    if args.first().map(String::as_str) != Some("agent") {
        return None;
    }
    let out = run(&args[1..]).unwrap_or_else(|e| json!({ "error": e }));
    println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
    Some(if out.get("error").is_some() { 1 } else { 0 })
}

fn data_dir() -> Result<PathBuf, String> {
    let appdata = std::env::var_os("APPDATA").ok_or("APPDATA absent")?;
    Ok(PathBuf::from(appdata).join("fr.noann.ruche"))
}

fn read_json<T: serde::de::DeserializeOwned + Default>(file: &str) -> T {
    data_dir().ok().and_then(|d| fs::read_to_string(d.join(file)).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn projects() -> Vec<Project> {
    let mut list: Vec<Project> = read_json("projects.json");
    crate::projects::localize(&mut list);
    list
}

fn services() -> Vec<ServiceConfig> {
    read_json::<Option<crate::services::Config>>("services.json").map(|c| c.services).unwrap_or_default()
}

/// Projet par id, nom (sans casse) ou chemin ; sans argument, celui qui contient le dossier courant.
fn project(arg: Option<&String>) -> Result<Project, String> {
    let all = projects();
    let found = match arg {
        Some(a) => all.into_iter().find(|p| p.id == *a || p.name.eq_ignore_ascii_case(a) || same_dir(Path::new(&p.path), Path::new(a))),
        None => {
            let here = std::env::current_dir().map_err(|e| e.to_string())?;
            let here = fs::canonicalize(&here).unwrap_or(here);
            all.into_iter().filter(|p| fs::canonicalize(&p.path).is_ok_and(|d| here.starts_with(d))).max_by_key(|p| p.path.len())
        }
    };
    found.ok_or_else(|| "projet inconnu de Ruche (voir `ruche agent projects`)".into())
}

fn same_dir(a: &Path, b: &Path) -> bool {
    matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(x), Ok(y)) if x == y)
}

fn listening(port: u16) -> bool {
    TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_millis(250)).is_ok()
}

/// Fin d'un fichier texte (`max` octets au plus), en lignes.
fn tail(file: &Path, max: u64) -> Vec<String> {
    let Ok(mut f) = fs::File::open(file) else { return Vec::new() };
    let size = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut buf = Vec::new();
    if f.seek(SeekFrom::Start(size.saturating_sub(max))).is_ok() {
        let _ = f.read_to_end(&mut buf);
    }
    let text = String::from_utf8_lossy(&buf);
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    if size > max && !lines.is_empty() {
        lines.remove(0); // ligne coupée
    }
    lines
}

/// Noms des variables des `.env` du projet, sans leurs valeurs.
fn env_keys(dir: &Path) -> Vec<String> {
    let mut keys: Vec<String> = [".env", ".env.local"]
        .iter()
        .filter_map(|f| fs::read_to_string(dir.join(f)).ok())
        .flat_map(|t| crate::databases::env_vars(&t).into_keys().collect::<Vec<_>>())
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

fn arg_n(args: &[String], i: usize, default: usize) -> usize {
    args.get(i).and_then(|a| a.parse().ok()).unwrap_or(default).clamp(1, 500)
}

const HELP: &str = "commandes : projects | project [projet] | services | errors [projet] [n] | dumps [projet] [n] | queries [projet] [n] | mails [n]";

fn run(args: &[String]) -> Result<Value, String> {
    let cmd = args.first().map(String::as_str).unwrap_or("help");
    let services = services();
    let service_json = |s: &ServiceConfig| json!({ "id": s.id, "name": s.name, "kind": s.kind, "port": s.port, "running": listening(s.port) });
    Ok(match cmd {
        "projects" => json!(projects().iter().map(|p| json!({ "id": p.id, "name": p.name, "path": p.path, "kind": p.kind, "localUrl": p.local_url })).collect::<Vec<_>>()),
        "project" => {
            let p = project(args.get(1))?;
            let db = p.database.as_ref().and_then(|id| read_json::<Vec<crate::databases::Connection>>("databases.json").into_iter().find(|c| c.id == *id));
            json!({
                "id": p.id, "name": p.name, "path": p.path, "kind": p.kind, "localUrl": p.local_url, "host": p.host,
                "php": p.php, "nodeVersion": p.node_version, "npmScript": p.npm_script,
                "services": services.iter().filter(|s| p.services.contains(&s.id)).map(service_json).collect::<Vec<_>>(),
                "database": db.map(|c| json!({ "driver": c.driver, "host": c.host, "port": c.port, "user": c.user, "database": c.database, "readOnly": c.read_only })),
                "envKeys": env_keys(Path::new(&p.path)),
            })
        }
        "services" => json!(services.iter().map(service_json).collect::<Vec<_>>()),
        "errors" => {
            let p = project(args.get(1))?;
            let n = arg_n(args, 2, 60);
            let files = crate::projects::error_log_files(&services, &p);
            json!(files
                .iter()
                .map(|f| {
                    let lines = tail(f, 128 * 1024);
                    json!({ "file": f, "lines": lines[lines.len().saturating_sub(n)..] })
                })
                .collect::<Vec<_>>())
        }
        "dumps" => {
            let p = project(args.get(1))?;
            let file = data_dir()?.join("dumps").join(format!("{}.jsonl", crate::dumps::safe(&p.id)));
            let lines = tail(&file, 2 * 1024 * 1024);
            let n = arg_n(args, 2, 30);
            json!(lines[lines.len().saturating_sub(n)..].iter().filter_map(|l| serde_json::from_str::<Value>(l).ok()).collect::<Vec<_>>())
        }
        "queries" => {
            let p = project(args.get(1))?;
            let db = p.database.as_ref().and_then(|id| read_json::<Vec<crate::databases::Connection>>("databases.json").into_iter().find(|c| c.id == *id)).and_then(|c| c.database);
            let file = data_dir()?.join(r"sqllog\queries.log");
            if !file.is_file() {
                return Err("suivi des requêtes SQL arrêté (fiche projet > Requêtes SQL > Suivre les requêtes)".into());
            }
            let text = tail(&file, 4 * 1024 * 1024).join("\n");
            let queries = crate::sqllog::parse_for(&text, db.as_deref());
            let n = arg_n(args, 2, 100);
            json!({ "queries": queries[queries.len().saturating_sub(n)..], "repeated": crate::sqllog::repeated_in(&queries) })
        }
        "mails" => {
            let n = arg_n(args, 1, 10);
            json!(crate::devmail::latest(&data_dir()?.join("devmail"), n))
        }
        _ => return Err(HELP.into()),
    })
}

// ---------- Serveur MCP (stdio) ----------

/// Outils MCP : (nom, commande `agent`, description, prend un projet, prend un nombre).
const TOOLS: [(&str, &str, &str, bool, bool); 7] = [
    ("ruche_projects", "projects", "Projets reliés à Ruche : id, nom, dossier, type, URL locale.", false, false),
    ("ruche_project", "project", "Fiche d'un projet : URL locale, PHP, Node, services requis et s'ils tournent, base liée, noms des variables .env (sans valeurs).", true, false),
    ("ruche_services", "services", "Services locaux configurés (Apache, PHP, MySQL…) : port, en marche ou non.", false, false),
    ("ruche_errors", "errors", "Dernières lignes des journaux d'erreurs du projet (projet, Apache, PHP).", true, true),
    ("ruche_dumps", "dumps", "Derniers dump() / dd() reçus du projet : fichier, ligne, texte (si l'écoute des dumps est active).", true, true),
    ("ruche_queries", "queries", "Dernières requêtes SQL du projet : durée en ms, lignes, connexion, requêtes répétées N+1 (si le suivi est actif).", true, true),
    ("ruche_mails", "mails", "Derniers mails reçus par la boîte mail de dev : objet, destinataires, texte.", false, true),
];

fn tool_list() -> Value {
    json!(TOOLS
        .iter()
        .map(|(name, _, description, project, n)| {
            let mut props = serde_json::Map::new();
            if *project {
                props.insert("project".into(), json!({ "type": "string", "description": "Id, nom ou dossier du projet ; vide : projet du dossier courant" }));
            }
            if *n {
                props.insert("n".into(), json!({ "type": "integer", "minimum": 1, "maximum": 500, "description": "Nombre d'éléments" }));
            }
            json!({ "name": name, "description": description, "inputSchema": { "type": "object", "properties": props }, "annotations": { "readOnlyHint": true } })
        })
        .collect::<Vec<_>>())
}

/// Appel d'outil MCP : mêmes réponses que `ruche agent`.
fn call_tool(name: &str, a: &Value) -> Result<Value, String> {
    let (_, cmd, _, project, n) = TOOLS.iter().find(|t| t.0 == name).ok_or("outil inconnu")?;
    let mut args = vec![cmd.to_string()];
    let p = a["project"].as_str().filter(|s| !s.is_empty()).map(String::from);
    match (project, p) {
        (true, Some(p)) => args.push(p),
        // Projet du dossier courant : `project` le cherche sans argument, mais pas devant un nombre
        (true, None) if a["n"].is_u64() => args.push(project_here()?),
        _ => {}
    }
    if let Some(v) = a["n"].as_u64().filter(|_| *n) {
        args.push(v.to_string());
    }
    run(&args)
}

fn project_here() -> Result<String, String> {
    project(None).map(|p| p.id)
}

/// Réponse JSON-RPC à un message ; None pour une notification.
fn mcp_reply(msg: &Value) -> Option<Value> {
    let id = msg.get("id")?.clone();
    let result = match msg["method"].as_str().unwrap_or_default() {
        "initialize" => Ok(json!({
            "protocolVersion": msg["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18"),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "ruche", "version": env!("CARGO_PKG_VERSION") },
            "instructions": "Contexte de dev local de Ruche, en lecture seule. Sans projet, celui du dossier courant.",
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tool_list() })),
        "tools/call" => {
            let r = call_tool(msg["params"]["name"].as_str().unwrap_or_default(), &msg["params"]["arguments"]);
            let (text, error) = match r {
                Ok(v) => (serde_json::to_string_pretty(&v).unwrap_or_default(), false),
                Err(e) => (e, true),
            };
            Ok(json!({ "content": [{ "type": "text", "text": text }], "isError": error }))
        }
        m => Err(json!({ "code": -32601, "message": format!("méthode inconnue : {m}") })),
    };
    Some(match result {
        Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
        Err(e) => json!({ "jsonrpc": "2.0", "id": id, "error": e }),
    })
}

/// Serveur MCP sur l'entrée / la sortie standard (un message JSON par ligne), jusqu'à la fin de l'entrée.
fn mcp() {
    use std::io::{BufRead, Write};
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    for line in stdin.lock().lines().map_while(Result::ok) {
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(msg) => mcp_reply(&msg),
            Err(_) if line.trim().is_empty() => None,
            Err(_) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "JSON invalide" } })),
        };
        if let Some(r) = reply {
            let _ = writeln!(out, "{r}");
            let _ = out.flush();
        }
    }
}

/// Chemin de ce ruche.exe (commande du serveur MCP à donner à l'assistant).
#[tauri::command]
pub fn agent_exe() -> Result<String, String> {
    std::env::current_exe().map(|p| p.display().to_string()).map_err(|e| e.to_string())
}

// ---------- Compétence (Agent Skill) ----------

/// Dossiers où les assistants cherchent les compétences de l'utilisateur.
fn skill_dirs() -> Vec<(&'static str, PathBuf)> {
    let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) else { return Vec::new() };
    vec![("Claude Code", home.join(r".claude\skills\ruche")), ("Codex et autres (.agents)", home.join(r".agents\skills\ruche")), ("Codex (ancien dossier)", home.join(r".codex\skills\ruche"))]
}

fn skill(exe: &Path) -> String {
    let exe = exe.display();
    format!(
        r#"---
name: ruche
description: Contexte de développement local fourni par Ruche sur ce PC Windows (projets, URL locale, services Apache/PHP/MySQL, erreurs PHP récentes, dump() reçus, requêtes SQL avec durées et N+1, mails de dev). À utiliser pour déboguer ou comprendre un projet web local (PHP, Symfony, Laravel, Node) avant de deviner.
---

# Ruche

Ruche gère l'environnement de dev local de l'utilisateur. Sa commande renvoie du JSON, en lecture seule
(rien n'est démarré ni modifié ; jamais de mots de passe ni de valeurs de `.env`).

Commande : `"{exe}" agent <commande>`

Sans nom de projet, le projet est celui qui contient le dossier courant.

| Commande | Résultat |
|---|---|
| `projects` | projets reliés à Ruche (id, nom, dossier, type, URL locale) |
| `project [projet]` | fiche du projet : URL locale, PHP, Node, services requis et s'ils tournent, base liée, noms des variables `.env` |
| `services` | services configurés (Apache, PHP, MySQL…), port, en marche ou non |
| `errors [projet] [n]` | dernières lignes des journaux d'erreurs (projet, Apache, PHP) |
| `dumps [projet] [n]` | derniers `dump()` / `dd()` reçus (fichier, ligne, texte), si l'écoute des dumps est active |
| `queries [projet] [n]` | dernières requêtes SQL (durée en ms, lignes, connexion) et requêtes répétées (N+1), si le suivi est actif |
| `mails [n]` | derniers mails reçus par la boîte mail de dev (objet, destinataires, texte) |

Conseils :
- Commence par `project` pour connaître l'URL locale et l'état des services.
- Une page en erreur : lis `errors`, puis le fichier et la ligne indiqués.
- Une page lente : `queries` montre les requêtes lentes et les boucles de requêtes.
- Si `dumps` ou `queries` répondent que l'écoute est arrêtée, demande à l'utilisateur de l'activer dans la fiche projet de Ruche.
"#
    )
}

#[derive(serde::Serialize)]
pub struct SkillTarget {
    name: &'static str,
    path: String,
    installed: bool,
}

#[tauri::command]
pub fn agent_skill_status() -> Vec<SkillTarget> {
    skill_dirs().into_iter().map(|(name, d)| SkillTarget { name, installed: d.join("SKILL.md").is_file(), path: d.display().to_string() }).collect()
}

/// Écrit la compétence dans les dossiers des assistants (chemin de ce ruche.exe inclus : à refaire si Ruche change de place).
#[tauri::command]
pub fn agent_skill_install() -> Result<Vec<SkillTarget>, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let text = skill(&exe);
    for (_, d) in skill_dirs() {
        fs::create_dir_all(&d).map_err(|e| format!("{} : {e}", d.display()))?;
        fs::write(d.join("SKILL.md"), &text).map_err(|e| e.to_string())?;
    }
    Ok(agent_skill_status())
}

#[tauri::command]
pub fn agent_skill_remove() -> Vec<SkillTarget> {
    for (_, d) in skill_dirs() {
        let _ = fs::remove_file(d.join("SKILL.md"));
        let _ = fs::remove_dir(&d);
    }
    agent_skill_status()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skill_file() {
        let s = skill(Path::new(r"C:\Users\a\AppData\Local\Ruche\ruche.exe"));
        assert!(s.starts_with("---\nname: ruche\ndescription: "));
        assert!(s.contains(r#"`"C:\Users\a\AppData\Local\Ruche\ruche.exe" agent <commande>`"#));
    }

    #[test]
    fn mcp_messages() {
        let init = mcp_reply(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18" } })).unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "ruche");
        assert!(mcp_reply(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
        let list = mcp_reply(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" })).unwrap();
        assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 7);
        let bad = mcp_reply(&json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "nope", "arguments": {} } })).unwrap();
        assert_eq!(bad["result"]["isError"], true);
    }

    #[test]
    fn help() {
        assert_eq!(run(&["nope".into()]).unwrap_err(), HELP);
    }
}
