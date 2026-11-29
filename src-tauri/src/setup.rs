//! Installer un projet (dépôt Git, archive ZIP ou dossier) : `.env` depuis son modèle, base, migrations.
//! Diagnostic de l'environnement de dev : PHP et ses extensions, Composer, Node, Git, services et ports.
//!
//! Sécurité (§9) : commandes fixes (git, php, composer), arguments passés un par un, jamais par un shell
//! sauf `cmd /D /C composer --version` (arguments constants) ; php.ini sauvegardé avant toute modification.

use std::collections::BTreeMap;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io::{self, Read};
use std::os::windows::process::CommandExt;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

use base64::Engine;
use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

use crate::projects::{self, Project};
use crate::{databases, node, services};

use crate::services::win::CREATE_NO_WINDOW;
/// Modèles de `.env` livrés avec les projets.
const TEMPLATES: [&str; 4] = [".env.example", ".env.dist", ".env.sample", ".env.template"];
/// Archive extraite : au plus 2 Go (archive piégée qui se décompresse à l'infini).
const MAX_EXTRACT: u64 = 2 << 30;

// ---------- Import ----------

/// Adresse de dépôt passée à git : https, ssh ou `git@hôte:chemin`, sans espace ni option déguisée.
fn valid_git_url(u: &str) -> bool {
    u.len() <= 500
        && !u.chars().any(|c| c.is_whitespace() || c.is_control())
        && (u.starts_with("https://") || u.starts_with("ssh://") || u.starts_with("git@"))
}

/// Nom du dossier : dernier segment de l'adresse ou du fichier, réduit à `A-Z a-z 0-9 . _ -`.
fn folder_name(s: &str) -> Option<String> {
    let last = s.trim_end_matches(['/', '\\']).rsplit(['/', ':', '\\']).next()?;
    let name: String = last.trim_end_matches(".git").chars().filter(|c| c.is_ascii_alphanumeric() || "._-".contains(*c)).collect();
    (!name.is_empty() && !name.starts_with(['.', '-'])).then_some(name)
}

fn pick_parent(app: &AppHandle) -> Result<Option<PathBuf>, String> {
    match app.dialog().file().set_title("Dossier où installer le projet").blocking_pick_folder() {
        Some(p) => p.into_path().map(Some).map_err(|e| e.to_string()),
        None => Ok(None),
    }
}

/// Clone un dépôt (GitHub, GitLab, école…) dans un dossier choisi, puis le relie comme projet.
#[tauri::command(async)]
pub fn project_import_git(app: AppHandle, profile_id: String, url: String) -> Result<Option<Project>, String> {
    let url = url.trim().to_string();
    if !valid_git_url(&url) {
        return Err("adresse de dépôt invalide (https://…, ssh://… ou git@…)".into());
    }
    let name = folder_name(&url).ok_or("nom de dépôt introuvable dans l'adresse")?;
    let Some(parent) = pick_parent(&app)? else { return Ok(None) };
    let dir = parent.join(name);
    if dir.exists() {
        return Err(format!("{} existe déjà", dir.display()));
    }
    // `--` : l'adresse ne peut pas être lue comme une option
    let out = Command::new("git")
        .args(["clone", "--"])
        .arg(&url)
        .arg(&dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("git introuvable : {e}"))?;
    if !out.status.success() {
        return Err(format!("git clone : {}", last_lines(&out.stderr, 1)));
    }
    projects::add_dir(&app, profile_id, &dir).map(Some)
}

/// Extrait une archive ZIP (rendu, projet d'un camarade) dans un dossier choisi, puis la relie comme projet.
#[tauri::command(async)]
pub fn project_import_zip(app: AppHandle, profile_id: String) -> Result<Option<Project>, String> {
    let Some(zip) = app.dialog().file().set_title("Archive du projet").add_filter("Archive ZIP", &["zip"]).blocking_pick_file() else {
        return Ok(None);
    };
    let zip = zip.into_path().map_err(|e| e.to_string())?;
    let name = zip.file_stem().and_then(|s| folder_name(&s.to_string_lossy())).unwrap_or_else(|| "projet".into());
    let Some(parent) = pick_parent(&app)? else { return Ok(None) };
    let dir = parent.join(name);
    if dir.exists() {
        return Err(format!("{} existe déjà", dir.display()));
    }
    if let Err(e) = extract(&zip, &dir) {
        let _ = fs::remove_dir_all(&dir);
        return Err(e);
    }
    projects::add_dir(&app, profile_id, &dir).map(Some)
}

/// « Fichier introuvable » en créant un dossier qui existe : Windows Defender bloque l'écriture (Documents, Bureau…).
const BLOCKED: &str = " (dossier protégé par l'Accès contrôlé aux dossiers de Windows ? Choisis un autre dossier ou autorise Ruche dans Sécurité Windows)";

/// Nouveau projet depuis un modèle : Symfony (webapp), Laravel, Vite (React / Vue en TypeScript) ou PHP simple,
/// créé dans un dossier choisi puis relié. Le reste (.env, base, adresse, Git) suit dans la fenêtre d'installation.
#[tauri::command(async)]
pub fn project_create(app: AppHandle, profile_id: String, template: String, name: String) -> Result<Option<Project>, String> {
    if folder_name(&name).as_deref() != Some(name.as_str()) {
        return Err("nom invalide : lettres, chiffres, . _ - seulement".into());
    }
    let steps: Vec<Vec<&str>> = match template.as_str() {
        "symfony" => vec![vec!["composer", "create-project", "symfony/skeleton", &name, "--no-interaction"], vec!["composer", "require", "webapp", "--no-interaction"]],
        "laravel" => vec![vec!["composer", "create-project", "laravel/laravel", &name, "--no-interaction"]],
        "react" | "vue" => {
            let t = if template == "react" { "react-ts" } else { "vue-ts" };
            vec![vec!["npm", "create", "vite@latest", &name, "--", "--template", t, "--no-interactive"]]
        }
        "php" => Vec::new(),
        _ => return Err("modèle inconnu".into()),
    };
    let Some(parent) = pick_parent(&app)? else { return Ok(None) };
    let dir = parent.join(&name);
    if dir.exists() {
        return Err(format!("{} existe déjà", dir.display()));
    }
    // PHP de Ruche devant le PATH : celui que composer utilisera
    let path = php_exe(&app, None).and_then(|php| {
        let rest = std::env::var_os("PATH").unwrap_or_default();
        std::env::join_paths(php.parent().map(Path::to_path_buf).into_iter().chain(std::env::split_paths(&rest))).ok()
    });
    let made = (|| {
        if template == "php" {
            let err = |e: io::Error| format!("{} : {e}{}", dir.display(), if e.raw_os_error() == Some(2) { BLOCKED } else { "" });
            fs::create_dir_all(dir.join("public")).map_err(err)?;
            fs::write(dir.join(r"public\index.php"), "<?php\n\necho 'Bonjour !';\n").map_err(err)?;
            return fs::write(dir.join(".gitignore"), "/vendor/\n.env\n").map_err(err);
        }
        for (i, args) in steps.iter().enumerate() {
            let mut cmd = Command::new("cmd.exe");
            // Arguments fixes et nom validé (aucun caractère interprété par cmd)
            cmd.args(["/D", "/C"]).args(args).current_dir(if i == 0 { &parent } else { &dir }).creation_flags(CREATE_NO_WINDOW).stdin(Stdio::null()).env("NO_COLOR", "1");
            if let Some(p) = &path {
                cmd.env("PATH", p);
            }
            let out = cmd.output().map_err(|e| format!("{} : {e}", args[0]))?;
            if !out.status.success() {
                return Err(format!("{} {} : {}", args[0], args[1], last_lines(&[out.stderr, out.stdout].concat(), 3)));
            }
        }
        Ok(())
    })();
    if let Err(e) = made {
        // Dossier créé par cette commande seulement (il n'existait pas)
        let _ = fs::remove_dir_all(&dir);
        return Err(e);
    }
    projects::add_dir(&app, profile_id, &dir).map(Some)
}

/// Extrait `zip` dans `dest`. Un dossier racine unique (`projet/…`) est retiré.
/// Chemins hors de `dest` (`../`, absolus) ignorés ; dossiers `__MACOSX` ignorés.
fn extract(zip: &Path, dest: &Path) -> Result<(), String> {
    let mut archive = zip::ZipArchive::new(fs::File::open(zip).map_err(|e| e.to_string())?).map_err(|e| format!("archive illisible : {e}"))?;
    let names: Vec<PathBuf> = (0..archive.len()).filter_map(|i| archive.by_index(i).ok()?.enclosed_name()).filter(|n| !n.starts_with("__MACOSX")).collect();
    let first = |p: &Path| p.components().next().map(|c| c.as_os_str().to_owned());
    let root = names.first().and_then(|n| first(n)).filter(|r| names.iter().all(|n| first(n).as_ref() == Some(r) && (n.components().count() > 1 || n.as_os_str() == r.as_os_str())));
    // Racine commune seulement si c'est un dossier (au moins un fichier dessous)
    let root = root.filter(|_| names.iter().any(|n| n.components().count() > 1));
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let mut total = 0u64;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(name) = entry.enclosed_name() else { continue };
        if name.starts_with("__MACOSX") {
            continue;
        }
        let rel: PathBuf = if root.is_some() { name.components().skip(1).filter(|c| matches!(c, Component::Normal(_))).collect() } else { name.clone() };
        if rel.as_os_str().is_empty() {
            continue;
        }
        let out = dest.join(&rel);
        if entry.is_dir() {
            fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut file = fs::File::create(&out).map_err(|e| e.to_string())?;
        total += io::copy(&mut (&mut entry).take(MAX_EXTRACT - total + 1), &mut file).map_err(|e| e.to_string())?;
        if total > MAX_EXTRACT {
            return Err("archive trop grosse (plus de 2 Go une fois extraite)".into());
        }
    }
    Ok(())
}

/// Dernières lignes non vides d'une sortie de commande, sur une ligne (messages d'erreur).
pub(crate) fn last_lines(bytes: &[u8], n: usize) -> String {
    let text = String::from_utf8_lossy(bytes);
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    lines[lines.len().saturating_sub(n)..].join(" ")
}

// ---------- .env ----------

/// Octets aléatoires pour APP_KEY / APP_SECRET.
// ponytail: SipHash à clés tirées par le système (RandomState), suffisant pour un secret de dev local ; BCryptGenRandom s'il sert un jour en production
fn random_bytes(n: usize) -> Vec<u8> {
    (0..n.div_ceil(8))
        .flat_map(|i| {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_usize(i);
            h.finish().to_le_bytes()
        })
        .take(n)
        .collect()
}

/// Clé de la ligne (`export KEY=…`, `KEY=…`), et si elle est commentée (`# KEY=…`).
fn line_key(line: &str) -> Option<(&str, bool)> {
    let t = line.trim_start();
    let (t, commented) = match t.strip_prefix('#') {
        Some(rest) => (rest.trim_start(), true),
        None => (t, false),
    };
    let t = t.strip_prefix("export ").unwrap_or(t);
    let (k, _) = t.split_once('=')?;
    let k = k.trim_end();
    (!k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).then_some((k, commented))
}

/// Commentaire en fin de ligne (` # …`) à garder quand la valeur change.
fn trailing_comment(line: &str) -> &str {
    let Some((_, v)) = line.split_once('=') else { return "" };
    let v_start = line.len() - v.len();
    let trimmed = v.trim_start();
    let offset = v_start + (v.len() - trimmed.len());
    let after = match trimmed.chars().next() {
        Some(q @ ('"' | '\'')) => match trimmed[1..].find(q) {
            Some(end) => offset + end + 2,
            None => return "",
        },
        Some('#') => return &line[v_start..],
        _ => offset,
    };
    let rest = &line[after..];
    rest.find(" #").or_else(|| rest.find("\t#")).map_or("", |i| &rest[i..])
}

/// Écrit `KEY=valeur` : ligne active remplacée (commentaire de fin gardé), sinon ligne commentée réactivée,
/// sinon ajoutée à la fin. Le reste du fichier (commentaires, ordre, fins de ligne) ne bouge pas.
pub(crate) fn set_vars(text: &str, sets: &[(String, String)]) -> String {
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    for (k, v) in sets {
        let active = lines.iter().position(|l| line_key(l) == Some((k.as_str(), false)));
        let commented = lines.iter().position(|l| line_key(l) == Some((k.as_str(), true)));
        match active.or(commented) {
            Some(i) => {
                let mut comment = if active.is_some() { trailing_comment(&lines[i]).to_string() } else { String::new() };
                // `KEY=# x` : sans espace, le commentaire ferait partie de la nouvelle valeur
                if comment.starts_with('#') {
                    comment.insert(0, ' ');
                }
                let indent: String = lines[i].chars().take_while(|c| c.is_whitespace()).collect();
                let export = if lines[i].trim_start().starts_with("export ") { "export " } else { "" };
                lines[i] = format!("{indent}{export}{k}={v}{comment}");
            }
            None => lines.push(format!("{k}={v}")),
        }
    }
    let mut out = lines.join(nl);
    if text.is_empty() || text.ends_with('\n') {
        out.push_str(nl);
    }
    out
}

/// Variables du modèle (`.env.example`…) absentes de `env` : (nom, valeur brute du modèle), dans l'ordre du modèle.
fn missing_vars(template: &str, env: &str) -> Vec<(String, String)> {
    let have = databases::env_vars(env);
    let mut out: Vec<(String, String)> = Vec::new();
    for l in template.lines() {
        let Some((k, false)) = line_key(l) else { continue };
        if have.contains_key(k) || out.iter().any(|(o, _)| o == k) {
            continue;
        }
        let v = l.split_once('=').map_or("", |(_, v)| v);
        let v = v.strip_suffix(trailing_comment(l)).unwrap_or(v).trim();
        out.push((k.to_string(), v.to_string()));
    }
    out
}

/// Modèle du projet et variables qui manquent dans `.env` + `.env.local`. Sans modèle ou sans `.env` : rien
/// (le `.env` absent se crée avec `project_env_init`).
fn env_missing(dir: &Path) -> Vec<(String, String)> {
    let Some(template) = TEMPLATES.iter().find_map(|t| fs::read_to_string(dir.join(t)).ok()) else { return Vec::new() };
    let Ok(env) = fs::read_to_string(dir.join(".env")) else { return Vec::new() };
    let local = fs::read_to_string(dir.join(".env.local")).unwrap_or_default();
    missing_vars(&template, &format!("{env}
{local}"))
}

/// Noms des variables du modèle qui manquent dans le `.env` (jamais leurs valeurs).
#[tauri::command]
pub fn project_env_missing(app: AppHandle, id: String) -> Result<Vec<String>, String> {
    let p = projects::find(&app, &id)?;
    Ok(env_missing(Path::new(&p.path)).into_iter().map(|(k, _)| k).collect())
}

/// Ajoute les variables manquantes avec la valeur du modèle, dans `.env` (`.env.local` pour Symfony, dont le `.env` est versionné).
#[tauri::command]
pub fn project_env_complete(app: AppHandle, id: String) -> Result<Vec<String>, String> {
    let p = projects::find(&app, &id)?;
    let dir = Path::new(&p.path);
    let sets = env_missing(dir);
    if sets.is_empty() {
        return Ok(Vec::new());
    }
    let target = dir.join(if p.kind == "symfony" { ".env.local" } else { ".env" });
    let text = fs::read_to_string(&target).unwrap_or_default();
    fs::write(&target, set_vars(&text, &sets)).map_err(|e| e.to_string())?;
    Ok(sets.into_iter().map(|(k, _)| k).collect())
}

/// Nom de base tiré du nom du projet : minuscules, chiffres, `_`.
fn db_name(project: &str) -> String {
    let s: String = project.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let s = s.trim_matches('_').chars().take(60).collect::<String>();
    if s.is_empty() { "app".into() } else { s }
}

/// Tout sauf `A-Z a-z 0-9 - . _ ~` encodé en `%XX` : sûr dans une URL et entre guillemets dans un .env.
fn pct(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Valeur .env : telle quelle si simple, sinon entre guillemets doubles échappés.
fn env_value(s: &str) -> String {
    if s.chars().all(|c| c.is_ascii_alphanumeric() || "._-/:@".contains(c)) {
        s.to_string()
    } else {
        format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
    }
}

/// `serverVersion` de Doctrine d'après `SELECT VERSION()` : `10.4.32-MariaDB`, `8.0.36`, `16`.
fn server_version(driver: &str, raw: &str) -> String {
    if driver == "postgres" {
        return raw.split_whitespace().nth(1).and_then(|v| v.split('.').next()).unwrap_or("16").to_string();
    }
    match raw.find("-MariaDB") {
        Some(i) => raw[..i + "-MariaDB".len()].to_string(),
        None => raw.split('-').next().unwrap_or(raw).to_string(),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvInit {
    /// Modèle copié en `.env` (`.env.example`…), si le `.env` n'existait pas.
    created: Option<String>,
    /// Fichier modifié (`.env`, ou `.env.local` pour Symfony dont le `.env` est versionné).
    file: Option<String>,
    /// Variables écrites (jamais leurs valeurs).
    changed: Vec<String>,
}

/// `.env` depuis le modèle du projet (copié tel quel, commentaires compris), secrets vides générés
/// (APP_KEY Laravel, APP_SECRET Symfony) et, si `server` est donné, base pointée sur ce serveur local.
#[tauri::command]
pub async fn project_env_init(app: AppHandle, id: String, server: Option<String>) -> Result<EnvInit, String> {
    let p = projects::find(&app, &id)?;
    let dir = Path::new(&p.path);
    let mut created = None;
    if !dir.join(".env").exists()
        && let Some(t) = TEMPLATES.iter().find(|t| dir.join(t).is_file())
    {
            fs::copy(dir.join(t), dir.join(".env")).map_err(|e| e.to_string())?;
            created = Some(t.to_string());
    }
    let env = fs::read_to_string(dir.join(".env")).ok();
    let Some(env) = env else { return Ok(EnvInit { created, file: None, changed: Vec::new() }) };
    let target = if created.is_none() && p.kind == "symfony" { ".env.local" } else { ".env" };
    let local = if target == ".env" { String::new() } else { fs::read_to_string(dir.join(target)).unwrap_or_default() };
    let vars = databases::env_vars(&format!("{env}\n{local}"));
    let empty = |k: &str| vars.get(k).is_some_and(|v| v.is_empty());

    let mut sets: Vec<(String, String)> = Vec::new();
    if empty("APP_KEY") {
        sets.push(("APP_KEY".into(), format!("base64:{}", base64::engine::general_purpose::STANDARD.encode(random_bytes(32)))));
    }
    if empty("APP_SECRET") {
        sets.push(("APP_SECRET".into(), random_bytes(16).iter().map(|b| format!("{b:02x}")).collect()));
    }
    if let Some(server) = server {
        let (c, password, version) = databases::local_server(&app, &server).await?;
        let name = ruche_file(dir).and_then(|r| r.database).filter(|d| db_name(d) == *d).unwrap_or_else(|| db_name(&p.name));
        let password = password.unwrap_or_default();
        let laravel = p.kind == "laravel" || vars.contains_key("DB_CONNECTION") || env.contains("DB_CONNECTION");
        if vars.contains_key("DATABASE_URL") || !laravel {
            let (scheme, charset) = if c.driver == "postgres" { ("postgresql", "utf8") } else { ("mysql", "utf8mb4") };
            let auth = if password.is_empty() { pct(&c.user) } else { format!("{}:{}", pct(&c.user), pct(&password)) };
            let url = format!("{scheme}://{auth}@127.0.0.1:{}/{name}?serverVersion={}&charset={charset}", c.port, server_version(&c.driver, &version));
            sets.push(("DATABASE_URL".into(), format!("\"{url}\"")));
        } else {
            let driver = if c.driver == "postgres" { "pgsql" } else { "mysql" };
            for (k, v) in [("DB_CONNECTION", driver), ("DB_HOST", "127.0.0.1"), ("DB_PORT", &c.port.to_string()), ("DB_DATABASE", &name), ("DB_USERNAME", &c.user), ("DB_PASSWORD", &password)] {
                sets.push((k.into(), env_value(v)));
            }
        }
    }
    if sets.is_empty() {
        return Ok(EnvInit { created, file: None, changed: Vec::new() });
    }
    let text = if target == ".env" { env } else { local };
    fs::write(dir.join(target), set_vars(&text, &sets)).map_err(|e| e.to_string())?;
    Ok(EnvInit { created, file: Some(target.into()), changed: sets.into_iter().map(|(k, _)| k).collect() })
}

// ---------- ruche.json ----------

/// `ruche.json` à la racine du dépôt : ce qu'il faut au projet, partagé avec le groupe.
/// Jamais de chemin ni de mot de passe : des types de services et des numéros de version.
#[derive(Serialize, Deserialize, Default, PartialEq, Debug)]
#[serde(default)]
pub struct RucheFile {
    /// Types de services : `apache`, `mysql`, `mariadb`, `postgres`, `redis`, `php`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    services: Vec<String>,
    /// `8.3` : version de PHP.
    #[serde(skip_serializing_if = "Option::is_none")]
    php: Option<String>,
    /// `20` : version de Node.js.
    #[serde(skip_serializing_if = "Option::is_none")]
    node: Option<String>,
    /// `mon-projet.test`
    #[serde(skip_serializing_if = "Option::is_none")]
    host: Option<String>,
    /// Nom de la base créée à l'installation.
    #[serde(skip_serializing_if = "Option::is_none")]
    database: Option<String>,
}

fn ruche_file(dir: &Path) -> Option<RucheFile> {
    serde_json::from_str(&fs::read_to_string(dir.join("ruche.json")).ok()?).ok()
}

/// `8.3.14` répond à `8.3` (et à `8`, et à `8.3.14`), pas `8.30.1`.
fn version_matches(version: &str, wanted: &str) -> bool {
    version == wanted || version.strip_prefix(wanted).is_some_and(|r| r.starts_with('.'))
}

/// Les `n` premiers numéros d'une version : `8.3.14` → `8.3`.
fn short_version(v: &str, n: usize) -> String {
    v.trim_start_matches('v').split('.').take(n).collect::<Vec<_>>().join(".")
}

#[derive(Serialize)]
pub struct RucheApply {
    /// Ce qui a été réglé ou manque, une ligne par point.
    messages: Vec<String>,
    /// Adresse locale changée : à appliquer (Apache, fichier hosts).
    host: bool,
}

/// Règle le projet d'après son `ruche.json` : services, PHP, Node, adresse. None : pas de fichier.
#[tauri::command(async)]
pub fn project_ruche_apply(app: AppHandle, id: String) -> Result<Option<RucheApply>, String> {
    let mut all = projects::load(&app)?;
    let p = all.iter_mut().find(|p| p.id == id).ok_or("projet inconnu")?;
    let Some(rf) = ruche_file(Path::new(&p.path)) else { return Ok(None) };
    let config = services::load_config(&app)?;
    let mut messages = Vec::new();
    let mut ids = Vec::new();
    for kind in &rf.services {
        match config.services.iter().find(|s| &s.kind == kind) {
            Some(s) => ids.push(s.id.clone()),
            None => messages.push(format!("Service {kind} absent de Ruche")),
        }
    }
    if !rf.services.is_empty() {
        p.services = ids;
        messages.push(format!("Services : {}", rf.services.join(", ")));
    }
    if let Some(want) = &rf.php {
        let found = services::installs("php").into_iter().find(|i| php_info(Path::new(&i.binary)).is_some_and(|info| version_matches(&info.version, want)));
        match found {
            Some(i) => {
                p.php = Some(i.binary);
                messages.push(format!("PHP {want}"));
            }
            None => messages.push(format!("PHP {want} introuvable : installe-le dans Services")),
        }
    }
    if let Some(want) = &rf.node {
        match node::installs().into_iter().find(|i| version_matches(i.version.trim_start_matches('v'), want)) {
            Some(i) => {
                p.node_version = Some(i.version);
                messages.push(format!("Node.js {want}"));
            }
            None => messages.push(format!("Node.js {want} non installé : à installer dans la fiche du projet")),
        }
    }
    let mut host = false;
    if let Some(h) = rf.host.as_deref().filter(|h| crate::vhosts::valid_host(h))
        && p.host.as_deref() != Some(h)
    {
        let port = config.services.iter().find(|s| s.kind == "apache").map_or(80, |s| s.port);
        p.host = Some(h.to_string());
        p.local_url = Some(format!("http://{h}{}", if port == 80 { String::new() } else { format!(":{port}") }));
        host = true;
        messages.push(format!("Adresse {h}"));
    }
    projects::save(&app, &all)?;
    Ok(Some(RucheApply { messages, host }))
}

/// Écrit `ruche.json` d'après la configuration du projet dans Ruche (à commiter pour le groupe).
#[tauri::command(async)]
pub fn project_ruche_write(app: AppHandle, id: String) -> Result<String, String> {
    let p = projects::find(&app, &id)?;
    let config = services::load_config(&app)?;
    let mut kinds: Vec<String> = p.services.iter().filter_map(|id| config.services.iter().find(|s| &s.id == id)).map(|s| s.kind.clone()).collect();
    kinds.dedup();
    let php = p.php.as_deref().and_then(|b| php_info(Path::new(b))).map(|i| short_version(&i.version, 2));
    let rf = RucheFile {
        services: kinds,
        php,
        node: p.node_version.as_deref().map(|v| short_version(v, 1)),
        host: p.host.clone(),
        database: p.database.as_deref().and_then(|c| databases::find(&app, c).ok()).and_then(|c| c.database),
    };
    let file = Path::new(&p.path).join("ruche.json");
    fs::write(&file, serde_json::to_string_pretty(&rf).map_err(|e| e.to_string())? + "\n").map_err(|e| e.to_string())?;
    Ok(file.display().to_string())
}

/// Dépendances jamais installées : `composer.json` sans `vendor/`, `package.json` sans `node_modules/`.
#[tauri::command(async)]
pub fn project_missing_deps(app: AppHandle, id: String) -> Result<Vec<String>, String> {
    let p = projects::find(&app, &id)?;
    let dir = Path::new(&p.path);
    Ok([("composer", "composer.json", "vendor"), ("npm", "package.json", "node_modules")]
        .into_iter()
        .filter(|(_, manifest, folder)| dir.join(manifest).is_file() && !dir.join(folder).is_dir())
        .map(|(tool, ..)| tool.to_string())
        .collect())
}

// ---------- Migrations ----------

/// php.exe : celui du projet, sinon celui du service PHP, sinon celui d'XAMPP à côté d'Apache, sinon le PATH.
pub(crate) fn php_exe(app: &AppHandle, p: Option<&Project>) -> Option<PathBuf> {
    if let Some(php) = p.and_then(|p| p.php.as_deref()).map(PathBuf::from).filter(|b| b.is_file()) {
        return Some(php);
    }
    for s in services::load_config(app).map(|c| c.services).unwrap_or_default() {
        let Some(bin) = s.binary.as_deref().map(Path::new) else { continue };
        let php = match s.kind.as_str() {
            "php" => bin.parent().map(|d| d.join("php.exe")),
            "apache" => bin.parent().and_then(Path::parent).and_then(Path::parent).map(|d| d.join(r"php\php.exe")),
            _ => None,
        };
        if let Some(php) = php.filter(|f| f.is_file()) {
            return Some(php);
        }
    }
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).map(|d| d.join("php.exe")).find(|f| f.is_file())
}

/// Migrations du projet : `php artisan migrate --force` (Laravel) ou `doctrine:migrations:migrate` (Symfony).
#[tauri::command(async)]
pub fn project_migrate(app: AppHandle, id: String) -> Result<String, String> {
    let p = projects::find(&app, &id)?;
    let dir = Path::new(&p.path);
    let args: &[&str] = if dir.join("artisan").is_file() {
        &["artisan", "migrate", "--force", "--no-interaction"]
    } else if dir.join("bin/console").is_file() {
        if !dir.join("migrations").is_dir() {
            return Ok("aucune migration".into());
        }
        &["bin/console", "doctrine:migrations:migrate", "--no-interaction", "--allow-no-migration"]
    } else {
        return Ok("ni artisan ni bin/console".into());
    };
    let php = php_exe(&app, Some(&p)).ok_or("PHP introuvable : ajoute-le dans Services")?;
    let mut cmd = Command::new(php);
    cmd.args(args).current_dir(dir).creation_flags(CREATE_NO_WINDOW).stdin(Stdio::null()).env("NO_COLOR", "1");
    if let Some(path) = projects::tools_path(&p) {
        cmd.env("PATH", path);
    }
    let out = cmd.output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(last_lines(&out.stdout, 1))
    } else {
        Err(format!("migrations : {}", last_lines(&[out.stderr, out.stdout].concat(), 3)))
    }
}

// ---------- Boîte mail de dev ----------

/// Règle l'envoi de mails du projet sur la boîte mail de dev (localhost:1025) : `MAILER_DSN` (Symfony,
/// dans `.env.local` car le `.env` est versionné) ou `MAIL_*` (Laravel, dans `.env`). Renvoie le fichier modifié.
#[tauri::command(async)]
pub fn project_use_devmail(app: AppHandle, id: String) -> Result<String, String> {
    let p = projects::find(&app, &id)?;
    let dir = Path::new(&p.path);
    let env = fs::read_to_string(dir.join(".env")).map_err(|_| "pas de .env dans le projet")?;
    let (file, sets) = devmail_vars(&p.kind, &env)?;
    let text = if file == ".env" { env } else { fs::read_to_string(dir.join(file)).unwrap_or_default() };
    fs::write(dir.join(file), set_vars(&text, &sets)).map_err(|e| e.to_string())?;
    Ok(file.into())
}

/// Variables .env à écrire : (clé, valeur déjà formatée).
type EnvSets = Vec<(String, String)>;

/// Fichier et variables à écrire pour la boîte mail de dev, d'après le type de projet et son `.env`.
fn devmail_vars(kind: &str, env: &str) -> Result<(&'static str, EnvSets), String> {
    let vars = databases::env_vars(env);
    let (file, sets): (&str, Vec<(&str, &str)>) = if vars.contains_key("MAILER_DSN") || kind == "symfony" {
        (".env.local", vec![("MAILER_DSN", "smtp://localhost:1025")])
    } else if vars.keys().any(|k| k.starts_with("MAIL_")) || kind == "laravel" {
        (".env", vec![("MAIL_MAILER", "smtp"), ("MAIL_SCHEME", "null"), ("MAIL_HOST", "127.0.0.1"), ("MAIL_PORT", "1025"), ("MAIL_USERNAME", "null"), ("MAIL_PASSWORD", "null"), ("MAIL_ENCRYPTION", "null")])
    } else {
        return Err("aucun réglage mail dans le .env (MAILER_DSN ou MAIL_*)".into());
    };
    // Laravel : MAIL_SCHEME (11+) et MAIL_ENCRYPTION (avant) seulement s'ils existent déjà
    Ok((file, sets.into_iter().filter(|(k, _)| !matches!(*k, "MAIL_SCHEME" | "MAIL_ENCRYPTION") || vars.contains_key(*k)).map(|(k, v)| (k.to_string(), v.to_string())).collect()))
}

// ---------- Ménage du disque ----------

/// Dossiers que le projet recrée seul (`composer install`, `npm install`, build, cache) : (dossier, fichier témoin).
const REGENERABLE: [(&str, &str); 7] = [
    ("node_modules", "package.json"),
    ("vendor", "composer.json"),
    ("var/cache", "composer.json"),
    ("target", "Cargo.toml"),
    (".next", "package.json"),
    (".nuxt", "package.json"),
    (".angular/cache", "package.json"),
];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Heavy {
    project_id: String,
    project: String,
    /// Dossier relatif au projet (`node_modules`, `var/cache`…).
    folder: String,
    size: u64,
    /// Dernier lancement depuis Ruche (secondes), sinon dernière modification du dossier du projet.
    last_used: Option<u64>,
}

/// Taille d'un dossier, sans suivre les liens (jonctions de node_modules).
fn dir_size(dir: &Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() && !m.file_type().is_symlink() {
                stack.push(e.path());
            } else {
                total += m.len();
            }
        }
    }
    total
}

/// Dossiers recréables des projets reliés (tous profils), les plus gros d'abord.
#[tauri::command(async)]
pub fn cleanup_scan(app: AppHandle) -> Result<Vec<Heavy>, String> {
    let mut out = Vec::new();
    for p in projects::load(&app)? {
        let dir = Path::new(&p.path);
        let modified = fs::metadata(dir).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs());
        for (folder, witness) in REGENERABLE {
            let path = dir.join(folder);
            if dir.join(witness).is_file() && fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir()) {
                out.push(Heavy { project_id: p.id.clone(), project: p.name.clone(), folder: folder.into(), size: dir_size(&path), last_used: p.last_opened.or(modified) });
            }
        }
    }
    out.sort_by_key(|h| std::cmp::Reverse(h.size));
    Ok(out)
}

/// Supprime un dossier recréable d'un projet. Refusé pendant que le projet tourne (npm lancé par Ruche).
#[tauri::command(async)]
pub fn cleanup_delete(app: AppHandle, project_id: String, folder: String) -> Result<(), String> {
    let p = projects::find(&app, &project_id)?;
    let dir = Path::new(&p.path);
    // Seulement un dossier de la liste, dont le fichier témoin existe : jamais un chemin venu de l'interface
    let Some((folder, _)) = REGENERABLE.iter().find(|(f, w)| *f == folder && dir.join(w).is_file()) else {
        return Err("dossier non supprimable".into());
    };
    if services::running_ids(&app).iter().any(|i| *i == format!("project:{}", p.id) || i.starts_with(&format!("project:{}:", p.id))) {
        return Err(format!("{} tourne : arrête-le avant le ménage", p.name));
    }
    let path = dir.join(folder);
    if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err("lien symbolique : non supprimé".into());
    }
    // remove_dir_all ne suit pas les liens ni les jonctions : rien hors du dossier n'est touché
    fs::remove_dir_all(&path).map_err(|e| format!("{folder} : {e}"))
}

// ---------- Diagnostic ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    group: &'static str,
    title: String,
    /// `ok`, `warn` ou `error`.
    level: &'static str,
    detail: String,
    /// Extension PHP qu'un clic peut activer dans php.ini.
    fix: Option<String>,
}

fn check(group: &'static str, title: impl Into<String>, level: &'static str, detail: impl Into<String>) -> Check {
    Check { group, title: title.into(), level, detail: detail.into(), fix: None }
}

struct PhpInfo {
    version: String,
    ini: Option<PathBuf>,
    extensions: Vec<String>,
}

fn php_info(php: &Path) -> Option<PhpInfo> {
    let code = r#"echo PHP_VERSION, "\n", php_ini_loaded_file() ?: "", "\n", strtolower(implode(",", get_loaded_extensions()));"#;
    let out = Command::new(php).args(["-r", code]).creation_flags(CREATE_NO_WINDOW).stdin(Stdio::null()).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let mut lines = text.lines();
    let version = lines.next()?.trim().to_string();
    let ini = lines.next().map(str::trim).filter(|s| !s.is_empty()).map(PathBuf::from);
    let extensions = lines.next().unwrap_or_default().split(',').map(|e| e.trim().replace(' ', "_")).collect();
    (out.status.success() && !version.is_empty()).then_some(PhpInfo { version, ini, extensions })
}

/// Extension activable : son .dll est présent dans `ext` à côté de php.exe.
fn ext_dll(php: &Path, ext: &str) -> bool {
    php.parent().is_some_and(|d| d.join("ext").join(format!("php_{ext}.dll")).is_file())
}

/// Extensions courantes de Symfony / Laravel.
const BASE_EXTENSIONS: [&str; 9] = ["ctype", "curl", "fileinfo", "intl", "mbstring", "openssl", "pdo_mysql", "tokenizer", "zip"];

fn tool_version(program: &str, args: &[&str], path: Option<&std::ffi::OsStr>) -> Option<String> {
    let mut cmd = Command::new(program);
    cmd.args(args).creation_flags(CREATE_NO_WINDOW).stdin(Stdio::null());
    if let Some(path) = path {
        cmd.env("PATH", path);
    }
    let out = cmd.output().ok()?;
    let line = String::from_utf8_lossy(&out.stdout).lines().map(str::trim).find(|l| !l.is_empty())?.to_string();
    out.status.success().then_some(line)
}

/// Contrainte `require.php` de Composer (`^8.2`, `>=8.1`, `8.2.*`) respectée ? None si illisible (`||`…).
fn php_matches(constraint: &str, version: &str) -> Option<bool> {
    let req = semver::VersionReq::parse(&constraint.replace(".*", "")).ok()?;
    let v = semver::Version::parse(version.split(['-', '+']).next()?).ok()?;
    Some(req.matches(&v))
}

/// Tout ce qui peut empêcher un projet de tourner, avec la correction quand Ruche sait la faire.
#[tauri::command(async)]
pub fn env_doctor(app: AppHandle) -> Result<Vec<Check>, String> {
    let mut out = Vec::new();
    let projects_list: Vec<Project> = projects::load(&app)?;
    let php = php_exe(&app, None);
    let info = php.as_deref().and_then(php_info);

    // PHP
    match (&php, &info) {
        (None, _) => out.push(check("PHP", "PHP introuvable", "error", "Ajoute PHP (ou Apache d'XAMPP) dans Services.")),
        (Some(p), None) => out.push(check("PHP", "PHP ne démarre pas", "error", p.display().to_string())),
        (Some(p), Some(i)) => {
            out.push(check("PHP", format!("PHP {}", i.version), "ok", p.display().to_string()));
            match &i.ini {
                Some(ini) => out.push(check("PHP", "php.ini chargé", "ok", ini.display().to_string())),
                None => out.push(check("PHP", "Aucun php.ini chargé", "warn", "Copie php.ini-development en php.ini à côté de php.exe.")),
            }
        }
    }

    // Extensions demandées par les projets (`ext-*` de composer.json), puis les courantes
    if let (Some(php), Some(info)) = (&php, &info) {
        let mut wanted: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let php_projects: Vec<&Project> = projects_list.iter().filter(|p| matches!(p.kind.as_str(), "php" | "symfony" | "laravel")).collect();
        for p in &php_projects {
            let composer: serde_json::Value = fs::read_to_string(Path::new(&p.path).join("composer.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
            let require = composer.get("require").and_then(|r| r.as_object()).cloned().unwrap_or_default();
            for k in require.keys().filter_map(|k| k.strip_prefix("ext-")) {
                wanted.entry(k.to_lowercase()).or_default().push(p.name.clone());
            }
            if let Some(c) = require.get("php").and_then(|v| v.as_str())
                && php_matches(c, &info.version) == Some(false)
            {
                    out.push(check("Projets", format!("{} demande PHP {c}", p.name), "error", format!("PHP {} installé : choisis une autre version dans la fiche du projet.", info.version)));
            }
        }
        if !php_projects.is_empty() {
            for e in BASE_EXTENSIONS {
                wanted.entry(e.into()).or_default();
            }
        }
        for (ext, by) in wanted {
            if info.extensions.contains(&ext) {
                continue;
            }
            let fixable = info.ini.is_some() && ext_dll(php, &ext);
            let detail = if by.is_empty() { "Utilisée par Symfony et Laravel.".to_string() } else { format!("Requise par {}.", by.join(", ")) };
            let mut c = check("PHP", format!("Extension {ext} désactivée"), if by.is_empty() { "warn" } else { "error" }, detail);
            c.fix = fixable.then_some(ext);
            out.push(c);
        }
    }

    // Outils
    let php_path = php.as_deref().and_then(Path::parent).and_then(|d| std::env::join_paths(std::iter::once(d.to_path_buf()).chain(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()))).ok());
    match tool_version("cmd.exe", &["/D", "/C", "composer", "--version", "--no-ansi"], php_path.as_deref()) {
        Some(v) => out.push(check("Outils", "Composer", "ok", v)),
        None => out.push(check("Outils", "Composer introuvable", "warn", "Installe Composer (getcomposer.org) pour les projets PHP.")),
    }
    match node::installs().first() {
        Some(n) => out.push(check("Outils", format!("Node.js {}", n.version), "ok", n.dir.display().to_string())),
        None => out.push(check("Outils", "Node.js introuvable", "warn", "Installe Node.js depuis Services pour les projets JavaScript.")),
    }
    match tool_version("git", &["--version"], None) {
        Some(v) => {
            out.push(check("Outils", "Git", "ok", v));
            for (key, label) in [("user.name", "nom"), ("user.email", "e-mail")] {
                if tool_version("git", &["config", "--global", key], None).is_none() {
                    out.push(check("Outils", format!("Git : {label} non configuré"), "warn", format!("git config --global {key} \"…\" (sinon les commits échouent)")));
                }
            }
        }
        None => out.push(check("Outils", "Git introuvable", "error", "Installe Git (git-scm.com).")),
    }

    // Services : programme présent, port libre
    for s in services::load_config(&app)?.services {
        match s.binary.as_deref() {
            Some(b) if Path::new(b).is_file() => {}
            Some(b) => {
                out.push(check("Services", format!("{} : programme introuvable", s.name), "error", b.to_string()));
                continue;
            }
            None => {
                out.push(check("Services", format!("{} : non configuré", s.name), "warn", "Choisis son programme dans Services."));
                continue;
            }
        }
        if services::is_running(&app, &s.id) {
            out.push(check("Services", format!("{} en marche", s.name), "ok", format!("port {}", s.port)));
        } else if let Some(owner) = services::port_owner(s.port) {
            out.push(check("Services", format!("{} : port {} déjà pris", s.name, s.port), "warn", format!("{} (PID {}) : arrête-le depuis Ports utilisés.", owner.name, owner.pid)));
        } else {
            out.push(check("Services", s.name.clone(), "ok", format!("prêt, port {} libre", s.port)));
        }
    }
    Ok(out)
}

/// Retire le `;` devant `extension=<ext>` (ou ajoute la ligne). Fichier sauvegardé une fois en `.ruche-bak`.
fn enable_in(ini: &Path, ext: &str) -> Result<(), String> {
    let text = fs::read_to_string(ini).map_err(|e| e.to_string())?;
    let backup = ini.with_extension("ini.ruche-bak");
    if !backup.exists() {
        fs::copy(ini, &backup).map_err(|e| e.to_string())?;
    }
    fs::write(ini, enable_text(&text, ext)).map_err(|e| e.to_string())
}

fn enable_text(text: &str, ext: &str) -> String {
    let names = [format!("extension={ext}"), format!("extension=php_{ext}.dll"), format!("extension={ext}.dll")];
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    if lines.iter().any(|l| names.contains(&l.trim().to_string())) {
        return text.to_string();
    }
    match lines.iter().position(|l| l.trim_start().starts_with(';') && names.contains(&l.trim().trim_start_matches(';').trim().to_string())) {
        Some(i) => lines[i] = lines[i].trim().trim_start_matches(';').trim().to_string(),
        None => lines.push(format!("extension={ext}")),
    }
    lines.join(nl) + nl
}

/// Active une extension dans le php.ini du PHP utilisé (sauvegardé une fois en `php.ini.ruche-bak`).
#[tauri::command(async)]
pub fn php_enable_extension(app: AppHandle, ext: String) -> Result<String, String> {
    if ext.is_empty() || ext.len() > 40 || !ext.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
        return Err("extension invalide".into());
    }
    let php = php_exe(&app, None).ok_or("PHP introuvable")?;
    let ini = php_info(&php).and_then(|i| i.ini).ok_or("aucun php.ini chargé")?;
    if !ext_dll(&php, &ext) {
        return Err(format!("php_{ext}.dll absent du dossier ext"));
    }
    // WAMP : Apache lit phpForApache.ini, la ligne de commande php.ini
    for file in [ini.clone(), ini.with_file_name("phpForApache.ini")].into_iter().filter(|f| f.is_file()) {
        enable_in(&file, &ext)?;
    }
    Ok(ini.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_env_vars() {
        let template = "APP_ENV=local
# commentaire
MAIL_HOST=smtp.test # serveur
STRIPE_KEY=\"pk_x\"
APP_ENV=prod
";
        let env = "APP_ENV=dev
# MAIL_HOST=old
";
        let missing = missing_vars(template, env);
        assert_eq!(missing, [("MAIL_HOST", "smtp.test"), ("STRIPE_KEY", "\"pk_x\"")].map(|(k, v)| (k.to_string(), v.to_string())));
        // ligne commentée réactivée avec la valeur du modèle, le reste ajouté à la fin
        assert_eq!(set_vars(env, &missing), "APP_ENV=dev
MAIL_HOST=smtp.test
STRIPE_KEY=\"pk_x\"
");
    }

    #[test]
    fn env_lines() {
        let text = "# Base\r\nAPP_ENV=dev\r\nAPP_SECRET= # à remplir\r\n# DB_HOST=127.0.0.1\r\nDB_PASSWORD=\"old\" # mot de passe\r\n";
        let sets = [("APP_SECRET", "abc"), ("DB_HOST", "localhost"), ("DB_PASSWORD", "\"new\""), ("DB_PORT", "3306")].map(|(k, v)| (k.to_string(), v.to_string()));
        assert_eq!(
            set_vars(text, &sets),
            "# Base\r\nAPP_ENV=dev\r\nAPP_SECRET=abc # à remplir\r\nDB_HOST=localhost\r\nDB_PASSWORD=\"new\" # mot de passe\r\nDB_PORT=3306\r\n"
        );
        assert_eq!(set_vars("export KEY=1", &[("KEY".into(), "2".into())]), "export KEY=2");
        assert_eq!(set_vars("KEY=# vide\n", &[("KEY".into(), "2".into())]), "KEY=2 # vide\n");
        assert_eq!(trailing_comment("A=b#c"), "");
        assert_eq!(trailing_comment("A='x # y' # z"), " # z");
        // Commentaire seul après le = : valeur vide
        assert_eq!(databases::env_vars("APP_SECRET= # à remplir\nB=1 # un")["APP_SECRET"], "");
        assert_eq!(databases::env_vars("B=1 # un")["B"], "1");
    }

    #[test]
    fn names_and_values() {
        assert_eq!(folder_name("https://gitlab.com/ecole/Mon-Projet.git").as_deref(), Some("Mon-Projet"));
        assert_eq!(folder_name("git@github.com:a/b.git").as_deref(), Some("b"));
        assert!(valid_git_url("https://github.com/a/b") && !valid_git_url("--upload-pack=x") && !valid_git_url("https://a b"));
        assert_eq!(db_name("Mon Projet (v2)"), "mon_projet__v2");
        assert!(version_matches("8.3.14", "8.3") && version_matches("20.11.1", "20") && !version_matches("8.30.1", "8.3"));
        assert_eq!(short_version("v20.11.1", 1), "20");
        let rf: RucheFile = serde_json::from_str(r#"{"services":["apache","mysql"],"php":"8.3","inconnu":1}"#).unwrap();
        assert_eq!((rf.services.len(), rf.php.as_deref(), rf.node), (2, Some("8.3"), None));
        assert_eq!(serde_json::to_string(&RucheFile { php: Some("8.3".into()), ..Default::default() }).unwrap(), r#"{"php":"8.3"}"#);
        assert_eq!(pct("p@ss w\"$"), "p%40ss%20w%22%24");
        assert_eq!(env_value("root"), "root");
        assert_eq!(env_value("a b\"c"), "\"a b\\\"c\"");
        assert_eq!(server_version("mysql", "10.4.32-MariaDB"), "10.4.32-MariaDB");
        assert_eq!(server_version("mysql", "8.0.36-log"), "8.0.36");
        assert_eq!(server_version("postgres", "PostgreSQL 16.2, compiled by Visual C++"), "16");
        assert_eq!(php_matches("^8.2", "8.1.10"), Some(false));
        assert_eq!(php_matches(">=8.1", "8.2.12"), Some(true));
        assert_eq!(random_bytes(32).len(), 32);
        assert_ne!(random_bytes(16), random_bytes(16));
    }

    #[test]
    fn devmail_and_sizes() {
        let (file, sets) = devmail_vars("symfony", "MAILER_DSN=null://null\n").unwrap();
        assert_eq!((file, sets[0].1.as_str()), (".env.local", "smtp://localhost:1025"));
        let (file, sets) = devmail_vars("laravel", "MAIL_MAILER=log\nMAIL_SCHEME=null\nMAIL_HOST=127.0.0.1\n").unwrap();
        let keys: Vec<&str> = sets.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(file, ".env");
        assert!(keys.contains(&"MAIL_SCHEME") && !keys.contains(&"MAIL_ENCRYPTION"));
        assert!(devmail_vars("node", "PORT=3000").is_err());

        let dir = std::env::temp_dir().join(format!("ruche-size-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("a/b")).unwrap();
        fs::write(dir.join("a/x"), [0u8; 10]).unwrap();
        fs::write(dir.join("a/b/y"), [0u8; 5]).unwrap();
        assert_eq!(dir_size(&dir), 15);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn php_ini() {
        assert_eq!(enable_text(";extension=intl\r\nextension=zip\r\n", "intl"), "extension=intl\r\nextension=zip\r\n");
        assert_eq!(enable_text("extension=zip\n", "zip"), "extension=zip\n");
        assert_eq!(enable_text("a=1\n", "gd"), "a=1\nextension=gd\n");
    }

    /// Sur le PHP de WAMP / XAMPP du PC : version, php.ini, extensions.
    #[test]
    #[ignore]
    fn live_php() {
        let php = PathBuf::from(std::env::var("RUCHE_PHP").unwrap_or(r"C:\wamp64\bin\php\php8.4.10\php.exe".into()));
        let i = php_info(&php).expect("php");
        println!("{} {:?} {}", i.version, i.ini, i.extensions.join(","));
        assert!(i.extensions.contains(&"core".to_string()));
    }

    #[test]
    fn zip_root_stripped() {
        let dir = std::env::temp_dir().join(format!("ruche-import-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let archive = dir.join("p.zip");
        let mut w = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
        for (name, body) in [("projet/index.php", "<?php"), ("projet/src/App.php", "x"), ("../evil.txt", "no"), ("__MACOSX/projet/._index.php", "")] {
            w.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            io::Write::write_all(&mut w, body.as_bytes()).unwrap();
        }
        w.finish().unwrap();
        let dest = dir.join("out");
        extract(&archive, &dest).unwrap();
        assert!(dest.join("index.php").is_file() && dest.join("src/App.php").is_file());
        assert!(!dir.join("evil.txt").exists() && !dest.join("__MACOSX").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
