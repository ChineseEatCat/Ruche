//! Supabase local d'un projet : CLI `supabase` lancé par `npx` (celui du projet s'il est en devDependency),
//! configuration dans le dossier `supabase/` du projet, services dans des conteneurs Docker.
//!
//! Commandes fixes (liste blanche d'actions, nom de migration vérifié) : rien de ce qui vient de l'interface
//! n'est interprété par cmd. Les clés de `supabase status` ne vont jamais dans les logs.

use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

use serde::Serialize;
use tauri::AppHandle;

use crate::projects::{self, Project};
use crate::services;

const DOCKER_PIPE: &str = r"\\.\pipe\docker_engine";

fn log_id(p: &Project) -> String {
    format!("supabase:{}", p.id)
}

fn initialized(p: &Project) -> bool {
    Path::new(&p.path).join(r"supabase\config.toml").is_file()
}

/// Docker Desktop lancé : son tube nommé existe.
fn docker_running() -> bool {
    Path::new(DOCKER_PIPE).exists()
}

/// `npx --yes supabase <args>` dans le dossier du projet, avec son Node.js en tête du PATH.
fn npx(p: &Project, args: &[&str]) -> Command {
    let mut cmd = Command::new("cmd.exe");
    cmd.args(["/D", "/C", "npx", "--yes", "supabase"]).args(args).current_dir(&p.path).env("NO_COLOR", "1").stdin(Stdio::null());
    if let Some(path) = projects::tools_path(p) {
        cmd.env("PATH", path);
    }
    services::win::no_window(&mut cmd);
    cmd
}

/// Exécute la commande, chaque ligne dans les logs `supabase:<projet>`. Erreur : dernières lignes.
fn run_logged(app: &AppHandle, p: &Project, args: &[&str]) -> Result<(), String> {
    let id = log_id(p);
    services::log(app, &id, format!("» supabase {}", args.join(" ")));
    let mut child = npx(p, args).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    let err = child.stderr.take().unwrap();
    let (app2, id2) = (app.clone(), id.clone());
    let stderr = std::thread::spawn(move || {
        BufReader::new(err).lines().map_while(Result::ok).map(|l| services::strip_ansi(&l)).filter(|l| !l.trim().is_empty()).inspect(|l| services::log(&app2, &id2, l.clone())).collect::<Vec<_>>()
    });
    for line in BufReader::new(child.stdout.take().unwrap()).lines().map_while(Result::ok) {
        let line = services::strip_ansi(&line);
        if !line.trim().is_empty() {
            services::log(app, &id, line);
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let errors = stderr.join().unwrap_or_default();
    if status.success() {
        services::log(app, &id, "» terminé".into());
        return Ok(());
    }
    let tail = errors[errors.len().saturating_sub(2)..].join(" ");
    Err(if tail.trim().is_empty() { format!("supabase {} a échoué", args[0]) } else { tail })
}

/// `supabase status -o json` : adresses et clés des services lancés (`None` : arrêtés).
fn status_json(p: &Project) -> Option<HashMap<String, String>> {
    let out = npx(p, &["status", "-o", "json"]).stdout(Stdio::piped()).stderr(Stdio::null()).output().ok()?;
    if !out.status.success() {
        return None;
    }
    // Des avertissements peuvent précéder le JSON
    let text = String::from_utf8_lossy(&out.stdout);
    let json = &text[text.find('{')?..=text.rfind('}')?];
    let map: HashMap<String, serde_json::Value> = serde_json::from_str(json).ok()?;
    Some(map.into_iter().filter_map(|(k, v)| v.as_str().map(|s| (k, s.to_string()))).collect())
}

/// Port d'une adresse `postgresql://…@127.0.0.1:54322/postgres`.
fn url_port(url: &str) -> Option<u16> {
    let host = url.rsplit('@').next()?.split('/').next()?;
    host.rsplit(':').next()?.parse().ok()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SupabaseState {
    initialized: bool,
    /// Projet Node.js (package.json) : la carte propose `supabase init`.
    node: bool,
    docker: bool,
    running: bool,
    api_url: Option<String>,
    studio_url: Option<String>,
    mail_url: Option<String>,
    db_port: Option<u16>,
    /// Connexion Databases déjà enregistrée vers la base locale.
    connection: Option<String>,
}

#[tauri::command(async)]
pub fn supabase_state(app: AppHandle, id: String) -> Result<SupabaseState, String> {
    let p = projects::find(&app, &id)?;
    let (init, docker) = (initialized(&p), docker_running());
    let status = if init && docker { status_json(&p) } else { None };
    let get = |k: &str| status.as_ref().and_then(|s| s.get(k).cloned()).filter(|v| !v.is_empty());
    let db_port = get("DB_URL").as_deref().and_then(url_port);
    Ok(SupabaseState {
        initialized: init,
        node: Path::new(&p.path).join("package.json").is_file(),
        docker,
        running: status.is_some(),
        api_url: get("API_URL"),
        studio_url: get("STUDIO_URL"),
        // Boîte mail des e-mails d'authentification (Mailpit, anciennement Inbucket)
        mail_url: get("MAILPIT_URL").or_else(|| get("INBUCKET_URL")),
        db_port,
        connection: db_port.and_then(|port| crate::databases::local_connection_on(&app, port)),
    })
}

/// « Lancer le projet » : démarre Supabase en arrière-plan si le projet en a un (premier lancement : plusieurs minutes).
pub(crate) fn launch(app: &AppHandle, p: &Project) -> Option<String> {
    if !initialized(p) {
        return None;
    }
    if !docker_running() {
        return Some("Supabase : Docker Desktop n'est pas lancé".into());
    }
    let (app, p) = (app.clone(), p.clone());
    std::thread::spawn(move || {
        if let Err(e) = run_logged(&app, &p, &["start"]) {
            services::log(&app, &log_id(&p), format!("Erreur : {e}"));
        }
    });
    None
}

/// Nom de migration : lettres, chiffres, `_` et `-` (rien que cmd puisse interpréter).
fn valid_migration(name: &str) -> bool {
    !name.is_empty() && name.len() <= 60 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// `init`, `start`, `stop`, `reset` (migrations et seed.sql réappliqués, instantané pris avant si possible)
/// ou `migration` (nouveau fichier de migration nommé `name`).
#[tauri::command]
pub async fn supabase_action(app: AppHandle, id: String, action: String, name: Option<String>) -> Result<(), String> {
    let p = projects::find(&app, &id)?;
    if action != "init" && !docker_running() {
        return Err("Docker Desktop n'est pas lancé".into());
    }
    if action == "reset" {
        let port = tauri::async_runtime::spawn_blocking({
            let p = p.clone();
            move || status_json(&p).and_then(|s| s.get("DB_URL").and_then(|u| url_port(u)))
        })
        .await
        .map_err(|e| e.to_string())?;
        match port.and_then(|port| crate::databases::local_connection_on(&app, port)) {
            Some(conn) => {
                if let Err(e) = crate::databases::snapshot(&app, &conn, None).await {
                    services::log(&app, &log_id(&p), format!("Instantané impossible : {e}"));
                }
            }
            None => services::log(&app, &log_id(&p), "Pas d'instantané : aucune connexion Databases vers cette base".into()),
        }
    }
    let args: Vec<String> = match (action.as_str(), name) {
        ("init", _) => vec!["init".into()],
        ("start", _) => vec!["start".into()],
        ("stop", _) => vec!["stop".into()],
        ("reset", _) => vec!["db".into(), "reset".into()],
        ("migration", Some(n)) if valid_migration(&n) => vec!["migration".into(), "new".into(), n],
        ("migration", _) => return Err("nom de migration : lettres, chiffres, _ et -".into()),
        _ => return Err("action inconnue".into()),
    };
    tauri::async_runtime::spawn_blocking(move || run_logged(&app, &p, &args.iter().map(String::as_str).collect::<Vec<_>>()))
        .await
        .map_err(|e| e.to_string())?
}

/// Variables à écrire selon le framework : (fichier, préfixe des noms).
fn env_target(dir: &Path) -> (&'static str, &'static str, &'static str) {
    let pkg = fs::read_to_string(dir.join("package.json")).unwrap_or_default();
    let has = |dep: &str| pkg.contains(&format!("\"{dep}\""));
    if has("next") {
        (".env.local", "NEXT_PUBLIC_SUPABASE_URL", "NEXT_PUBLIC_SUPABASE_ANON_KEY")
    } else if has("@nuxtjs/supabase") {
        (".env", "SUPABASE_URL", "SUPABASE_KEY")
    } else if has("vite") {
        (".env.local", "VITE_SUPABASE_URL", "VITE_SUPABASE_ANON_KEY")
    } else {
        (".env", "SUPABASE_URL", "SUPABASE_ANON_KEY")
    }
}

/// Écrit l'adresse de l'API et la clé publique (anon) dans le .env du projet. Renvoie le fichier.
/// La clé service_role n'est jamais écrite : elle contourne les règles d'accès (RLS).
#[tauri::command(async)]
pub fn supabase_env(app: AppHandle, id: String) -> Result<String, String> {
    let p = projects::find(&app, &id)?;
    let s = status_json(&p).ok_or("Supabase n'est pas lancé pour ce projet")?;
    let url = s.get("API_URL").ok_or("adresse de l'API inconnue")?;
    let key = s.get("ANON_KEY").or_else(|| s.get("PUBLISHABLE_KEY")).ok_or("clé publique inconnue")?;
    let dir = Path::new(&p.path);
    let (file, url_var, key_var) = env_target(dir);
    let text = fs::read_to_string(dir.join(file)).unwrap_or_default();
    let sets = [(url_var.to_string(), url.clone()), (key_var.to_string(), key.clone())];
    fs::write(dir.join(file), crate::setup::set_vars(&text, &sets)).map_err(|e| e.to_string())?;
    Ok(file.into())
}

/// Connexion Databases vers le Postgres local de Supabase, liée au projet (celle qui existe déjà si besoin).
#[tauri::command(async)]
pub fn supabase_connect(app: AppHandle, id: String) -> Result<String, String> {
    let p = projects::find(&app, &id)?;
    let s = status_json(&p).ok_or("Supabase n'est pas lancé pour ce projet")?;
    let url = s.get("DB_URL").ok_or("adresse de la base inconnue")?;
    if let Some(existing) = url_port(url).and_then(|port| crate::databases::local_connection_on(&app, port)) {
        projects::set_database(&app, &p.id, &existing)?;
        return Ok(existing);
    }
    crate::databases::project_url_connection(&app, &p, url, format!("{} · Supabase", p.name)).map(|c| c.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_ports() {
        assert_eq!(url_port("postgresql://postgres:postgres@127.0.0.1:54322/postgres"), Some(54322));
        assert!(valid_migration("create_users") && valid_migration("add-posts2") && !valid_migration("a b") && !valid_migration("x&y") && !valid_migration(""));
        let dir = std::env::temp_dir().join(format!("ruche-supa-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("package.json"), r#"{"dependencies":{"next":"15"}}"#).unwrap();
        assert_eq!(env_target(&dir).1, "NEXT_PUBLIC_SUPABASE_URL");
        fs::write(dir.join("package.json"), r#"{"devDependencies":{"vite":"6"}}"#).unwrap();
        assert_eq!(env_target(&dir).0, ".env.local");
        let _ = fs::remove_dir_all(&dir);
    }
}
