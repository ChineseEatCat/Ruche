//! Projets (§6.12) : un dossier relié en quelques clics, puis tout ouvrir d'un coup
//! (services nécessaires, éditeur, URL locale).
//!
//! Sécurité (§9) : `projects.json` n'est écrit que par Rust. Le dossier vient du sélecteur natif,
//! l'éditeur d'une liste d'exécutables détectés ici, les services de `services.json`. Le frontend ne
//! donne que des ids, un nom, une URL http(s) et des ids de profil.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use crate::{node, services};

use crate::services::win::CREATE_NO_WINDOW;
const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    pub path: String,
    /// `symfony`, `laravel`, `php`, `node`, `rust`, `python`, `java` ou `other`.
    pub kind: String,
    /// Id de `EDITORS`.
    pub editor: Option<String>,
    /// Ids de `services.json` à démarrer au lancement.
    pub services: Vec<String>,
    pub local_url: Option<String>,
    /// Script de `package.json` lancé par « Lancer le projet » (`npm run <script>`).
    #[serde(default)]
    pub npm_script: Option<String>,
    /// Scripts npm lancés en plus, en parallèle (ex. `server` pour le partage de Merise Studio).
    #[serde(default)]
    pub extra_scripts: Vec<String>,
    /// Version de Node.js choisie pour ce projet ; sinon celle demandée par .nvmrc / package.json.
    #[serde(default)]
    pub node_version: Option<String>,
    /// php.exe choisi pour ce projet (une des installations détectées) ; sinon celui du service PHP.
    #[serde(default)]
    pub php: Option<String>,
    /// JDK (dossier JAVA_HOME) choisi pour ce projet ; sinon celui de la version demandée par pom.xml / Gradle.
    #[serde(default)]
    pub java: Option<String>,
    /// Adresse locale servie par Apache (`mon-projet.test` ou `.local`).
    #[serde(default)]
    pub host: Option<String>,
    /// Port du serveur du projet (Vite, Next…) vers lequel l'adresse locale renvoie ; sinon Apache sert le dossier.
    #[serde(default)]
    pub proxy_port: Option<u16>,
    /// Connexion du module Databases liée au projet.
    #[serde(default)]
    pub database: Option<String>,
    /// Conteneurs Docker (noms) démarrés au lancement du projet.
    #[serde(default)]
    pub containers: Vec<String>,
    pub profile_ids: Vec<String>,
    /// Dernier lancement (secondes Unix), pour « Projets récents ».
    pub last_opened: Option<u64>,
    /// Liens rapides : maquette, tableau de tâches, doc, serveur de recette…
    #[serde(default)]
    pub links: Vec<Link>,
    /// Dossier du projet sur certains PC (nom du PC), s'il diffère de `path` : la synchronisation entre PC garde
    /// le dossier de chacun. Une fois chargé, `path` est le dossier de ce PC et `paths[ce PC]` le dossier partagé.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub paths: BTreeMap<String, String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Link {
    pub name: String,
    pub url: String,
}

/// Remplace les liens rapides du projet (http ou https uniquement, 30 au plus).
#[tauri::command(async)]
pub fn project_set_links(app: AppHandle, id: String, links: Vec<Link>) -> Result<Project, String> {
    if links.len() > 30 {
        return Err("30 liens au plus".into());
    }
    for l in &links {
        let ok_url = (l.url.starts_with("https://") || l.url.starts_with("http://")) && l.url.len() <= 500 && !l.url.contains(char::is_whitespace);
        if !ok_url {
            return Err(format!("adresse invalide : {}", l.url));
        }
        if l.name.trim().is_empty() || l.name.len() > 60 {
            return Err("nom de lien vide ou trop long".into());
        }
    }
    let mut projects = load(&app)?;
    let p = projects.iter_mut().find(|p| p.id == id).ok_or("projet inconnu")?;
    p.links = links.into_iter().map(|l| Link { name: l.name.trim().into(), url: l.url }).collect();
    let p = p.clone();
    save(&app, &projects)?;
    Ok(p)
}

// ---------- projects.json ----------

fn file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("projects.json"))
}

fn pc() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_default()
}

/// Échange `path` et le dossier de ce PC (`paths[ce PC]`) : au chargement, puis à l'enregistrement pour remettre
/// le dossier partagé dans `path`.
pub(crate) fn localize(projects: &mut [Project]) {
    let pc = pc();
    for p in projects {
        if let Some(local) = p.paths.get_mut(&pc) {
            std::mem::swap(&mut p.path, local);
        }
    }
}

pub(crate) fn load(app: &AppHandle) -> Result<Vec<Project>, String> {
    let mut list: Vec<Project> = match fs::read_to_string(file(app)?) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| e.to_string())?,
        Err(_) => Vec::new(),
    };
    localize(&mut list);
    Ok(list)
}

pub(crate) fn save(app: &AppHandle, projects: &[Project]) -> Result<(), String> {
    let mut list = projects.to_vec();
    localize(&mut list);
    crate::write_json(&file(app)?, &list)
}

/// Dossier du projet sur ce PC seulement (les autres PC synchronisés gardent le leur). None = sélecteur annulé.
#[tauri::command(async)]
pub fn project_relocate(app: AppHandle, id: String) -> Result<Option<Project>, String> {
    let Some(picked) = app.dialog().file().set_title("Dossier du projet sur ce PC").blocking_pick_folder() else {
        return Ok(None);
    };
    let dir = picked.into_path().map_err(|e| e.to_string())?.to_string_lossy().into_owned();
    let mut projects = load(&app)?;
    let p = projects.iter_mut().find(|p| p.id == id).ok_or("projet inconnu")?;
    let shared = std::mem::replace(&mut p.path, dir);
    p.paths.entry(pc()).or_insert(shared);
    let p = p.clone();
    save(&app, &projects)?;
    Ok(Some(p))
}

/// Retire un profil d'une liste ; un élément qui n'était que dans ce profil passe dans `fallback`.
fn forget(ids: &mut Vec<String>, id: &str, fallback: &str) {
    ids.retain(|x| x != id);
    if ids.is_empty() {
        ids.push(fallback.to_string());
    }
}

/// Profil supprimé (§6.15) : retiré des projets et des connexions Databases, rien n'est perdu.
#[tauri::command(async)]
pub fn profile_forget(app: AppHandle, id: String, fallback: String) -> Result<(), String> {
    if id == fallback || id.is_empty() || fallback.is_empty() {
        return Err("profil invalide".into());
    }
    let mut projects = load(&app)?;
    projects.iter_mut().for_each(|p| forget(&mut p.profile_ids, &id, &fallback));
    save(&app, &projects)?;
    let mut conns = crate::databases::load(&app)?;
    conns.iter_mut().for_each(|c| forget(&mut c.profile_ids, &id, &fallback));
    crate::databases::save(&app, &conns)
}

/// Relie une connexion du module Databases au projet.
pub(crate) fn set_database(app: &AppHandle, id: &str, database: &str) -> Result<(), String> {
    let mut projects = load(app)?;
    projects.iter_mut().find(|p| p.id == id).ok_or("projet inconnu")?.database = Some(database.into());
    save(app, &projects)
}

pub(crate) fn find(app: &AppHandle, id: &str) -> Result<Project, String> {
    load(app)?.into_iter().find(|p| p.id == id).ok_or_else(|| "projet inconnu".into())
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

// ---------- Détection ----------

/// Type de projet d'après ses fichiers ; front et back dans des sous-dossiers (`client/`, `server/`) :
/// type du back, celui de l'interface (JavaFX, front web) seulement à défaut.
fn detect_kind(dir: &Path) -> String {
    let here = kind_here(dir);
    if here != "other" {
        return here.into();
    }
    let subs: Vec<PathBuf> = sub_dirs(dir).iter().map(|d| dir.join(d)).collect();
    let backs: Vec<&str> = subs.iter().filter(|d| !is_front(d)).map(|d| kind_here(d)).collect();
    let all: Vec<&str> = subs.iter().map(|d| kind_here(d)).collect();
    let order = ["java", "laravel", "symfony", "php", "python", "rust", "node"];
    order.into_iter().find(|k| backs.contains(k)).or_else(|| order.into_iter().find(|k| all.contains(k))).unwrap_or("other").into()
}

/// Dossier d'interface : JavaFX, Electron ou front web (Vite, Next, Angular…), par opposition au back.
fn is_front(dir: &Path) -> bool {
    java_run(dir).is_some_and(|(_, n)| n == "javafx:run")
        || fs::read_to_string(dir.join("package.json")).is_ok_and(|t| t.contains("\"electron\""))
        || web_port(dir).is_some_and(|p| p.1)
}

/// Sous-dossiers directs où chercher un front ou un back (ni cachés, ni dépendances), triés.
pub(crate) fn sub_dirs(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !matches!(n.as_str(), "node_modules" | "vendor" | "target") && valid_script(&format!("{n}/x")))
        .collect();
    out.sort();
    out
}

fn kind_here(dir: &Path) -> &'static str {
    let read = |f: &str| fs::read_to_string(dir.join(f)).unwrap_or_default();
    let has = |f: &str| dir.join(f).exists();
    let kind = if has("composer.json") {
        let composer = read("composer.json");
        if composer.contains("\"laravel/framework\"") {
            "laravel"
        } else if composer.contains("\"symfony/framework-bundle\"") {
            "symfony"
        } else {
            "php"
        }
    } else if has("package.json") {
        "node"
    } else if has("Cargo.toml") {
        "rust"
    } else if has("pyproject.toml") || has("requirements.txt") {
        "python"
    } else if has("pom.xml") || has("build.gradle") || has("build.gradle.kts") {
        "java"
    } else if fs::read_dir(dir).into_iter().flatten().flatten().any(|e| e.path().extension().is_some_and(|x| x == "php")) {
        "php"
    } else {
        "other"
    };
    kind
}

fn is_php(kind: &str) -> bool {
    matches!(kind, "php" | "symfony" | "laravel")
}

/// `C:\wamp64\www\site\` → `http://localhost/site` (+ `/public` pour Symfony / Laravel).
fn local_url_for(dir: &Path, kind: &str, apache_port: u16) -> Option<String> {
    let rel = services::web_roots().into_iter().find_map(|root| dir.strip_prefix(&root).ok().map(Path::to_path_buf))?;
    let mut url = String::from("http://localhost");
    if apache_port != 80 {
        url += &format!(":{apache_port}");
    }
    for part in rel.components() {
        url += "/";
        url += &part.as_os_str().to_string_lossy().replace(' ', "%20");
    }
    if matches!(kind, "symfony" | "laravel") && dir.join("public").is_dir() {
        url += "/public";
    }
    Some(url)
}

/// Lancement Spring Boot ou JavaFX (dossier sans package.json) : wrapper du dossier (`mvnw.cmd`, `gradlew.bat`),
/// sinon Maven / Gradle du PATH. (programme, nom du lancement), jamais une commande venue du frontend.
/// `javafx:run` est la tâche `run` sous Gradle.
fn java_run(dir: &Path) -> Option<(&'static str, &'static str)> {
    if dir.join("package.json").exists() {
        return None;
    }
    let read = |f: &str| fs::read_to_string(dir.join(f)).unwrap_or_default();
    let pom = read("pom.xml");
    let gradle = read("build.gradle") + &read("build.gradle.kts");
    let mvn = if dir.join("mvnw.cmd").is_file() { "mvnw.cmd" } else { "mvn" };
    let gr = if dir.join("gradlew.bat").is_file() { "gradlew.bat" } else { "gradle" };
    if pom.contains("spring-boot") {
        Some((mvn, "spring-boot:run"))
    } else if gradle.contains("org.springframework.boot") {
        Some((gr, "bootRun"))
    } else if pom.contains("javafx-maven-plugin") {
        Some((mvn, "javafx:run"))
    } else if gradle.contains("org.openjfx.javafxplugin") {
        Some((gr, "javafx:run"))
    } else {
        None
    }
}

/// Port web d'un dossier lancé et s'il s'agit d'un front : Spring Boot (`server.port`), front Node (Vite, Next,
/// Angular, port écrit dans les scripts), back Node (`PORT || 5000`, `.listen(3000`). JavaFX, Electron : aucun.
fn web_port(dir: &Path) -> Option<(u16, bool)> {
    if let Some((_, name)) = java_run(dir) {
        return (name != "javafx:run").then(|| (spring_port(dir), false));
    }
    let pkg = fs::read_to_string(dir.join("package.json")).ok()?;
    let has = |dep: &str| pkg.contains(&format!("\"{dep}\""));
    if has("electron") {
        return None;
    }
    let digits = |r: &str| r.trim_start_matches([' ', '=', ':', '(', '\'', '"']).split(|c: char| !c.is_ascii_digit()).next().and_then(|n| n.parse::<u16>().ok());
    let flag = ["--port", " -p "].iter().find_map(|f| pkg.split(f).skip(1).find_map(digits));
    let vite = || {
        ["vite.config.ts", "vite.config.js", "vite.config.mjs", "vite.config.mts"].iter().find_map(|f| fs::read_to_string(dir.join(f)).ok()).and_then(|t| t.split("port").skip(1).find_map(digits))
    };
    let front = if has("vite") {
        Some(vite().unwrap_or(5173))
    } else if has("next") || has("react-scripts") || has("nuxt") {
        Some(3000)
    } else if has("@angular/core") {
        Some(4200)
    } else if has("@vue/cli-service") {
        Some(8080)
    } else {
        None
    };
    if let Some(port) = front {
        return Some((flag.unwrap_or(port), true));
    }
    let back = ["index.js", "server.js", "app.js", "main.js", "src/index.js", "src/server.js", "src/app.js", "src/index.ts", "src/server.ts", "src/main.ts"]
        .iter()
        .filter_map(|f| fs::read_to_string(dir.join(f)).ok())
        .find_map(|t| ["PORT || ", "PORT ?? ", ".listen("].iter().find_map(|k| t.split(k).skip(1).find_map(digits)));
    flag.or(back).map(|p| (p, false))
}

/// Adresse ouverte au lancement : port du front s'il en a un, sinon celui du back.
fn default_url(root: &Path, scripts: &[String]) -> Option<String> {
    let ports: Vec<(u16, bool)> = scripts.iter().filter_map(|s| web_port(&script_dir(root, s).0)).collect();
    ports.iter().find(|p| p.1).or(ports.first()).map(|(port, _)| format!("http://localhost:{port}"))
}

/// `server.port` de `application.properties` / `application.yml` (8080 par défaut), `${PORT:8081}` compris.
fn spring_port(dir: &Path) -> u16 {
    let res = dir.join("src/main/resources");
    let number = |v: &str| v.split(|c: char| !c.is_ascii_digit()).find(|n| !n.is_empty()).and_then(|n| n.parse().ok());
    let props = fs::read_to_string(res.join("application.properties")).unwrap_or_default();
    let from_props = props.lines().find_map(|l| l.trim().strip_prefix("server.port").and_then(|v| number(v.trim_start_matches([' ', '=', ':']))));
    let yml = ["application.yml", "application.yaml"].iter().find_map(|f| fs::read_to_string(res.join(f)).ok()).unwrap_or_default();
    let from_yml = yml.lines().skip_while(|l| !l.starts_with("server:")).skip(1).take_while(|l| l.starts_with(' ')).find_map(|l| l.trim().strip_prefix("port:").and_then(number));
    from_props.or(from_yml).unwrap_or(8080)
}

/// Scripts du projet, puis ceux des sous-dossiers (`client/dev`, `server/spring-boot:run`).
fn npm_scripts(dir: &Path) -> Vec<String> {
    let mut out = own_scripts(dir);
    for sub in sub_dirs(dir) {
        out.extend(own_scripts(&dir.join(&sub)).into_iter().map(|s| format!("{sub}/{s}")));
    }
    out
}

/// `client/dev` → (dossier `client` du projet, `dev`) ; `dev` → (dossier du projet, `dev`).
pub(crate) fn script_dir(root: &Path, script: &str) -> (PathBuf, String) {
    match script.split_once('/') {
        Some((sub, name)) => (root.join(sub), name.to_string()),
        None => (root.to_path_buf(), script.to_string()),
    }
}

fn is_java_script(s: &str) -> bool {
    ["spring-boot:run", "bootRun", "javafx:run"].iter().any(|x| s.rsplit('/').next() == Some(x))
}

/// Dossier du Node.js du projet : celui du premier script npm lancé (front ou back), sinon la racine.
fn node_dir(p: &Project) -> PathBuf {
    match p.npm_script.iter().chain(&p.extra_scripts).find(|s| !is_java_script(s)) {
        Some(s) => script_dir(Path::new(&p.path), s).0,
        None => PathBuf::from(&p.path),
    }
}

/// Dossier lancé par Maven / Gradle (racine ou sous-dossier du back), pour le JDK.
fn java_dir(p: &Project) -> Option<PathBuf> {
    match p.npm_script.iter().chain(&p.extra_scripts).find(|s| is_java_script(s)) {
        Some(s) => Some(script_dir(Path::new(&p.path), s).0),
        None => (p.kind == "java").then(|| PathBuf::from(&p.path)),
    }
}

/// JDK du projet (JAVA_HOME), s'il en a un.
pub(crate) fn java_home(p: &Project) -> Option<String> {
    crate::java::resolve(&java_dir(p)?, p.java.as_deref()).map(|j| j.home)
}

/// Scripts de `package.json`, ou la commande Spring Boot d'un projet Java.
fn own_scripts(dir: &Path) -> Vec<String> {
    if let Some((_, arg)) = java_run(dir) {
        return vec![arg.to_string()];
    }
    fs::read_to_string(dir.join("package.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("scripts")?.as_object().map(|o| o.keys().cloned().collect()))
        .unwrap_or_default()
}

/// Nom passé à `cmd /K npm run` : caractères sûrs seulement (pas de `&`, `|`, guillemets…).
/// `dossier/script` : dossier sans `.` au début ni séparateur.
fn valid_script(s: &str) -> bool {
    let ok = |x: &str, extra: &str| !x.is_empty() && x.len() <= 64 && x.chars().all(|c| c.is_ascii_alphanumeric() || extra.contains(c));
    match s.split_once('/') {
        Some((dir, name)) => ok(dir, "_.-") && !dir.starts_with('.') && ok(name, ":_.-"),
        None => ok(s, ":_.-"),
    }
}

/// Port d'une URL locale (`http://localhost:5173/` → 5173), pour attendre que le serveur réponde.
fn local_port(url: &str) -> Option<u16> {
    let host = url.split("://").nth(1)?.split('/').next()?;
    let (name, port) = match host.rsplit_once(':') {
        Some((h, p)) => (h, p.parse().ok()?),
        None => (host, if url.starts_with("https") { 443 } else { 80 }),
    };
    matches!(name, "localhost" | "127.0.0.1").then_some(port)
}

// ---------- Éditeurs ----------

/// (id, nom, motifs sous une variable d'environnement). Le plus récent trouvé est utilisé.
const EDITORS: &[(&str, &str, &[(&str, &str)])] = &[
    ("vscode", "VS Code", &[("LOCALAPPDATA", r"Programs\Microsoft VS Code\Code.exe"), ("ProgramFiles", r"Microsoft VS Code\Code.exe")]),
    ("phpstorm", "PhpStorm", &[("LOCALAPPDATA", r"Programs\PhpStorm*\bin\phpstorm64.exe"), ("ProgramFiles", r"JetBrains\PhpStorm*\bin\phpstorm64.exe")]),
    ("idea", "IntelliJ IDEA", &[("LOCALAPPDATA", r"Programs\IntelliJ IDEA*\bin\idea64.exe"), ("ProgramFiles", r"JetBrains\IntelliJ IDEA*\bin\idea64.exe")]),
    ("webstorm", "WebStorm", &[("LOCALAPPDATA", r"Programs\WebStorm*\bin\webstorm64.exe"), ("ProgramFiles", r"JetBrains\WebStorm*\bin\webstorm64.exe")]),
];

fn editor_exe(id: &str) -> Option<PathBuf> {
    let (_, _, patterns) = EDITORS.iter().find(|e| e.0 == id)?;
    let mut found: Vec<(PathBuf, String)> = patterns
        .iter()
        .filter_map(|(var, pat)| std::env::var(var).ok().map(|base| services::glob(Path::new(&base), pat)))
        .flatten()
        .collect();
    found.sort_by_key(|(_, v)| services::version_key(v));
    found.pop().map(|(p, _)| p)
}

#[derive(Serialize)]
pub struct Editor {
    id: &'static str,
    name: &'static str,
}

/// Éditeurs installés sur le PC.
#[tauri::command(async)]
pub fn project_editors() -> Vec<Editor> {
    EDITORS.iter().filter(|e| editor_exe(e.0).is_some()).map(|e| Editor { id: e.0, name: e.1 }).collect()
}

fn default_editor(kind: &str) -> Option<String> {
    let order: &[&str] = if is_php(kind) { &["phpstorm", "vscode", "idea"] } else if kind == "java" { &["idea", "vscode"] } else { &["vscode", "webstorm", "idea", "phpstorm"] };
    order.iter().find(|id| editor_exe(id).is_some()).map(|id| id.to_string())
}

// ---------- Git ----------

pub(crate) fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git").arg("-C").arg(dir).args(args).creation_flags(CREATE_NO_WINDOW).stdin(Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim_end().to_string())
}

/// Part d'un auteur dans un projet de groupe.
#[derive(Serialize, Debug, PartialEq)]
pub struct Contributor {
    name: String,
    commits: u32,
    added: u64,
    removed: u64,
    /// Fichiers différents touchés.
    files: u32,
}

/// Sortie de `git log --numstat --format=%x1e%aN%x1f%aE` → auteurs (regroupés par e-mail), du plus actif au moins actif.
fn contributors(log: &str) -> Vec<Contributor> {
    let mut by: Vec<(String, Contributor, std::collections::HashSet<String>)> = Vec::new();
    for record in log.split('\u{1e}').filter(|r| !r.trim().is_empty()) {
        let mut lines = record.lines();
        let Some((name, email)) = lines.next().and_then(|l| l.split_once('\u{1f}')) else { continue };
        let key = email.trim().to_lowercase();
        let i = by.iter().position(|(k, ..)| *k == key).unwrap_or_else(|| {
            by.push((key, Contributor { name: name.trim().into(), commits: 0, added: 0, removed: 0, files: 0 }, Default::default()));
            by.len() - 1
        });
        let (_, c, files) = &mut by[i];
        c.commits += 1;
        for l in lines {
            let mut parts = l.splitn(3, '\t');
            let (Some(a), Some(r), Some(path)) = (parts.next(), parts.next(), parts.next()) else { continue };
            // « - » : fichier binaire, aucune ligne comptée
            c.added += a.parse::<u64>().unwrap_or(0);
            c.removed += r.parse::<u64>().unwrap_or(0);
            files.insert(path.to_string());
        }
    }
    let mut out: Vec<Contributor> = by.into_iter().map(|(_, mut c, f)| (c.files = f.len() as u32, c).1).collect();
    out.sort_by(|a, b| (b.added + b.removed).cmp(&(a.added + a.removed)).then(b.commits.cmp(&a.commits)));
    out
}

/// Part de chacun dans le projet (commits, lignes, fichiers), depuis `since` (secondes Unix) ou depuis le début.
/// Fusions et fichiers de verrouillage des dépendances exclus.
#[tauri::command(async)]
pub fn project_contributors(app: AppHandle, id: String, since: Option<i64>) -> Result<Vec<Contributor>, String> {
    let p = find(&app, &id)?;
    let since = since.map(|s| format!("--since=@{s}"));
    let mut args = vec!["log", "--no-merges", "--numstat", "--format=%x1e%aN%x1f%aE"];
    if let Some(s) = &since {
        args.push(s);
    }
    args.extend(["--", ".", ":(exclude)package-lock.json", ":(exclude)composer.lock", ":(exclude)yarn.lock", ":(exclude)pnpm-lock.yaml"]);
    let log = git(Path::new(&p.path), &args).ok_or("historique Git illisible")?;
    Ok(contributors(&log))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitInfo {
    branch: String,
    /// Fichiers modifiés, ajoutés ou non suivis.
    changes: usize,
    /// `[ahead 1, behind 2]` tel que donné par Git, ou vide.
    tracking: String,
    last_commit: Option<Commit>,
    remote: Option<String>,
}

#[derive(Serialize)]
pub struct Commit {
    hash: String,
    subject: String,
    author: String,
    /// Secondes Unix.
    time: u64,
}

/// `## main...origin/main [ahead 1]` → (`main`, `[ahead 1]`).
fn parse_branch(line: &str) -> (String, String) {
    let line = line.trim_start_matches("## ");
    let line = line.strip_prefix("No commits yet on ").unwrap_or(line);
    let (head, tracking) = match line.find(" [") {
        Some(i) => (&line[..i], line[i + 1..].to_string()),
        None => (line, String::new()),
    };
    (head.split("...").next().unwrap_or(head).to_string(), tracking)
}

/// Travail Git pas encore poussé : fichiers modifiés, commits en avance.
#[derive(Serialize)]
pub struct Pending {
    id: String,
    name: String,
    changes: usize,
    ahead: u32,
}

/// Nombre après `ahead ` dans `[ahead 2, behind 1]`.
fn ahead_of(tracking: &str) -> u32 {
    tracking.split("ahead ").nth(1).map(|t| t.chars().take_while(char::is_ascii_digit).collect::<String>()).and_then(|n| n.parse().ok()).unwrap_or(0)
}

/// Projets (tous profils) avec des modifications non commitées ou des commits non poussés : rappel avant de fermer Ruche.
#[tauri::command(async)]
pub fn projects_pending(app: AppHandle) -> Result<Vec<Pending>, String> {
    let handles: Vec<_> = load(&app)?
        .into_iter()
        .map(|p| {
            std::thread::spawn(move || {
                let g = git_info(Path::new(&p.path))?;
                let ahead = ahead_of(&g.tracking);
                (g.changes > 0 || ahead > 0).then(|| Pending { id: p.id, name: p.name, changes: g.changes, ahead })
            })
        })
        .collect();
    Ok(handles.into_iter().filter_map(|h| h.join().ok().flatten()).collect())
}

fn git_info(dir: &Path) -> Option<GitInfo> {
    if !dir.join(".git").exists() {
        return None;
    }
    let status = git(dir, &["status", "--porcelain=v1", "--branch"])?;
    let mut lines = status.lines();
    let (branch, tracking) = parse_branch(lines.next().unwrap_or_default());
    let last_commit = git(dir, &["log", "-1", "--format=%h%x1f%s%x1f%an%x1f%ct"]).and_then(|l| {
        let f: Vec<&str> = l.split('\u{1f}').collect();
        (f.len() == 4).then(|| Commit { hash: f[0].into(), subject: f[1].into(), author: f[2].into(), time: f[3].parse().unwrap_or(0) })
    });
    Some(GitInfo { branch, changes: lines.filter(|l| !l.is_empty()).count(), tracking, last_commit, remote: git(dir, &["remote", "get-url", "origin"]) })
}

fn readme(dir: &Path) -> Option<String> {
    let file = fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| {
        p.is_file() && p.file_stem().is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case("readme"))
    })?;
    let bytes = fs::read(file).ok()?;
    // ponytail: 64 Ko affichés, un README plus long est tronqué
    Some(String::from_utf8_lossy(&bytes[..bytes.len().min(64 * 1024)]).into_owned())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInfo {
    exists: bool,
    kind: String,
    git: Option<GitInfo>,
    readme: Option<String>,
    /// Scripts npm disponibles.
    scripts: Vec<String>,
    /// Version de Node.js demandée et fichier qui la donne (.nvmrc, .node-version, package.json).
    node_spec: Option<String>,
    node_source: Option<String>,
    /// Fichiers `.env*` à la racine du projet.
    env_files: Vec<String>,
    /// Version majeure de Java demandée (pom.xml, Gradle) par le projet ou son back.
    java_spec: Option<u32>,
}

/// Infos en direct : type, Git, README.
#[tauri::command(async)]
pub fn project_inspect(app: AppHandle, id: String) -> Result<ProjectInfo, String> {
    let p = find(&app, &id)?;
    let dir = Path::new(&p.path);
    if !dir.is_dir() {
        return Ok(ProjectInfo { exists: false, kind: p.kind, git: None, readme: None, scripts: Vec::new(), node_spec: None, node_source: None, env_files: Vec::new(), java_spec: None });
    }
    let spec = node::project_spec(&node_dir(&p));
    Ok(ProjectInfo {
        exists: true,
        kind: detect_kind(dir),
        git: git_info(dir),
        readme: readme(dir),
        scripts: npm_scripts(dir),
        node_spec: spec.as_ref().map(|s| s.0.clone()),
        node_source: spec.map(|s| s.1.to_string()),
        env_files: env_files(dir),
        java_spec: java_dir(&p).and_then(|d| crate::java::project_spec(&d)),
    })
}

// ---------- Fichiers .env (§11.3) ----------
// Le contenu ne passe jamais par les logs, les notifications ni l'export de configuration.

/// `.env`, `.env.local`, `.env.example`… : un nom de fichier seul, jamais un chemin.
fn valid_env_name(n: &str) -> bool {
    n.starts_with(".env") && n.len() <= 64 && !n.contains("..") && n.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

fn env_files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| valid_env_name(n))
        .collect();
    // .env d'abord, puis par nom
    names.sort_by_key(|n| (n != ".env", n.clone()));
    names
}

#[tauri::command(async)]
pub fn project_env_read(app: AppHandle, id: String, name: String) -> Result<String, String> {
    let p = find(&app, &id)?;
    if !valid_env_name(&name) {
        return Err("nom de fichier invalide".into());
    }
    let bytes = fs::read(Path::new(&p.path).join(&name)).map_err(|e| e.to_string())?;
    if bytes.len() > 1_000_000 {
        return Err("fichier trop gros".into());
    }
    String::from_utf8(bytes).map_err(|_| "fichier dans un encodage autre que UTF-8".into())
}

// ---------- Rendu : zip du projet ----------

/// Dossiers jamais rendus quand le projet n'est pas un dépôt Git (dépendances, compilation, caches, IDE).
const SKIP_DIRS: [&str; 12] = ["node_modules", "vendor", "target", ".git", ".idea", ".vs", ".vscode", "__pycache__", ".venv", "venv", "dist", "build"];
const SKIP_PATHS: [&str; 4] = ["var/cache", "var/log", "storage/logs", "storage/framework"];

/// `.env`, `.env.local`… : secrets ; `.env.example` / `.env.dist` sont des modèles et partent avec le rendu.
fn is_secret_env(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.starts_with(".env") && !matches!(name, ".env.example" | ".env.dist" | ".env.sample" | ".env.template")
}

/// Fichiers à rendre (chemins relatifs avec `/`). Dépôt Git : fichiers suivis, plus les nouveaux non ignorés
/// (sauf `.env*`) ; sinon tout le dossier sans dépendances, caches ni `.env*`.
pub(crate) fn deliverable_files(dir: &Path) -> Vec<String> {
    let list = |args: &[&str]| git(dir, args).map(|out| out.split('\0').filter(|f| !f.is_empty() && dir.join(f).is_file()).map(String::from).collect::<Vec<_>>());
    if let Some(mut files) = list(&["ls-files", "-z", "--cached"]) {
        files.extend(list(&["ls-files", "-z", "--others", "--exclude-standard"]).unwrap_or_default().into_iter().filter(|f| !is_secret_env(f)));
        files.sort();
        files.dedup();
        return files;
    }
    let mut files = Vec::new();
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        for e in fs::read_dir(dir.join(&rel)).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = if rel.as_os_str().is_empty() { name.clone() } else { format!("{}/{name}", rel.to_string_lossy().replace('\\', "/")) };
            match e.file_type() {
                Ok(t) if t.is_dir() && !SKIP_DIRS.contains(&name.as_str()) && !SKIP_PATHS.contains(&path.as_str()) => stack.push(PathBuf::from(&path)),
                Ok(t) if t.is_file() && !is_secret_env(&path) => files.push(path),
                _ => {}
            }
        }
    }
    files.sort();
    files
}

/// Zip prêt à rendre : `<dossier>/…` avec les fichiers du projet, et `database.sql` si demandé. Renvoie le chemin.
#[tauri::command]
pub async fn project_export_zip(app: AppHandle, id: String, with_db: bool) -> Result<Option<String>, String> {
    let p = find(&app, &id)?;
    let dir = PathBuf::from(&p.path);
    let root = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.name.clone());
    let app2 = app.clone();
    let name = format!("{root}.zip");
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app2.dialog().file().set_title("Zip du rendu").set_file_name(name).add_filter("Zip", &["zip"]).blocking_save_file().and_then(|p| p.into_path().ok())
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(dest) = picked else { return Ok(None) };

    let dump = match (with_db, &p.database) {
        (true, Some(db)) => {
            let schema = crate::databases::load(&app)?.into_iter().find(|c| &c.id == db).and_then(|c| c.database);
            let file = std::env::temp_dir().join(format!("ruche-rendu-{}.sql", std::process::id()));
            crate::databases::dump_to(&app, db, schema.as_deref(), &file, false).await?;
            Some(file)
        }
        (true, None) => return Err("aucune base liée au projet".into()),
        _ => None,
    };

    let result = tauri::async_runtime::spawn_blocking({
        let (dest, dump) = (dest.clone(), dump.clone());
        move || write_zip(&dir, &root, &dest, dump.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?;
    if let Some(f) = dump {
        let _ = fs::remove_file(f);
    }
    result.map(|_| Some(dest.to_string_lossy().into_owned()))
}

fn write_zip(dir: &Path, root: &str, dest: &Path, dump: Option<&Path>) -> Result<(), String> {
    use zip::write::SimpleFileOptions;
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(true);
    let mut zip = zip::ZipWriter::new(fs::File::create(dest).map_err(|e| e.to_string())?);
    let mut add = |name: String, path: &Path| -> Result<(), String> {
        zip.start_file(name, opts).map_err(|e| e.to_string())?;
        std::io::copy(&mut fs::File::open(path).map_err(|e| format!("{} : {e}", path.display()))?, &mut zip).map(|_| ()).map_err(|e| e.to_string())
    };
    for f in deliverable_files(dir) {
        add(format!("{root}/{f}"), &dir.join(&f))?;
    }
    if let Some(d) = dump {
        add(format!("{root}/database.sql"), d)?;
    }
    zip.finish().map(|_| ()).map_err(|e| e.to_string())
}

// ---------- Erreurs PHP : journaux suivis pendant qu'on travaille sur le projet ----------

/// Journaux surveillés : ceux du projet (Symfony, Laravel…), `logs/error.log` d'Apache et
/// `logs/php_error_log` de PHP (XAMPP), pour les services configurés et le PHP du projet.
fn error_logs(app: &AppHandle, p: &Project) -> Vec<PathBuf> {
    error_log_files(&services::load_config(app).map(|c| c.services).unwrap_or_default(), p)
}

pub(crate) fn error_log_files(services: &[services::ServiceConfig], p: &Project) -> Vec<PathBuf> {
    let dir = Path::new(&p.path);
    let mut files: Vec<PathBuf> = log_files(dir).into_iter().map(|f| dir.join(f)).collect();
    let mut php_dirs: Vec<PathBuf> = p.php.as_deref().and_then(|x| Path::new(x).parent()).map(Path::to_path_buf).into_iter().collect();
    for s in services {
        let Some(bin) = s.binary.as_deref().map(Path::new) else { continue };
        match s.kind.as_str() {
            "apache" => {
                if let Some(root) = bin.parent().and_then(Path::parent) {
                    files.push(root.join(r"logs\error.log"));
                    php_dirs.extend(root.parent().map(|x| x.join("php")));
                }
            }
            "php" => php_dirs.extend(bin.parent().map(Path::to_path_buf)),
            _ => {}
        }
    }
    files.extend(php_dirs.iter().map(|d| d.join(r"logs\php_error_log")));
    files.sort();
    files.dedup();
    files.retain(|f| f.is_file());
    files
}

#[derive(Serialize)]
pub struct ErrorTail {
    /// Lignes complètes ajoutées depuis le dernier appel, par fichier.
    lines: Vec<String>,
    /// Position de lecture de chaque fichier, à renvoyer au prochain appel.
    from: HashMap<String, u64>,
}

/// Nouvelles lignes des journaux d'erreurs. Un fichier encore inconnu est lu à partir de sa fin.
#[tauri::command(async)]
pub fn project_error_tail(app: AppHandle, id: String, from: HashMap<String, u64>) -> Result<ErrorTail, String> {
    use std::io::{Read, Seek, SeekFrom};
    const MAX: u64 = 256 * 1024;
    let p = find(&app, &id)?;
    let mut tail = ErrorTail { lines: Vec::new(), from: HashMap::new() };
    for file in error_logs(&app, &p) {
        let key = file.to_string_lossy().into_owned();
        let Ok(mut f) = fs::File::open(&file) else { continue };
        let size = f.metadata().map(|m| m.len()).unwrap_or(0);
        let mut pos = match from.get(&key) {
            None => size,
            Some(&x) if x > size => 0, // fichier vidé ou remplacé
            Some(&x) => x,
        };
        pos = pos.max(size.saturating_sub(MAX));
        let mut buf = Vec::new();
        if size > pos && f.seek(SeekFrom::Start(pos)).is_ok() {
            let _ = f.by_ref().take(size - pos).read_to_end(&mut buf);
        }
        // Dernière ligne en cours d'écriture : relue au prochain appel
        let end = buf.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
        tail.lines.extend(String::from_utf8_lossy(&buf[..end]).lines().filter(|l| !l.trim().is_empty()).map(String::from));
        tail.from.insert(key, pos + end as u64);
    }
    Ok(tail)
}

/// Ouvre un fichier du projet à une ligne dans l'éditeur du projet (erreur PHP, trace…).
#[tauri::command(async)]
pub fn project_open_at(app: AppHandle, id: String, file: String, line: u32) -> Result<(), String> {
    let p = find(&app, &id)?;
    let root = fs::canonicalize(&p.path).map_err(|e| e.to_string())?;
    let target = fs::canonicalize(&file).map_err(|_| format!("{file} introuvable"))?;
    let rel = target.strip_prefix(&root).map_err(|_| "fichier hors du dossier du projet".to_string())?;
    let path = Path::new(&p.path).join(rel);
    let editor = p.editor.as_deref().ok_or("aucun éditeur choisi")?;
    let mut cmd = Command::new(editor_exe(editor).ok_or("éditeur introuvable sur ce PC")?);
    if editor == "vscode" {
        cmd.arg(&p.path).arg("-g").arg(format!("{}:{line}", path.display()));
    } else {
        cmd.arg("--line").arg(line.max(1).to_string()).arg(&path);
    }
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(|_| ()).map_err(|e| e.to_string())
}

// ---------- Logs des fichiers du projet ----------

/// Dossiers de logs courants : Laravel, Symfony, et génériques.
const LOG_DIRS: [&str; 4] = ["storage/logs", "var/log", "logs", "log"];

/// Fichiers `*.log` du projet (chemins relatifs avec `/`), du plus récent au plus ancien.
fn log_files(dir: &Path) -> Vec<String> {
    let mut files: Vec<(SystemTime, String)> = LOG_DIRS
        .iter()
        .flat_map(|d| fs::read_dir(dir.join(d)).into_iter().flatten().flatten().map(move |e| (d, e)))
        .filter(|(_, e)| e.file_type().is_ok_and(|t| t.is_file()) && e.file_name().to_string_lossy().ends_with(".log"))
        .map(|(d, e)| (e.metadata().and_then(|m| m.modified()).unwrap_or(UNIX_EPOCH), format!("{d}/{}", e.file_name().to_string_lossy())))
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    files.into_iter().map(|f| f.1).collect()
}

#[tauri::command(async)]
pub fn project_logs(app: AppHandle, id: String) -> Result<Vec<String>, String> {
    Ok(log_files(Path::new(&find(&app, &id)?.path)))
}

#[derive(Serialize)]
pub struct LogChunk {
    text: String,
    /// Taille du fichier : position du prochain appel.
    size: u64,
    /// Lecture repartie de la fin (premier appel, fichier vidé ou remplacé) : remplacer l'affichage.
    reset: bool,
}

/// Suite d'un fichier de logs depuis `from` ; sans `from`, ses 64 derniers Ko. Fichiers détectés uniquement.
#[tauri::command(async)]
pub fn project_log_tail(app: AppHandle, id: String, file: String, from: Option<u64>) -> Result<LogChunk, String> {
    use std::io::{Read, Seek, SeekFrom};
    const TAIL: u64 = 64 * 1024;
    let dir = PathBuf::from(find(&app, &id)?.path);
    if !log_files(&dir).contains(&file) {
        return Err("fichier de logs inconnu".into());
    }
    let mut f = fs::File::open(dir.join(&file)).map_err(|e| e.to_string())?;
    let size = f.metadata().map_err(|e| e.to_string())?.len();
    let reset = from.is_none_or(|x| x > size || size - x > 4 * TAIL);
    let start = if reset { size.saturating_sub(TAIL) } else { from.unwrap_or(0) };
    f.seek(SeekFrom::Start(start)).map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    f.take(size - start).read_to_end(&mut buf).map_err(|e| e.to_string())?;
    let mut text = String::from_utf8_lossy(&buf).into_owned();
    // Reprise au milieu du fichier : la première ligne est coupée
    if reset && start > 0 {
        text = text.split_once('\n').map(|x| x.1.to_string()).unwrap_or_default();
    }
    Ok(LogChunk { text, size, reset })
}

/// Écrit (ou crée) un fichier `.env*` à la racine du projet.
#[tauri::command(async)]
pub fn project_env_write(app: AppHandle, id: String, name: String, content: String) -> Result<(), String> {
    let p = find(&app, &id)?;
    if !valid_env_name(&name) || content.len() > 1_000_000 {
        return Err("nom de fichier ou contenu invalide".into());
    }
    fs::write(Path::new(&p.path).join(&name), content).map_err(|e| e.to_string())
}

// ---------- Commandes ----------

#[tauri::command(async)]
pub fn projects_list(app: AppHandle) -> Result<Vec<Project>, String> {
    load(&app)
}

/// Choix du dossier dans le sélecteur natif. Un dossier déjà relié est rattaché au profil.
#[tauri::command(async)]
pub fn project_add(app: AppHandle, profile_id: String) -> Result<Option<Project>, String> {
    let Some(picked) = app.dialog().file().set_title("Dossier du projet").blocking_pick_folder() else {
        return Ok(None);
    };
    let dir = picked.into_path().map_err(|e| e.to_string())?;
    add_dir(&app, profile_id, &dir).map(Some)
}

/// `owner/repo` GitHub : lettres, chiffres, `.`, `-`, `_` (rien qu'un shell ou git puisse interpréter).
fn valid_repo(full: &str) -> bool {
    let mut parts = full.split('/');
    let ok = |p: Option<&str>| p.is_some_and(|p| !p.is_empty() && p.len() <= 100 && !p.starts_with(['.', '-']) && p.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)));
    ok(parts.next()) && ok(parts.next()) && parts.next().is_none()
}

/// `owner/repo` d'une adresse de dépôt GitHub (https ou ssh).
fn github_name(remote: &str) -> Option<String> {
    let rest = remote.strip_prefix("https://github.com/").or_else(|| remote.strip_prefix("git@github.com:"))?;
    let name = rest.trim_end_matches('/').trim_end_matches(".git");
    valid_repo(name).then(|| name.to_string())
}

/// Dépôts GitHub des projets reliés : (`owner/repo` en minuscules, id du projet).
#[tauri::command(async)]
pub fn projects_github(app: AppHandle) -> Result<Vec<(String, String)>, String> {
    Ok(load(&app)?
        .into_iter()
        .filter_map(|p| Some((github_name(&git(Path::new(&p.path), &["remote", "get-url", "origin"])?)?.to_lowercase(), p.id)))
        .collect())
}

/// Clone un dépôt GitHub dans un dossier choisi, puis le relie comme projet.
/// Dépôt privé : l'authentification passe par le Gestionnaire d'identifiants Git (fenêtre de connexion de Git).
#[tauri::command(async)]
pub fn project_clone(app: AppHandle, profile_id: String, repo: String) -> Result<Option<Project>, String> {
    if !valid_repo(&repo) {
        return Err("nom de dépôt invalide".into());
    }
    let Some(picked) = app.dialog().file().set_title("Dossier où cloner le dépôt").blocking_pick_folder() else {
        return Ok(None);
    };
    let parent = picked.into_path().map_err(|e| e.to_string())?;
    let dir = parent.join(repo.split('/').nth(1).unwrap_or(&repo));
    if dir.exists() {
        return Err(format!("{} existe déjà", dir.display()));
    }
    let out = Command::new("git")
        .args(["clone", &format!("https://github.com/{repo}.git")])
        .arg(&dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("git introuvable : {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("git clone : {}", err.lines().filter(|l| !l.trim().is_empty()).last().unwrap_or("échec")));
    }
    add_dir(&app, profile_id, &dir).map(Some)
}

/// Relie un dossier comme projet (ou le rattache au profil s'il l'est déjà).
pub(crate) fn add_dir(app: &AppHandle, profile_id: String, dir: &Path) -> Result<Project, String> {
    let app = app.clone();
    let path = dir.to_string_lossy().to_string();
    let mut projects = load(&app)?;
    if let Some(p) = projects.iter_mut().find(|p| p.path.eq_ignore_ascii_case(&path)) {
        if !p.profile_ids.contains(&profile_id) {
            p.profile_ids.push(profile_id);
        }
        let p = p.clone();
        save(&app, &projects)?;
        return Ok(p);
    }

    let kind = detect_kind(dir);
    let config = services::load_config(&app)?;
    let apache_port = config.services.iter().find(|s| s.kind == "apache").map_or(80, |s| s.port);
    let local_url = local_url_for(dir, &kind, apache_port);
    // Projet PHP dans www / htdocs : Apache + la base configurée
    let wanted: &[&str] = if local_url.is_some() && is_php(&kind) { &["apache", "mysql", "mariadb"] } else { &[] };
    // Projet Node : `npm run dev` (ou `start`) au lancement
    let scripts = npm_scripts(dir);
    // Un lancement par dossier (Spring Boot, JavaFX, sinon `dev` ou `start`) : le back en principal, l'interface en plus
    let mut picks: Vec<String> = Vec::new();
    for want in ["spring-boot:run", "bootRun", "javafx:run", "dev", "start"] {
        for sc in &scripts {
            let (folder, name) = sc.rsplit_once('/').unwrap_or(("", sc));
            if name == want && !picks.iter().any(|x| x.rsplit_once('/').map_or("", |f| f.0) == folder) {
                picks.push(sc.clone());
            }
        }
    }
    if !matches!(kind.as_str(), "node" | "java") {
        picks.clear();
    }
    picks.sort_by_key(|sc| is_front(&script_dir(dir, sc).0));
    let npm_script = picks.first().cloned();
    // Adresse du front lancé (Vite…), sinon du back (Spring Boot, Express)
    let local_url = default_url(dir, &picks).or(local_url);
    let services = config.services.iter().filter(|s| wanted.contains(&s.id.as_str())).map(|s| s.id.clone()).take(2).collect();
    let project = Project {
        id: format!("{:x}", now() * 1000 + projects.len() as u64),
        name: dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.clone()),
        path,
        editor: default_editor(&kind),
        kind,
        services,
        local_url,
        npm_script,
        extra_scripts: picks.into_iter().skip(1).collect(),
        node_version: None,
        php: None,
        java: None,
        host: None,
        proxy_port: None,
        database: None,
        containers: Vec::new(),
        profile_ids: vec![profile_id],
        last_opened: None,
        links: Vec::new(),
        paths: BTreeMap::new(),
    };
    projects.push(project.clone());
    save(&app, &projects)?;
    Ok(project)
}

/// Fiche projet : champs modifiables, tous validés ici.
#[tauri::command(async)]
pub fn project_update(
    app: AppHandle,
    id: String,
    name: String,
    editor: Option<String>,
    services: Vec<String>,
    local_url: Option<String>,
    npm_script: Option<String>,
    extra_scripts: Vec<String>,
    node_version: Option<String>,
    php: Option<String>,
    java: Option<String>,
    host: Option<String>,
    proxy_port: Option<u16>,
    database: Option<String>,
    containers: Vec<String>,
    profile_ids: Vec<String>,
) -> Result<Vec<Project>, String> {
    let name = name.trim().to_string();
    if name.is_empty() || name.chars().count() > 80 {
        return Err("nom invalide".into());
    }
    if editor.as_deref().is_some_and(|e| !EDITORS.iter().any(|x| x.0 == e)) {
        return Err("éditeur inconnu".into());
    }
    let known = services::load_config(&app)?.services;
    if services.iter().any(|s| !known.iter().any(|k| &k.id == s)) {
        return Err("service inconnu".into());
    }
    let local_url = local_url.map(|u| u.trim().to_string()).filter(|u| !u.is_empty());
    if local_url.as_deref().is_some_and(|u| !(u.starts_with("http://") || u.starts_with("https://")) || u.len() > 500) {
        return Err("l'URL locale doit commencer par http:// ou https://".into());
    }
    if profile_ids.is_empty() {
        return Err("le projet doit rester dans au moins un profil".into());
    }
    let host = host.map(|h| h.trim().to_ascii_lowercase()).filter(|h| !h.is_empty());
    if host.as_deref().is_some_and(|h| !crate::vhosts::valid_host(h)) {
        return Err("adresse invalide : lettres, chiffres et tirets, terminée par .test ou .local".into());
    }
    let mut projects = load(&app)?;
    if host.is_some() && projects.iter().any(|x| x.id != id && x.host == host) {
        return Err("adresse déjà utilisée par un autre projet".into());
    }
    let p = projects.iter_mut().find(|p| p.id == id).ok_or("projet inconnu")?;
    if npm_script.as_deref().is_some_and(|s| !valid_script(s) || !npm_scripts(Path::new(&p.path)).iter().any(|x| x == s)) {
        return Err("script npm inconnu".into());
    }
    if extra_scripts.iter().any(|s| !valid_script(s) || Some(s) == npm_script.as_ref() || !npm_scripts(Path::new(&p.path)).contains(s)) {
        return Err("script npm supplémentaire inconnu".into());
    }
    if node_version.as_deref().is_some_and(|v| !node::installs().iter().any(|i| i.version == v)) {
        return Err("version de Node.js non installée".into());
    }
    if php.as_deref().is_some_and(|b| !services::installs("php").iter().any(|i| i.binary == b)) {
        return Err("version de PHP introuvable".into());
    }
    if java.as_deref().is_some_and(|h| !crate::java::installs().iter().any(|j| j.home == h)) {
        return Err("JDK introuvable".into());
    }
    if database.as_deref().is_some_and(|d| !crate::databases::load(&app).unwrap_or_default().iter().any(|c| c.id == d)) {
        return Err("connexion inconnue".into());
    }
    if containers.iter().any(|c| c.is_empty() || c.len() > 128 || !c.chars().all(|x| x.is_ascii_alphanumeric() || "_.-".contains(x))) {
        return Err("nom de conteneur invalide".into());
    }
    let scripts_changed = p.npm_script != npm_script || p.extra_scripts != extra_scripts;
    p.containers = containers;
    p.database = database;
    p.npm_script = npm_script;
    p.extra_scripts = extra_scripts;
    p.node_version = node_version;
    p.php = php;
    p.java = java;
    p.proxy_port = proxy_port.filter(|_| host.is_some());
    p.host = host;
    p.name = name;
    p.editor = editor;
    p.services = services;
    p.local_url = local_url;
    // Spring Boot lancé par Ruche sans adresse : celle de son port, pour attendre le démarrage et ouvrir la page
    // Lancements changés et pas d'adresse : celle du front (sinon du back), pour attendre le démarrage et ouvrir la page
    if p.local_url.is_none() && scripts_changed {
        let scripts: Vec<String> = p.npm_script.iter().chain(&p.extra_scripts).cloned().collect();
        p.local_url = default_url(Path::new(&p.path), &scripts);
    }
    // Type relu (projet ajouté avant la détection des sous-dossiers front / back)
    if Path::new(&p.path).is_dir() {
        p.kind = detect_kind(Path::new(&p.path));
    }
    p.profile_ids = profile_ids;
    save(&app, &projects)?;
    Ok(projects)
}

/// Retire le projet de Ruche (le dossier n'est pas touché).
#[tauri::command(async)]
pub fn project_remove(app: AppHandle, id: String) -> Result<Vec<Project>, String> {
    let mut projects = load(&app)?;
    // Corbeille : le projet n'est que délié (son dossier reste), restaurable 30 jours
    if let Some(p) = projects.iter().find(|p| p.id == id) {
        crate::trash::put(&app, "project", &p.name, serde_json::to_value(p).map_err(|e| e.to_string())?)?;
    }
    projects.retain(|p| p.id != id);
    save(&app, &projects)?;
    Ok(projects)
}

/// Remet un projet sorti de la corbeille (ignoré si un projet du même id ou dossier existe déjà).
pub(crate) fn restore(app: &AppHandle, data: serde_json::Value) -> Result<(), String> {
    let p: Project = serde_json::from_value(data).map_err(|e| e.to_string())?;
    let mut projects = load(app)?;
    if !projects.iter().any(|x| x.id == p.id || x.path.eq_ignore_ascii_case(&p.path)) {
        projects.push(p);
        save(app, &projects)?;
    }
    Ok(())
}

fn open_editor(p: &Project) -> Result<(), String> {
    let id = p.editor.as_deref().ok_or("aucun éditeur choisi")?;
    let exe = editor_exe(id).ok_or("éditeur introuvable sur ce PC")?;
    Command::new(exe).arg(&p.path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn project_open_editor(app: AppHandle, id: String) -> Result<(), String> {
    open_editor(&find(&app, &id)?)
}

/// Ouvre le dossier dans l'Explorateur.
#[tauri::command(async)]
pub fn project_open_folder(app: AppHandle, id: String) -> Result<(), String> {
    let p = find(&app, &id)?;
    app.opener().open_path(&p.path, None::<&str>).map_err(|e| e.to_string())
}

/// PATH avec les versions de PHP, de Node.js et de Java du projet en premier (terminal, npm, composer, artisan, mvn).
pub(crate) fn tools_path(p: &Project) -> Option<std::ffi::OsString> {
    let jdk = java_home(p).map(|h| PathBuf::from(h).join("bin"));
    let first: Vec<PathBuf> = [php_for(p).and_then(|b| b.parent().map(Path::to_path_buf)), node_for(p).map(|i| i.dir), jdk].into_iter().flatten().collect();
    if first.is_empty() {
        return None;
    }
    let rest = std::env::var_os("PATH").unwrap_or_default();
    std::env::join_paths(first.into_iter().chain(std::env::split_paths(&rest))).ok()
}

/// php.exe choisi pour le projet, s'il existe encore.
fn php_for(p: &Project) -> Option<PathBuf> {
    p.php.as_deref().map(PathBuf::from).filter(|b| b.is_file())
}

/// Version de Node.js du projet, parmi celles installées.

fn node_for(p: &Project) -> Option<node::NodeInstall> {
    let spec = node::project_spec(&node_dir(p));
    node::resolve(&node::installs(), spec.as_ref().map(|s| s.0.as_str()), p.node_version.as_deref())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeCheck {
    spec: Option<String>,
    source: Option<String>,
    /// Version qui sera utilisée ; absente = demander à l'utilisateur.
    resolved: Option<node::NodeInstall>,
    installed: Vec<node::NodeInstall>,
    /// Version à proposer au téléchargement.
    candidate: Option<String>,
}

/// Avant « Lancer le projet » (script npm) : la version de Node.js à utiliser est-elle installée ?
#[tauri::command(async)]
pub fn project_node(app: AppHandle, id: String) -> Result<NodeCheck, String> {
    let p = find(&app, &id)?;
    let spec = node::project_spec(&node_dir(&p));
    let installed = node::installs();
    let resolved = node::resolve(&installed, spec.as_ref().map(|s| s.0.as_str()), p.node_version.as_deref());
    let candidate = if resolved.is_none() { node::candidate(spec.as_ref().map(|s| s.0.as_str())) } else { None };
    Ok(NodeCheck { spec: spec.as_ref().map(|s| s.0.clone()), source: spec.map(|s| s.1.to_string()), resolved, installed, candidate })
}

/// Invite de commandes dans le dossier.
#[tauri::command(async)]
pub fn project_open_terminal(app: AppHandle, id: String) -> Result<(), String> {
    let p = find(&app, &id)?;
    let mut cmd = Command::new("cmd.exe");
    cmd.current_dir(&p.path).creation_flags(CREATE_NEW_CONSOLE);
    if let Some(path) = tools_path(&p) {
        cmd.env("PATH", path);
    }
    if let Some(home) = java_home(&p) {
        cmd.env("JAVA_HOME", home);
    }
    cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Id du processus npm d'un projet dans le suivi des processus (statut, logs, arrêt).
fn npm_id(p: &Project) -> String {
    format!("project:{}", p.id)
}

/// `npm run <script>` sans fenêtre, suivi comme un service : logs dans Ruche, Arrêter / Redémarrer.
/// Script principal (`project:<id>`) puis scripts supplémentaires (`project:<id>:<script>`).
fn start_npm(app: &AppHandle, p: &Project) -> Result<(), String> {
    if let Some(script) = &p.npm_script {
        run_script(app, p, script, &npm_id(p))?;
    }
    for script in &p.extra_scripts {
        run_script(app, p, script, &format!("{}:{script}", npm_id(p)))?;
    }
    Ok(())
}

/// Tous les processus npm du projet (principal et supplémentaires).
fn stop_npm(app: &AppHandle, p: &Project) {
    for id in services::running_ids(app).into_iter().filter(|i| *i == npm_id(p) || i.starts_with(&format!("{}:", npm_id(p)))) {
        services::stop(app, &id);
    }
}

fn run_script(app: &AppHandle, p: &Project, script: &str, id: &str) -> Result<(), String> {
    if !valid_script(script) {
        return Err("aucun script npm valide".into());
    }
    if services::is_running(app, id) {
        return Ok(());
    }
    let mut cmd = Command::new("cmd.exe");
    // Nom de script vérifié (lettres, chiffres, `:_.-`) ou commande Spring Boot fixe : rien que cmd puisse interpréter
    let (dir, name) = script_dir(Path::new(&p.path), script);
    let label = match java_run(&dir).filter(|(_, arg)| *arg == name) {
        Some((exe, arg)) => {
            // Sortie sans couleurs ni barre de progression : lisible dans les logs
            let gradle = exe.starts_with("gradle");
            let plain = if gradle { "--console=plain" } else { "-B" };
            let task = if gradle && arg == "javafx:run" { "run" } else { arg };
            if exe.contains('.') {
                // Wrapper du projet par son chemin complet (cmd ne cherche pas toujours dans le dossier courant)
                cmd = Command::new(dir.join(exe));
                cmd.args([plain, task]);
            } else {
                cmd.args(["/D", "/C", exe, plain, task]);
            }
            format!("{exe} {task}")
        }
        None => {
            cmd.args(["/D", "/C", "npm", "run", &name]);
            format!("npm run {name}")
        }
    };
    let label = match script.split_once('/') {
        Some((sub, _)) => format!("{sub} · {label}"),
        None => label,
    };
    cmd.current_dir(&dir).env("NO_COLOR", "1").env("FORCE_COLOR", "0");
    if let Some(path) = tools_path(p) {
        cmd.env("PATH", path);
    }
    if let Some(home) = java_home(p) {
        cmd.env("JAVA_HOME", home);
    }
    let name = format!("{} ({label})", p.name);
    services::spawn_tracked(app, id, &name, cmd, serde_json::json!({ "module": "projects", "sub": p.id })).map_err(|e| format!("{label} : {e}"))
}

/// Dépendances à réinstaller : fichier de verrouillage plus récent que l'installation
/// (après un pull, un changement de branche, un clone…). 5 s de marge : l'installation réécrit parfois le verrou juste après.
fn stale_deps(dir: &Path) -> Vec<String> {
    let mtime = |f: &str| fs::metadata(dir.join(f)).and_then(|m| m.modified()).ok();
    [("composer", "composer.lock", "vendor/composer/installed.json"), ("npm", "package-lock.json", "node_modules/.package-lock.json")]
        .into_iter()
        .filter(|(_, lock, installed)| match (mtime(lock), mtime(installed)) {
            (Some(l), Some(i)) => l.duration_since(i).is_ok_and(|d| d > Duration::from_secs(5)),
            (Some(_), None) => true,
            _ => false,
        })
        .map(|(tool, ..)| tool.to_string())
        .collect()
}

#[tauri::command(async)]
pub fn project_deps_status(app: AppHandle, id: String) -> Result<Vec<String>, String> {
    let p = find(&app, &id)?;
    let root = Path::new(&p.path);
    let mut out = stale_deps(root);
    // Sous-dossiers lancés (front, back) : `client/npm`
    let mut subs: Vec<&str> = p.npm_script.iter().chain(&p.extra_scripts).filter_map(|s| s.split_once('/').map(|x| x.0)).collect();
    subs.sort();
    subs.dedup();
    for sub in subs {
        out.extend(stale_deps(&root.join(sub)).into_iter().map(|t| format!("{sub}/{t}")));
    }
    Ok(out)
}

/// `composer install` ou `npm install` dans le dossier du projet : commande fixe, avec le PHP et le Node du projet.
#[tauri::command(async)]
pub fn project_install_deps(app: AppHandle, id: String, tool: String) -> Result<(), String> {
    let p = find(&app, &id)?;
    // `client/npm` : installation dans un sous-dossier du projet
    if tool.split_once('/').is_some_and(|(sub, _)| !sub_dirs(Path::new(&p.path)).iter().any(|d| d == sub)) {
        return Err("dossier inconnu".into());
    }
    let (dir, tool) = script_dir(Path::new(&p.path), &tool);
    let args: &[&str] = match tool.as_str() {
        "composer" => &["composer", "install", "--no-interaction"],
        "npm" => &["npm", "install", "--no-audit", "--no-fund"],
        _ => return Err("outil inconnu".into()),
    };
    let mut cmd = Command::new("cmd.exe");
    cmd.args(["/D", "/C"]).args(args).current_dir(&dir).creation_flags(CREATE_NO_WINDOW).stdin(Stdio::null()).env("NO_COLOR", "1");
    if let Some(path) = tools_path(&p) {
        cmd.env("PATH", path);
    }
    let out = cmd.output().map_err(|e| format!("{} : {e}", args[0]))?;
    if out.status.success() {
        return Ok(());
    }
    Err(format!("{} install : {}", args[0], crate::setup::last_lines(&[out.stderr, out.stdout].concat(), 3)))
}

#[tauri::command(async)]
pub fn project_stop(app: AppHandle, id: String) -> Result<(), String> {
    stop_npm(&app, &find(&app, &id)?);
    Ok(())
}

#[tauri::command(async)]
pub fn project_restart(app: AppHandle, id: String) -> Result<(), String> {
    let p = find(&app, &id)?;
    stop_npm(&app, &p);
    let start = Instant::now();
    while services::is_running(&app, &npm_id(&p)) && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(100));
    }
    start_npm(&app, &p)
}

/// « Lancer le projet » : services nécessaires, script npm (en arrière-plan), URL locale. Renvoie les problèmes rencontrés.
#[tauri::command(async)]
pub fn project_launch(app: AppHandle, id: String) -> Result<Vec<String>, String> {
    let p = find(&app, &id)?;
    let mut problems = Vec::new();
    let config = services::load_config(&app)?;
    let mut ports: Vec<u16> = config.services.iter().filter(|s| p.services.contains(&s.id)).map(|s| s.port).collect();
    for c in &p.containers {
        if let Err(e) = crate::docker::action(c, "start") {
            problems.push(format!("Docker {c} : {e}"));
        }
    }
    problems.extend(crate::supabase::launch(&app, &p));
    let php = php_for(&p);
    for sid in &p.services {
        // Le service PHP (php -S) tourne avec la version du projet
        let is_php = config.services.iter().any(|s| &s.id == sid && s.kind == "php");
        if let Err(e) = services::start(&app, sid, php.as_deref().filter(|_| is_php)) {
            problems.push(format!("{sid} : {e}"));
        }
    }
    if p.npm_script.is_some() || !p.extra_scripts.is_empty() {
        if let Err(e) = start_npm(&app, &p) {
            problems.push(e);
        }
    }
    if let Some(url) = &p.local_url {
        // Attendre que les services et le serveur de l'URL écoutent avant d'ouvrir la page (20 s au plus, 90 s pour
        // Spring Boot : Maven compile avant de démarrer)
        if !ports.is_empty() || p.npm_script.is_some() {
            ports.extend(local_port(url));
            let java = p.npm_script.iter().chain(&p.extra_scripts).any(|s| is_java_script(s));
            let limit = Duration::from_secs(if java { 90 } else { 20 });
            let start = Instant::now();
            while start.elapsed() < limit && ports.iter().any(|&port| services::port_owner(port).is_none()) {
                std::thread::sleep(Duration::from_millis(250));
            }
        }
        if let Err(e) = app.opener().open_url(url, None::<&str>) {
            problems.push(format!("URL : {e}"));
        }
    }
    let mut projects = load(&app)?;
    if let Some(x) = projects.iter_mut().find(|x| x.id == id) {
        x.last_opened = Some(now());
    }
    save(&app, &projects)?;
    Ok(problems)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_per_pc() {
        let json = serde_json::json!([{ "id": "1", "name": "a", "path": r"C:\dev\a", "kind": "node", "editor": null, "services": [],
            "localUrl": null, "profileIds": [], "lastOpened": null }]);
        let mut json = json;
        json[0]["paths"][pc()] = r"D:\code\a".into();
        let mut list: Vec<Project> = serde_json::from_value(json.clone()).unwrap();
        localize(&mut list);
        assert_eq!(list[0].path, r"D:\code\a");
        // Enregistré : le dossier partagé revient dans `path`, celui de ce PC dans `paths`
        localize(&mut list);
        assert_eq!(serde_json::to_value(&list).unwrap()[0]["paths"], json[0]["paths"]);
        assert_eq!(list[0].path, r"C:\dev\a");
    }

    #[test]
    fn spring_boot_run() {
        let dir = std::env::temp_dir().join("ruche-spring-test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("src/main/resources")).unwrap();
        fs::write(dir.join("pom.xml"), "<artifactId>spring-boot-starter-web</artifactId>").unwrap();
        assert_eq!(java_run(&dir), Some(("mvn", "spring-boot:run")));
        fs::write(dir.join("mvnw.cmd"), "").unwrap();
        assert_eq!(npm_scripts(&dir), ["spring-boot:run"]);
        assert_eq!(spring_port(&dir), 8080);
        fs::write(dir.join("src/main/resources/application.yml"), "spring:\n  name: x\nserver:\n  port: ${PORT:8081}\n").unwrap();
        assert_eq!(spring_port(&dir), 8081);
        fs::write(dir.join("src/main/resources/application.properties"), "# x\nserver.port = 9090\n").unwrap();
        assert_eq!(spring_port(&dir), 9090);
        fs::write(dir.join("package.json"), "{}").unwrap();
        assert_eq!(java_run(&dir), None);
        // Front et back dans des sous-dossiers
        let mono = std::env::temp_dir().join("ruche-mono-test");
        let _ = fs::remove_dir_all(&mono);
        fs::create_dir_all(mono.join("client")).unwrap();
        fs::create_dir_all(mono.join("server")).unwrap();
        fs::create_dir_all(mono.join("node_modules/x")).unwrap();
        fs::write(mono.join("client/package.json"), r#"{"scripts":{"dev":"vite","build":"vite build"}}"#).unwrap();
        fs::write(mono.join("server/pom.xml"), "spring-boot").unwrap();
        assert_eq!(detect_kind(&mono), "java");
        let mut scripts = npm_scripts(&mono);
        scripts.sort();
        assert_eq!(scripts, ["client/build", "client/dev", "server/spring-boot:run"]);
        assert_eq!(script_dir(&mono, "client/dev"), (mono.join("client"), "dev".to_string()));
        assert!(valid_script("client/dev") && !valid_script("../x/dev") && !valid_script(".git/dev") && !valid_script("a b/dev"));
        // Port du front d'abord, sinon du back ; JavaFX n'en a pas
        fs::write(mono.join("client/vite.config.js"), "export default { server: { port: 3001 } }").unwrap();
        assert_eq!(web_port(&mono.join("client")), Some((3001, true)));
        assert_eq!(web_port(&mono.join("server")), Some((8080, false)));
        assert_eq!(default_url(&mono, &["server/spring-boot:run".into(), "client/dev".into()]).as_deref(), Some("http://localhost:3001"));
        fs::write(mono.join("server/package.json"), r#"{"scripts":{"dev":"nodemon index.js"}}"#).unwrap();
        fs::write(mono.join("server/index.js"), "const PORT = process.env.PORT || 5000;\napp.listen(PORT);").unwrap();
        fs::remove_file(mono.join("client/package.json")).unwrap();
        fs::write(mono.join("client/pom.xml"), "<artifactId>javafx-maven-plugin</artifactId>").unwrap();
        assert_eq!(java_run(&mono.join("client")), Some(("mvn", "javafx:run")));
        assert_eq!(web_port(&mono.join("client")), None);
        assert_eq!(default_url(&mono, &["client/javafx:run".into(), "server/dev".into()]).as_deref(), Some("http://localhost:5000"));
        // JavaFX est l'interface : le type vient du back Node
        assert!(is_front(&mono.join("client")) && !is_front(&mono.join("server")));
        assert_eq!(detect_kind(&mono), "node");
        let _ = fs::remove_dir_all(&mono);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn contributors_by_email() {
        let log = "\u{1e}Léa\u{1f}lea@x.fr\n\n10\t2\tsrc/a.php\n-\t-\tlogo.png\n\u{1e}Tom\u{1f}tom@x.fr\n\n1\t0\tREADME.md\n\u{1e}lea\u{1f}LEA@x.fr\n\n3\t1\tsrc/a.php\n";
        let c = contributors(log);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0], Contributor { name: "Léa".into(), commits: 2, added: 13, removed: 3, files: 2 });
        assert_eq!(c[1].name, "Tom");
        assert!(contributors("").is_empty());
    }

    #[test]
    fn forget_profile() {
        let mut both = vec!["ecole".to_string(), "perso".to_string()];
        forget(&mut both, "perso", "ecole");
        assert_eq!(both, ["ecole"]);
        let mut only = vec!["perso".to_string()];
        forget(&mut only, "perso", "ecole");
        assert_eq!(only, ["ecole"]);
    }

    /// Dossier sans Git : dépendances, caches et `.env` restent hors du zip ; le zip contient le reste.
    #[test]
    fn deliverable_zip() {
        let dir = std::env::temp_dir().join(format!("ruche-zip-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for f in ["index.php", "src/App.php", ".env", ".env.example", "vendor/a.php", "var/cache/x", "var/data.txt", "node_modules/b.js"] {
            fs::create_dir_all(dir.join(f).parent().unwrap()).unwrap();
            fs::write(dir.join(f), f).unwrap();
        }
        assert_eq!(deliverable_files(&dir), [".env.example", "index.php", "src/App.php", "var/data.txt"]);
        let dest = dir.with_extension("zip");
        write_zip(&dir, "rendu", &dest, Some(&dir.join("index.php"))).unwrap();
        let zip = zip::ZipArchive::new(fs::File::open(&dest).unwrap()).unwrap();
        let mut names: Vec<&str> = zip.file_names().collect();
        names.sort();
        assert_eq!(names, ["rendu/.env.example", "rendu/database.sql", "rendu/index.php", "rendu/src/App.php", "rendu/var/data.txt"]);
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_file(dest);
        assert!(is_secret_env("config/.env.local") && !is_secret_env(".env.dist"));
    }

    #[test]
    fn env_names() {
        assert!(valid_env_name(".env") && valid_env_name(".env.local") && valid_env_name(".env.test_1"));
        assert!(!valid_env_name("env") && !valid_env_name(".env/../x") && !valid_env_name(r".env\x") && !valid_env_name(".env..x") && !valid_env_name("C:.env"));
    }

    #[test]
    fn deps_staleness() {
        let dir = std::env::temp_dir().join(format!("ruche-deps-{}", std::process::id()));
        fs::create_dir_all(dir.join("vendor/composer")).unwrap();
        fs::write(dir.join("composer.lock"), "{}").unwrap();
        assert_eq!(stale_deps(&dir), vec!["composer"]); // jamais installé
        fs::write(dir.join("vendor/composer/installed.json"), "{}").unwrap();
        assert!(stale_deps(&dir).is_empty()); // installé juste après
        fs::write(dir.join("package-lock.json"), "{}").unwrap();
        assert_eq!(stale_deps(&dir), vec!["npm"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ahead_count() {
        assert_eq!(ahead_of("[ahead 12, behind 1]"), 12);
        assert_eq!(ahead_of("[behind 3]"), 0);
        assert_eq!(ahead_of(""), 0);
    }

    #[test]
    fn branch_line() {
        assert_eq!(parse_branch("## main...origin/main [ahead 1]"), ("main".into(), "[ahead 1]".into()));
        assert_eq!(parse_branch("## feature/x"), ("feature/x".into(), String::new()));
        assert_eq!(parse_branch("## No commits yet on main"), ("main".into(), String::new()));
    }

    #[test]
    fn ports_and_scripts() {
        assert_eq!(local_port("http://localhost:5173/"), Some(5173));
        assert_eq!(local_port("http://localhost/site"), Some(80));
        assert_eq!(local_port("https://example.com"), None);
        assert!(valid_script("dev:watch") && !valid_script("dev & calc") && !valid_script(""));
    }

    #[test]
    fn github_remotes() {
        assert_eq!(github_name("https://github.com/noann/ruche.git").as_deref(), Some("noann/ruche"));
        assert_eq!(github_name("git@github.com:noann/my.repo.git").as_deref(), Some("noann/my.repo"));
        assert_eq!(github_name("https://gitlab.com/noann/ruche"), None);
        assert!(valid_repo("a-b/c_d.e") && !valid_repo("a/b/c") && !valid_repo("a/--upload-pack=x") && !valid_repo("a/b c") && !valid_repo("/b"));
    }

    #[test]
    fn log_files_found() {
        let dir = std::env::temp_dir().join(format!("ruche-logs-{}", std::process::id()));
        fs::create_dir_all(dir.join("storage/logs")).unwrap();
        fs::create_dir_all(dir.join("var/log")).unwrap();
        fs::write(dir.join("storage/logs/laravel.log"), "a").unwrap();
        fs::write(dir.join("var/log/dev.log"), "b").unwrap();
        fs::write(dir.join("var/log/notes.txt"), "c").unwrap();
        let mut found = log_files(&dir);
        found.sort();
        assert_eq!(found, ["storage/logs/laravel.log", "var/log/dev.log"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn kinds() {
        let dir = std::env::temp_dir().join(format!("ruche-kind-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("composer.json"), r#"{"require":{"symfony/framework-bundle":"7.*"}}"#).unwrap();
        assert_eq!(detect_kind(&dir), "symfony");
        fs::remove_file(dir.join("composer.json")).unwrap();
        fs::write(dir.join("package.json"), "{}").unwrap();
        assert_eq!(detect_kind(&dir), "node");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Éditeurs réels : `cargo test -- --ignored --nocapture real_editors`
    #[test]
    #[ignore]
    fn real_editors() {
        for (id, ..) in EDITORS {
            println!("{id}: {:?}", editor_exe(id));
        }
        let dir = Path::new(r"C:\wamp64\www\LaTaugeGestion");
        let g = git_info(dir).unwrap();
        println!("git: {} {} {:?} {:?} {:?}", g.branch, g.changes, g.tracking, g.last_commit.map(|c| c.subject), g.remote);
        println!("kind: {} url: {:?}", detect_kind(dir), local_url_for(dir, &detect_kind(dir), 80));
    }
}
