//! Services de développement locaux (§6.11) : Apache, PHP (`php -S`), MySQL, MariaDB, PostgreSQL, MongoDB.
//! Apache, PHP et MySQL sont présents par défaut ; les autres s'ajoutent à la demande.
//!
//! Sécurité (§9) : la configuration `services.json` n'est écrite que par Rust. Les binaires viennent
//! de la détection (XAMPP, Laragon, WAMP, Program Files) ou du sélecteur de fichier natif ; le frontend
//! ne fournit qu'un `id`, un type connu, un port, un booléen, ou un chemin vérifié contre la détection.
//! Les arguments sont construits ici selon le type de service.
//!
//! Chaque service tourne dans un Job Windows : l'arrêt forcé tue aussi ses processus enfants
//! (Apache lance un processus fils qui garde le port).

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::DialogExt;

const MAX_LOG_LINES: usize = 500;
const STOP_TIMEOUT: Duration = Duration::from_secs(10);
/// Conteneur de Redis lancé par Docker Desktop.
const REDIS_CONTAINER: &str = "ruche-redis";

// ---------- Configuration (services.json) ----------

pub(crate) static APP_DATA: OnceLock<PathBuf> = OnceLock::new();

/// Appelé au démarrage : mémorise le dossier de données de l'app.
pub fn init(app: &AppHandle) {
    if let Ok(dir) = app.path().app_data_dir() {
        let _ = APP_DATA.set(dir);
    }
}

/// Services téléchargés par Ruche et leurs données : `%APPDATA%\fr.noann.ruche\services`.
pub(crate) fn ruche_services() -> PathBuf {
    APP_DATA.get().expect("services::init non appelé").join("services")
}

/// Types de services connus : (type, nom, port par défaut).
const KINDS: &[(&str, &str, u16)] = &[
    ("apache", "Apache", 80),
    ("php", "PHP", 8000),
    ("mysql", "MySQL", 3306),
    ("mariadb", "MariaDB", 3307),
    ("postgres", "PostgreSQL", 5432),
    ("mongodb", "MongoDB", 27017),
    ("redis", "Redis", 6379),
];

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ServiceConfig {
    pub id: String,
    /// Un des types de `KINDS`.
    pub kind: String,
    pub name: String,
    pub binary: Option<String>,
    pub port: u16,
    /// Dossier servi par `php -S`, ou dossier de données (PostgreSQL, MongoDB).
    #[serde(alias = "docRoot")]
    pub dir: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    pub services: Vec<ServiceConfig>,
    /// Laisser tourner les services à la fermeture de l'app.
    pub keep_running: bool,
}

fn config_file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("services.json"))
}

pub(crate) fn load_config(app: &AppHandle) -> Result<Config, String> {
    let file = config_file(app)?;
    if let Ok(text) = fs::read_to_string(&file) {
        return serde_json::from_str(&text).map_err(|e| e.to_string());
    }
    let config = Config { services: ["apache", "php", "mysql"].iter().filter_map(|k| new_service(k)).collect(), keep_running: false };
    save_config(app, &config)?;
    Ok(config)
}

fn save_config(app: &AppHandle, config: &Config) -> Result<(), String> {
    let file = config_file(app)?;
    crate::write_json(&file, config)
}

fn update_config(app: &AppHandle, id: &str, f: impl FnOnce(&mut ServiceConfig)) -> Result<Config, String> {
    let mut config = load_config(app)?;
    let svc = config.services.iter_mut().find(|s| s.id == id).ok_or("service inconnu")?;
    f(svc);
    save_config(app, &config)?;
    Ok(config)
}

// ---------- Détection (XAMPP, Laragon, WAMP, installations officielles) ----------

/// `php8.4.10` → [8, 4, 10] : tri par version, pas alphabétique (8.4.10 > 8.4.9).
pub(crate) fn version_key(name: &str) -> Vec<u32> {
    name.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty()).filter_map(|s| s.parse().ok()).collect()
}

/// Chemins qui correspondent au motif sous `base`. Un segment `abc*` = sous-dossier qui commence par `abc`.
/// Renvoie aussi les noms pris par les jokers (la version : `php8.4.10`, `MySQL Server 8.0`…).
pub(crate) fn glob(base: &Path, pattern: &str) -> Vec<(PathBuf, String)> {
    let mut paths = vec![(base.to_path_buf(), String::new())];
    for seg in pattern.split('\\') {
        paths = paths
            .into_iter()
            .flat_map(|(p, v)| match seg.strip_suffix('*') {
                None => vec![(p.join(seg), v)],
                Some(prefix) => fs::read_dir(&p)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .filter(|e| e.file_name().to_string_lossy().to_lowercase().starts_with(&prefix.to_lowercase()))
                    .map(|e| (e.path(), format!("{v} {}", e.file_name().to_string_lossy()).trim().to_string()))
                    .collect(),
            })
            .collect();
    }
    paths.into_iter().filter(|(p, _)| p.is_file()).collect()
}

/// Dossiers servis par Apache : `htdocs` (XAMPP) ou `www` (WAMP, Laragon).
pub(crate) fn web_roots() -> Vec<PathBuf> {
    roots().into_iter().flat_map(|r| [r.join("htdocs"), r.join("www")]).filter(|p| p.is_dir()).collect()
}

fn roots() -> Vec<PathBuf> {
    let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    ["xampp", "laragon", "wamp64", "wamp"].iter().map(|r| PathBuf::from(format!(r"{drive}\{r}"))).filter(|p| p.is_dir()).collect()
}

/// Où chercher : (motifs sous XAMPP / Laragon / WAMP, motifs sous Program Files).
fn patterns(kind: &str) -> (&'static [&'static str], &'static [&'static str]) {
    match kind {
        "apache" => (&[r"apache\bin\httpd.exe", r"bin\apache\*\bin\httpd.exe"], &[]),
        "php" => (&[r"php\php.exe", r"bin\php\*\php.exe"], &[]),
        "mysql" => (&[r"mysql\bin\mysqld.exe", r"bin\mysql\mysql*\bin\mysqld.exe"], &[r"MySQL\MySQL Server*\bin\mysqld.exe"]),
        "mariadb" => (
            &[r"bin\mariadb\*\bin\mariadbd.exe", r"bin\mariadb\*\bin\mysqld.exe", r"bin\mysql\mariadb*\bin\mariadbd.exe", r"bin\mysql\mariadb*\bin\mysqld.exe"],
            &[r"MariaDB*\bin\mariadbd.exe", r"MariaDB*\bin\mysqld.exe"],
        ),
        "postgres" => (&[r"bin\postgresql\*\bin\postgres.exe"], &[r"PostgreSQL\*\bin\postgres.exe"]),
        "mongodb" => (&[r"bin\mongodb\*\bin\mongod.exe"], &[r"MongoDB\Server\*\bin\mongod.exe"]),
        // Pas de version Windows officielle : celle de Laragon, l'ancien portage (Redis) ou Memurai (compatible)
        "redis" => (&[r"bin\redis\*\redis-server.exe"], &[r"Redis\redis-server.exe", r"Memurai\memurai.exe"]),
        _ => (&[], &[]),
    }
}

#[derive(Serialize, Clone)]
pub struct Install {
    /// `php8.4.10 · wamp64`
    label: String,
    pub(crate) binary: String,
    /// Téléchargée par Ruche (dans son dossier).
    downloaded: bool,
}

/// Toutes les installations trouvées pour ce type, de la plus ancienne à la plus récente.
pub(crate) fn installs(kind: &str) -> Vec<Install> {
    let (stack, official) = patterns(kind);
    let owned = |pats: &[&str]| pats.iter().map(|p| p.to_string()).collect::<Vec<_>>();
    let mut bases: Vec<(PathBuf, Vec<String>, String)> = roots()
        .into_iter()
        .map(|r| {
            let name = r.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            (r, owned(stack), name)
        })
        .collect();
    if let Ok(pf) = std::env::var("ProgramFiles") {
        bases.push((pf.into(), owned(official), "Program Files".into()));
    }
    // Versions téléchargées par Ruche : services\<type>\<type><version>\<exe>
    let downloaded = RECIPES.iter().filter(|d| d.kind == kind).map(|d| format!(r"{}\*\{}", d.kind, d.exe)).collect();
    bases.push((ruche_services(), downloaded, "Ruche".into()));
    let mut found: Vec<(Vec<u32>, Install)> = Vec::new();
    for (base, pats, source) in bases {
        for (path, version) in pats.iter().flat_map(|p| glob(&base, p)) {
            // mariadbd.exe et mysqld.exe dans le même dossier : une seule installation
            if found.iter().any(|(_, i)| Path::new(&i.binary).parent() == path.parent()) {
                continue;
            }
            let label = if version.is_empty() { source.clone() } else { format!("{version} · {source}") };
            let downloaded = source == "Ruche";
            found.push((version_key(&version), Install { label, binary: path.to_string_lossy().to_string(), downloaded }));
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    let mut list: Vec<Install> = found.into_iter().map(|(_, i)| i).collect();
    if kind == "redis" {
        // En tête : une installation Windows reste le choix par défaut (`detect` prend la dernière)
        list.splice(0..0, redis_engines());
    }
    list
}

/// Redis sans version Windows : aussi par WSL2 (redis-server installé dans la distribution) ou Docker Desktop.
fn redis_engines() -> Vec<Install> {
    let env = |k: &str, d: &str| PathBuf::from(std::env::var(k).unwrap_or_else(|_| d.into()));
    let wsl = env("SystemRoot", r"C:\Windows").join(r"System32\wsl.exe");
    let docker = env("ProgramFiles", r"C:\Program Files").join(r"Docker\Docker\resources\bin\docker.exe");
    [(wsl, "WSL2"), (docker, "Docker")]
        .into_iter()
        .filter(|(p, _)| p.is_file())
        .map(|(p, label)| Install { label: label.into(), binary: p.to_string_lossy().to_string(), downloaded: false })
        .collect()
}

/// Nom du programme en minuscules : `docker.exe`, `wsl.exe`, `redis-server.exe`…
fn exe_name(binary: &Path) -> String {
    binary.file_name().map(|f| f.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// `C:\Users\x\data` → `/mnt/c/Users/x/data` : dossier Windows vu depuis WSL.
fn wsl_path(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    match s.split_once(":/") {
        Some((d, rest)) if d.len() == 1 => format!("/mnt/{}/{rest}", d.to_ascii_lowercase()),
        _ => s,
    }
}

/// Arrêt propre de Redis (Windows, WSL ou Docker) : SHUTDOWN sur son port, qui enregistre dump.rdb.
fn redis_shutdown(port: u16) -> bool {
    let Ok(mut s) = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_secs(1)) else {
        return false;
    };
    s.write_all(b"SHUTDOWN\r\n").is_ok()
}

fn detect(kind: &str) -> Option<PathBuf> {
    installs(kind).pop().map(|i| PathBuf::from(i.binary))
}

/// Dossier par défaut : `www` / `htdocs` pour PHP, dossier de données existant pour PostgreSQL / MongoDB.
fn default_dir(kind: &str, binary: Option<&Path>) -> Option<PathBuf> {
    // <racine>\bin\<type>\<version>\bin\<exe> : nth(2) = version, nth(5) = racine (Laragon)
    let up = |n: usize| binary.and_then(|b| b.ancestors().nth(n));
    match kind {
        "php" => web_roots().into_iter().next(),
        "postgres" => [up(2).map(|p| p.join("data")), up(5).map(|p| p.join(r"data\postgresql"))]
            .into_iter()
            .flatten()
            .find(|p| p.join("PG_VERSION").is_file()),
        "mongodb" => [up(2).map(|p| p.join("data")), up(5).map(|p| p.join(r"data\mongodb"))].into_iter().flatten().find(|p| p.is_dir()),
        _ => None,
    }
}

/// Premier `Listen` de httpd.conf : `80`, `0.0.0.0:80`, `[::0]:80`.
fn parse_listen(conf: &str) -> Option<u16> {
    conf.lines()
        .map(str::trim)
        .find(|l| l.starts_with("Listen "))
        .and_then(|l| l.rsplit(':').next().unwrap_or(l).trim_start_matches("Listen").trim().parse().ok())
}

fn apache_port(binary: &Path) -> Option<u16> {
    let conf = binary.parent()?.parent()?.join(r"conf\httpd.conf");
    parse_listen(&fs::read_to_string(conf).ok()?)
}

/// Nouveau service de ce type, avec la version la plus récente trouvée.
fn new_service(kind: &str) -> Option<ServiceConfig> {
    let &(kind, name, port) = KINDS.iter().find(|k| k.0 == kind)?;
    let binary = detect(kind);
    let port = if kind == "apache" { binary.as_deref().and_then(apache_port).unwrap_or(port) } else { port };
    let dir = default_dir(kind, binary.as_deref());
    let path = |p: Option<PathBuf>| p.map(|p| p.to_string_lossy().to_string());
    Some(ServiceConfig { id: kind.into(), kind: kind.into(), name: name.into(), binary: path(binary), port, dir: path(dir) })
}

/// Le fichier choisi doit correspondre au type de service.
fn valid_binary_name(kind: &str, file: &str) -> bool {
    let f = file.to_lowercase();
    match kind {
        "apache" => f == "httpd.exe",
        "php" => f == "php.exe",
        "mysql" | "mariadb" => f == "mysqld.exe" || f == "mariadbd.exe",
        "postgres" => f == "postgres.exe",
        "mongodb" => f == "mongod.exe",
        "redis" => ["redis-server.exe", "memurai.exe", "docker.exe", "wsl.exe"].contains(&f.as_str()),
        _ => false,
    }
}

// ---------- Téléchargement (versions officielles, listées en ligne) ----------

/// Ce que Ruche sait installer : programme, fichiers inutiles, et seuls hôtes autorisés pour l'archive.
struct Recipe {
    kind: &'static str,
    /// Programme, relatif au dossier de la version.
    exe: &'static str,
    /// Inutile pour un serveur de dev : pgAdmin, symboles de débogage…
    exclude: &'static [&'static str],
    hosts: &'static [&'static str],
}

const RECIPES: &[Recipe] = &[
    Recipe { kind: "apache", exe: r"bin\httpd.exe", exclude: &[], hosts: &["www.apachelounge.com"] },
    Recipe { kind: "php", exe: "php.exe", exclude: &[], hosts: &["windows.php.net"] },
    Recipe { kind: "mysql", exe: r"bin\mysqld.exe", exclude: &["*.pdb"], hosts: &["cdn.mysql.com"] },
    Recipe { kind: "mariadb", exe: r"bin\mariadbd.exe", exclude: &["*.pdb"], hosts: &["archive.mariadb.org"] },
    Recipe {
        kind: "postgres",
        exe: r"bin\postgres.exe",
        exclude: &["pgsql/pgAdmin 4", "pgsql/StackBuilder", "pgsql/symbols"],
        hosts: &["get.enterprisedb.com"],
    },
    Recipe { kind: "mongodb", exe: r"bin\mongod.exe", exclude: &["*.pdb"], hosts: &["fastdl.mongodb.org"] },
    // Pas un service : versions de Node.js pour les projets (node.rs)
    Recipe { kind: "node", exe: "node.exe", exclude: &[], hosts: &["nodejs.org"] },
];

/// Empreinte de l'archive : donnée par la liste de l'éditeur, ou dans un fichier publié à côté.
#[derive(Clone, Debug)]
enum Hash {
    Known(&'static str, String),
    Url(&'static str, String),
    /// Fichier d'empreintes de plusieurs archives (SHASUMS256.txt) : la ligne qui contient ce nom d'archive.
    Line(&'static str, String, String),
}

#[derive(Serialize, Clone, Debug)]
pub struct Release {
    version: String,
    /// Octets ; 0 si inconnu.
    size: u64,
    host: String,
    /// Précision affichée (« LTS Jod »).
    note: Option<String>,
    #[serde(skip)]
    urls: Vec<String>,
    #[serde(skip)]
    hash: Hash,
}

/// Le numéro de version sert de nom de dossier : chiffres, lettres, points et tirets uniquement.
fn valid_version(v: &str) -> bool {
    !v.is_empty() && v.len() <= 32 && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

fn release(recipe: &Recipe, version: &str, urls: Vec<String>, hash: Hash) -> Option<Release> {
    let host = urls.first()?.strip_prefix("https://")?.split('/').next()?.to_string();
    let allowed = urls.iter().all(|u| u.strip_prefix("https://").and_then(|r| r.split('/').next()).is_some_and(|h| recipe.hosts.contains(&h)));
    (allowed && valid_version(version)).then(|| Release { version: version.into(), size: 0, host, note: None, urls, hash })
}

/// Outils fournis avec Windows (curl, tar, certutil) : chemin complet, pas de recherche dans le PATH.
pub(crate) fn system32(exe: &str) -> PathBuf {
    PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())).join("System32").join(exe)
}

fn run_tool(cmd: &mut Command) -> Result<String, String> {
    win::no_window(cmd);
    let out = cmd.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let msg = if err.trim().is_empty() { String::from_utf8_lossy(&out.stdout) } else { err };
        return Err(msg.trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into())
}

/// User-Agent générique : certains sites refusent les requêtes sans navigateur apparent.
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Ruche";

pub(crate) fn curl() -> Command {
    let mut cmd = Command::new(system32("curl.exe"));
    cmd.args(["-fsSL", "--proto", "=https", "--proto-redir", "=https", "-A", USER_AGENT]);
    cmd
}

fn http_get(url: &str) -> Result<String, String> {
    run_tool(curl().arg(url)).map_err(|e| format!("{url} : {e}"))
}

/// Taille via une requête HEAD (dernière réponse après redirections). None si le fichier n'existe pas.
fn http_size(url: &str) -> Option<u64> {
    let head = run_tool(curl().arg("-I").arg(url)).ok()?;
    head.lines().filter_map(|l| l.split_once(':')).filter(|(k, _)| k.trim().eq_ignore_ascii_case("content-length")).last()?.1.trim().parse().ok()
}

fn json(url: &str) -> Result<serde_json::Value, String> {
    serde_json::from_str(&http_get(url)?).map_err(|e| format!("{url} : {e}"))
}

/// Première suite de `len` caractères hexadécimaux (empreinte dans un fichier .sha256, .md5, .txt, ou sortie de certutil).
fn find_hex(text: &str, len: usize) -> Option<String> {
    let lines = text.lines().map(|l| l.replace(' ', ""));
    let tokens = text.split(|c: char| !c.is_ascii_hexdigit()).map(str::to_string);
    tokens.chain(lines).map(|t| t.trim().to_lowercase()).find(|t| t.len() == len && t.chars().all(|c| c.is_ascii_hexdigit()))
}

fn hash_len(algo: &str) -> usize {
    if algo == "MD5" { 32 } else { 64 }
}

/// `8.4.13` > `8.4.9`, et `26.10.0` > `9.7.4`.
fn newest_first(releases: &mut [Release]) {
    releases.sort_by(|a, b| version_key(&b.version).cmp(&version_key(&a.version)));
}

/// Versions proposées par l'éditeur (la plus récente de chaque branche encore publiée).
pub(crate) fn list_releases(kind: &str) -> Result<Vec<Release>, String> {
    let recipe = RECIPES.iter().find(|r| r.kind == kind).ok_or("pas de téléchargement pour ce service")?;
    let s = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_string();
    let mut out: Vec<Release> = Vec::new();
    match kind {
        "php" => {
            let base = "https://windows.php.net/downloads/releases";
            for v in json(&format!("{base}/releases.json"))?.as_object().into_iter().flat_map(|o| o.values()) {
                let Some(zip) = v.get("nts-vs17-x64").or_else(|| v.get("nts-vs16-x64")).map(|z| &z["zip"]) else { continue };
                let path = s(&zip["path"]);
                let urls = vec![format!("{base}/{path}"), format!("{base}/archives/{path}")];
                out.extend(release(recipe, &s(&v["version"]), urls, Hash::Known("SHA256", s(&zip["sha256"]))));
            }
        }
        "mariadb" => {
            let api = "https://downloads.mariadb.org/rest-api/mariadb";
            let majors: Vec<String> = json(&format!("{api}/"))?["major_releases"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|m| m["release_status"] == "Stable")
                .map(|m| s(&m["release_id"]))
                .take(5)
                .collect();
            let found: Vec<Option<Release>> = std::thread::scope(|scope| {
                let jobs: Vec<_> = majors
                    .iter()
                    .map(|major| {
                        scope.spawn(move || {
                            let latest = json(&format!("{api}/{major}/latest/")).ok()?;
                            let (version, rel) = latest["releases"].as_object()?.iter().next()?;
                            let file = rel["files"].as_array()?.iter().find(|f| s(&f["file_name"]).ends_with("-winx64.zip") && f["os"] == "Windows")?;
                            let name = s(&file["file_name"]);
                            let url = format!("https://archive.mariadb.org/mariadb-{version}/winx64-packages/{name}");
                            release(recipe, version, vec![url], Hash::Known("SHA256", s(&file["checksum"]["sha256sum"])))
                        })
                    })
                    .collect();
                jobs.into_iter().map(|j| j.join().ok().flatten()).collect()
            });
            out.extend(found.into_iter().flatten());
        }
        "mongodb" => {
            let mut series: Vec<String> = Vec::new();
            for v in json("https://downloads.mongodb.org/full.json")?["versions"].as_array().into_iter().flatten() {
                let version = s(&v["version"]);
                let serie = version.splitn(3, '.').take(2).collect::<Vec<_>>().join(".");
                if v["production_release"] != true || version.contains('-') || series.contains(&serie) || series.len() >= 4 {
                    continue;
                }
                let windows = v["downloads"].as_array().into_iter().flatten().find(|d| d["target"] == "windows" && d["edition"] == "base");
                if let Some(d) = windows {
                    series.push(serie);
                    out.extend(release(recipe, &version, vec![s(&d["archive"]["url"])], Hash::Known("SHA256", s(&d["archive"]["sha256"]))));
                }
            }
        }
        "postgres" => {
            for v in json("https://www.postgresql.org/versions.json")?.as_array().into_iter().flatten().filter(|v| v["supported"] == true) {
                let version = format!("{}.{}", s(&v["major"]), s(&v["latestMinor"]));
                let url = format!("https://get.enterprisedb.com/postgresql/postgresql-{version}-1-windows-x64-binaries.zip");
                out.extend(release(recipe, &version, vec![url.clone()], Hash::Url("SHA256", format!("{url}.sha256"))));
            }
        }
        "mysql" => {
            // Pas de liste officielle lisible : tags du dépôt GitHub de MySQL, puis seules les versions présentes sur le CDN
            let mut latest: HashMap<String, String> = HashMap::new();
            // Les tags « mysql-cluster-* » passent avant dans la liste paginée : on interroge par préfixe (8.x, 9.x, 2x.x, 3x.x)
            for prefix in ["8", "9", "2", "3"] {
                let refs = json(&format!("https://api.github.com/repos/mysql/mysql-server/git/matching-refs/tags/mysql-{prefix}"))?;
                for name in refs.as_array().into_iter().flatten().map(|t| s(&t["ref"])) {
                    let Some(version) = name.strip_prefix("refs/tags/mysql-") else { continue };
                    let key = version_key(version);
                    if key.len() != 3 || !version.chars().all(|c| c.is_ascii_digit() || c == '.') || key[0] < 8 {
                        continue;
                    }
                    let serie = format!("{}.{}", key[0], key[1]);
                    if latest.get(&serie).is_none_or(|v| version_key(v) < key) {
                        latest.insert(serie, version.to_string());
                    }
                }
            }
            // Garde la dernière Innovation et les séries LTS. ponytail: une LTS se reconnaît à ses nombreux correctifs
            // (8.4.13, 9.7.4) ; une Innovation dépassée s'arrête à x.y.0 ou x.y.1.
            let newest = latest.values().map(|v| version_key(v)).max().unwrap_or_default();
            latest.retain(|_, v| {
                let key = version_key(v);
                key == newest || key[2] >= 3
            });
            for (serie, version) in latest {
                let url = format!("https://cdn.mysql.com/Downloads/MySQL-{serie}/mysql-{version}-winx64.zip");
                out.extend(release(recipe, &version, vec![url.clone()], Hash::Url("MD5", format!("{url}.md5"))));
            }
        }
        "apache" => {
            let site = "https://www.apachelounge.com";
            let page = http_get(&format!("{site}/download/"))?;
            for part in page.split('"').filter(|p| p.starts_with("/download/") && p.contains("/binaries/httpd-") && p.contains("-Win64-VS") && p.ends_with(".zip")) {
                let version = part.rsplit('/').next().unwrap_or_default().trim_start_matches("httpd-").split('-').next().unwrap_or_default();
                let url = format!("{site}{part}");
                if !out.iter().any(|r| r.version == version) {
                    out.extend(release(recipe, version, vec![url.clone()], Hash::Url("SHA256", format!("{url}.txt"))));
                }
            }
        }
        "node" => {
            // La plus récente de chaque version majeure (14 et plus)
            let mut majors = Vec::new();
            for (version, lts) in node_index()? {
                let major = version_key(&version).first().copied().unwrap_or(0);
                if major >= 14 && !majors.contains(&major) {
                    majors.push(major);
                    out.extend(node_release(&version, lts));
                }
            }
        }
        _ => {}
    }
    // Taille (et existence) de chaque archive, en parallèle ; celles qui n'existent pas sont retirées
    let sizes: Vec<Option<u64>> = std::thread::scope(|scope| {
        let jobs: Vec<_> = out.iter().map(|r| scope.spawn(|| r.urls.iter().find_map(|u| http_size(u)))).collect();
        jobs.into_iter().map(|j| j.join().ok().flatten()).collect()
    });
    let mut out: Vec<Release> = out.into_iter().zip(sizes).filter_map(|(r, size)| size.map(|size| Release { size, ..r })).collect();
    newest_first(&mut out);
    if out.is_empty() {
        return Err("aucune version disponible pour Windows".into());
    }
    Ok(out)
}

/// Versions de Node.js publiées pour Windows x64, sans les préversions, les plus récentes d'abord :
/// (version sans `v`, nom LTS).
pub(crate) fn node_index() -> Result<Vec<(String, Option<String>)>, String> {
    let mut out: Vec<(String, Option<String>)> = json("https://nodejs.org/dist/index.json")?
        .as_array()
        .into_iter()
        .flatten()
        .filter(|v| v["files"].as_array().is_some_and(|f| f.iter().any(|x| x == "win-x64-zip")))
        .filter_map(|v| {
            let version = v["version"].as_str()?.trim_start_matches('v').to_string();
            (!version.contains('-')).then(|| (version, v["lts"].as_str().map(String::from)))
        })
        .collect();
    out.sort_by(|a, b| version_key(&b.0).cmp(&version_key(&a.0)));
    Ok(out)
}

fn node_release(version: &str, lts: Option<String>) -> Option<Release> {
    let recipe = RECIPES.iter().find(|r| r.kind == "node")?;
    let dist = format!("https://nodejs.org/dist/v{version}");
    let name = format!("node-v{version}-win-x64.zip");
    let mut rel = release(recipe, version, vec![format!("{dist}/{name}")], Hash::Line("SHA256", format!("{dist}/SHASUMS256.txt"), name))?;
    rel.note = lts.map(|n| format!("LTS {n}"));
    Some(rel)
}

/// Télécharge Node.js `version` (vérifiée dans la liste officielle) dans `services/node/node<version>`.
pub(crate) fn download_node(app: &AppHandle, version: &str) -> Result<PathBuf, String> {
    let (version, lts) = node_index()?.into_iter().find(|(v, _)| v == version).ok_or("version de Node.js introuvable")?;
    let mut rel = node_release(&version, lts).ok_or("version invalide")?;
    rel.size = rel.urls.iter().find_map(|u| http_size(u)).unwrap_or(0);
    let recipe = RECIPES.iter().find(|r| r.kind == "node").ok_or("recette absente")?;
    guarded(app, "node", |cancel| download(app, recipe, &rel, cancel))
}

/// Un seul téléchargement par type à la fois, annulable par `service_download_cancel`.
fn guarded<T>(app: &AppHandle, kind: &str, f: impl FnOnce(&AtomicBool) -> Result<T, String>) -> Result<T, String> {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let state = app.state::<Services>();
        let mut downloading = state.downloading.lock().unwrap();
        if downloading.contains_key(kind) {
            return Err("téléchargement déjà en cours".into());
        }
        downloading.insert(kind.to_string(), cancel.clone());
    }
    let result = f(&cancel);
    app.state::<Services>().downloading.lock().unwrap().remove(kind);
    result
}

/// Versions téléchargeables, gardées pour la session (le téléchargement ne fait confiance qu'à cette liste).
#[tauri::command(async)]
pub fn service_releases(app: AppHandle, kind: String) -> Result<Vec<Release>, String> {
    let releases = list_releases(&kind).map_err(|e| format!("Liste des versions indisponible : {e}"))?;
    app.state::<Services>().releases.lock().unwrap().insert(kind, releases.clone());
    Ok(releases)
}

/// `curl` vers `zip`, URL après URL. Le drapeau `cancel` tue curl et supprime le fichier partiel.
fn fetch(urls: &[String], zip: &Path, cancel: &AtomicBool, progress: impl Fn(u64)) -> Result<(), String> {
    let mut last = String::new();
    for url in urls {
        let mut cmd = curl();
        cmd.args(["--retry", "2", "-o"]).arg(zip).arg(url);
        cmd.stdout(Stdio::null()).stderr(Stdio::piped());
        win::no_window(&mut cmd);
        let mut child = cmd.spawn().map_err(|e| e.to_string())?;
        let status = loop {
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                let _ = child.wait();
                let _ = fs::remove_file(zip);
                return Err("Téléchargement annulé".into());
            }
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                break status;
            }
            progress(fs::metadata(zip).map(|m| m.len()).unwrap_or(0));
            std::thread::sleep(Duration::from_millis(300));
        };
        if status.success() {
            return Ok(());
        }
        last.clear();
        if let Some(mut e) = child.stderr.take() {
            let _ = e.read_to_string(&mut last);
        }
        let _ = fs::remove_file(zip);
    }
    Err(format!("Téléchargement impossible : {}", last.trim()))
}

/// Chemin pour les fichiers de config (MySQL, Apache) : barres obliques, comme ils l'attendent.
fn slash(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// Préparation après extraction : données des bases, configuration.
fn prepare(app: &AppHandle, kind: &str, target: &Path) -> Result<(), String> {
    let data = target.join("data");
    match kind {
        "postgres" => {
            // Utilisateur postgres sans mot de passe, connexions locales uniquement (listen_addresses = localhost)
            log(app, kind, "» Création des données (initdb, utilisateur postgres)".into());
            run_tool(Command::new(target.join(r"bin\initdb.exe")).arg("-D").arg(&data).args(["-U", "postgres", "-A", "trust", "-E", "UTF8", "--no-locale"]))
                .map_err(|e| format!("initdb a échoué : {e}"))?;
        }
        "mysql" | "mariadb" => {
            // Utilisateur root sans mot de passe, comme WAMP / XAMPP
            log(app, kind, "» Création des données (utilisateur root sans mot de passe)".into());
            let init = if kind == "mysql" {
                run_tool(Command::new(target.join(r"bin\mysqld.exe")).arg("--initialize-insecure").arg(format!("--basedir={}", target.display())).arg(format!("--datadir={}", data.display())))
            } else {
                run_tool(Command::new(target.join(r"bin\mariadb-install-db.exe")).arg(format!("--datadir={}", data.display())))
            };
            init.map_err(|e| format!("Création des données impossible : {e}"))?;
            // Lu par `command_for` (--defaults-file) : dossier de la version, à côté de bin
            let ini = format!("[mysqld]\nbasedir=\"{}\"\ndatadir=\"{}\"\n", slash(target), slash(&data));
            fs::write(target.join("my.ini"), ini).map_err(|e| e.to_string())?;
        }
        "apache" => {
            // httpd.conf d'Apache Lounge : Define SRVROOT "c:/Apache24"
            let conf = target.join(r"conf\httpd.conf");
            let text = fs::read_to_string(&conf).map_err(|e| e.to_string())?;
            let text = text
                .lines()
                .map(|l| if l.trim_start().starts_with("Define SRVROOT") { format!("Define SRVROOT \"{}\"", slash(target)) } else { l.to_string() })
                .collect::<Vec<_>>()
                .join("\r\n");
            fs::write(&conf, text).map_err(|e| e.to_string())?;
        }
        "php" => {
            let _ = fs::copy(target.join("php.ini-development"), target.join("php.ini"));
        }
        _ => {}
    }
    Ok(())
}

/// Télécharge, vérifie, extrait dans `services\<type>\<type><version>` et renvoie le chemin du programme.
fn download(app: &AppHandle, recipe: &Recipe, rel: &Release, cancel: &AtomicBool) -> Result<PathBuf, String> {
    let kind = recipe.kind;
    let root = ruche_services().join(kind);
    let target = root.join(format!("{kind}{}", rel.version));
    let binary = target.join(recipe.exe);
    if binary.is_file() {
        return Ok(binary);
    }
    fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let zip = root.join("download.zip");
    let progress = |received: u64| {
        let _ = app.emit_to("main", "service-download", json!({ "kind": kind, "received": received, "total": rel.size }));
    };
    log(app, kind, format!("» Téléchargement de {} ({} Mo) depuis {}", rel.version, rel.size / 1_048_576, rel.urls[0]));
    fetch(&rel.urls, &zip, cancel, progress)?;
    progress(rel.size);

    let (algo, expected) = match &rel.hash {
        Hash::Known(algo, hex) => (*algo, hex.to_lowercase()),
        Hash::Url(algo, url) => (*algo, http_get(url).ok().and_then(|t| find_hex(&t, hash_len(algo))).ok_or("empreinte officielle introuvable")?),
        Hash::Line(algo, url, name) => {
            let text = http_get(url).unwrap_or_default();
            let line = text.lines().find(|l| l.contains(name.as_str())).unwrap_or_default();
            (*algo, find_hex(line, hash_len(algo)).ok_or("empreinte officielle introuvable")?)
        }
    };
    log(app, kind, format!("» Vérification de l'empreinte {algo}"));
    let out = run_tool(Command::new(system32("certutil.exe")).arg("-hashfile").arg(&zip).arg(algo))?;
    if expected.len() != hash_len(algo) || find_hex(&out, hash_len(algo)) != Some(expected) {
        let _ = fs::remove_file(&zip);
        return Err("Archive corrompue (empreinte différente) : installation annulée".into());
    }

    log(app, kind, "» Extraction".into());
    let tmp = root.join("extract");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let mut tar = Command::new(system32("tar.exe"));
    tar.arg("-xf").arg(&zip).arg("-C").arg(&tmp);
    for pattern in recipe.exclude {
        tar.arg("--exclude").arg(pattern);
    }
    let extracted = run_tool(&mut tar);
    let _ = fs::remove_file(&zip);
    extracted.map_err(|e| format!("Extraction impossible : {e}"))?;
    // Contenu à la racine (PHP) ou dans un sous-dossier (pgsql, Apache24, mongodb-win32-…)
    let top = if tmp.join(recipe.exe).is_file() {
        tmp.clone()
    } else {
        fs::read_dir(&tmp)
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|e| e.path())
            .find(|p| p.join(recipe.exe).is_file())
            .ok_or(format!("{} absent de l'archive", recipe.exe))?
    };
    let _ = fs::remove_dir_all(&target);
    fs::rename(&top, &target).map_err(|e| e.to_string())?;
    let _ = fs::remove_dir_all(&tmp);

    if let Err(e) = prepare(app, kind, &target) {
        // Installation à moitié faite : on repart de zéro la prochaine fois
        let _ = fs::remove_dir_all(&target);
        return Err(e);
    }
    log(app, kind, format!("» Installé dans {}", target.display()));
    Ok(binary)
}

/// Annule le téléchargement en cours (le fichier partiel est supprimé).
#[tauri::command]
pub fn service_download_cancel(app: AppHandle, kind: String) {
    if let Some(flag) = app.state::<Services>().downloading.lock().unwrap().get(&kind) {
        flag.store(true, Ordering::Relaxed);
    }
}

/// Téléchargement de la version choisie (prise dans la liste officielle, jamais une URL du frontend).
/// Le service est ajouté s'il n'existe pas, puis passe sur cette version.
#[tauri::command(async)]
pub fn service_download(app: AppHandle, kind: String, version: String) -> Result<Config, String> {
    let recipe = RECIPES.iter().find(|r| r.kind == kind && KINDS.iter().any(|k| k.0 == kind)).ok_or("pas de téléchargement pour ce service")?;
    let cached = app.state::<Services>().releases.lock().unwrap().get(&kind).and_then(|l| l.iter().find(|r| r.version == version).cloned());
    let rel = match cached {
        Some(r) => r,
        None => list_releases(&kind)?.into_iter().find(|r| r.version == version).ok_or("version introuvable")?,
    };
    let result = guarded(&app, &kind, |cancel| download(&app, recipe, &rel, cancel));
    let binary = result.inspect_err(|e| log(&app, &kind, format!("» {e}")))?;
    let mut config = load_config(&app)?;
    if !config.services.iter().any(|s| s.id == kind) {
        config.services.push(new_service(&kind).ok_or("type de service inconnu")?);
        save_config(&app, &config)?;
    }
    let config = set_binary(&app, &kind, &binary)?;
    emit_status(&app);
    Ok(config)
}

// ---------- État des processus ----------

#[derive(Serialize, Clone)]
pub struct Status {
    id: String,
    /// `running`, `stopped` ou `error`.
    state: String,
    pid: Option<u32>,
    message: Option<String>,
}

struct Running {
    pid: u32,
    job: win::Job,
    stopping: bool,
}

#[derive(Default)]
pub struct Services {
    running: Mutex<HashMap<String, Running>>,
    errors: Mutex<HashMap<String, String>>,
    logs: Mutex<HashMap<String, VecDeque<String>>>,
    /// Téléchargements en cours, avec leur drapeau d'annulation.
    downloading: Mutex<HashMap<String, Arc<AtomicBool>>>,
    /// Dernière liste de versions téléchargeables, par type.
    releases: Mutex<HashMap<String, Vec<Release>>>,
}

fn statuses(app: &AppHandle) -> Vec<Status> {
    let state = app.state::<Services>();
    let running = state.running.lock().unwrap();
    let errors = state.errors.lock().unwrap();
    load_config(app)
        .map(|c| c.services)
        .unwrap_or_default()
        .into_iter()
        .map(|s| match (running.get(&s.id), errors.get(&s.id)) {
            (Some(r), _) => Status { id: s.id, state: "running".into(), pid: Some(r.pid), message: None },
            (None, Some(e)) => Status { id: s.id, state: "error".into(), pid: None, message: Some(e.clone()) },
            (None, None) => Status { id: s.id, state: "stopped".into(), pid: None, message: None },
        })
        .chain(running.iter().filter(|(id, _)| id.starts_with("project:")).map(|(id, r)| Status { id: id.clone(), state: "running".into(), pid: Some(r.pid), message: None }))
        .chain(
            errors
                .iter()
                .filter(|(id, _)| id.starts_with("project:") && !running.contains_key(*id))
                .map(|(id, e)| Status { id: id.clone(), state: "error".into(), pid: None, message: Some(e.clone()) }),
        )
        .collect()
}

/// Processus suivis en cours : (id, pid).
pub(crate) fn running_pids(app: &AppHandle) -> Vec<(String, u32)> {
    app.state::<Services>().running.lock().unwrap().iter().map(|(id, r)| (id.clone(), r.pid)).collect()
}

/// Ids des processus suivis en cours.
pub(crate) fn running_ids(app: &AppHandle) -> Vec<String> {
    app.state::<Services>().running.lock().unwrap().keys().cloned().collect()
}

/// Ce processus suivi tourne-t-il ?
pub(crate) fn is_running(app: &AppHandle, id: &str) -> bool {
    app.state::<Services>().running.lock().unwrap().contains_key(id)
}

fn emit_status(app: &AppHandle) {
    let _ = app.emit_to("main", "service-status", statuses(app));
    crate::system::refresh_tray(app); // menu de la zone de notification : démarrer / arrêter
}

pub(crate) fn log(app: &AppHandle, id: &str, line: String) {
    {
        let state = app.state::<Services>();
        let mut logs = state.logs.lock().unwrap();
        let buf = logs.entry(id.to_string()).or_default();
        if buf.len() >= MAX_LOG_LINES {
            buf.pop_front();
        }
        buf.push_back(line.clone());
    }
    let _ = app.emit_to("main", "service-log", json!({ "id": id, "line": line }));
}

/// Notification pour le centre de notifications (bus §6.16).
pub(crate) fn notify(app: &AppHandle, title: String, body: String, level: &str, action: serde_json::Value) {
    let _ = app.emit_to(
        "main",
        "notification",
        json!({ "module": action["module"], "title": title, "body": body, "level": level, "action": action }),
    );
}

/// Retire les codes de couleur du terminal (`\x1b[32m`…).
pub(crate) fn strip_ansi(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            // Séquence CSI : ESC [ … lettre
            if chars.next() == Some('[') {
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn pipe_logs(app: &AppHandle, id: &str, stream: impl Read + Send + 'static) {
    let (app, id) = (app.clone(), id.to_string());
    std::thread::spawn(move || {
        for line in BufReader::new(stream).lines().map_while(Result::ok) {
            log(&app, &id, strip_ansi(&line));
        }
    });
}

// ---------- Ports ----------

#[derive(Serialize, Clone)]
pub struct ProcessInfo {
    pub(crate) pid: u32,
    pub(crate) name: String,
}

/// Qui écoute sur ce port (TCP, IPv4 puis IPv6).
#[tauri::command]
pub fn port_owner(port: u16) -> Option<ProcessInfo> {
    let pid = win::listening_pid(port)?;
    Some(ProcessInfo { pid, name: win::process_name(pid) })
}

/// Processus suivis : pid → id (service, `project:<id>`…).
fn running_by_pid(app: &AppHandle) -> HashMap<u32, String> {
    app.state::<Services>().running.lock().unwrap().iter().map(|(id, r)| (r.pid, id.clone())).collect()
}

/// pid → pid du parent, pour tous les processus.
fn parents() -> HashMap<u32, u32> {
    win::processes().into_iter().map(|(pid, parent, _)| (pid, parent)).collect()
}

/// Processus suivi dont `pid` est lui-même ou un descendant : `node` qui écoute pour `cmd /C npm run dev`.
// ponytail: pid parent réutilisable par Windows après la mort du parent ; heure de création à comparer si un faux « Ruche » apparaît
fn tracked_owner(pid: u32, running: &HashMap<u32, String>, parents: &HashMap<u32, u32>) -> Option<String> {
    let mut p = pid;
    for _ in 0..16 {
        if let Some(id) = running.get(&p) {
            return Some(id.clone());
        }
        p = *parents.get(&p).filter(|&&x| x != 0 && x != p)?;
    }
    None
}

/// Arrête le processus qui occupe un port (et son arbre : parent httpd, fils…).
/// Le pid doit être celui que l'interface a affiché : s'il a changé entre-temps, on refuse.
#[tauri::command(async)]
pub fn kill_port_owner(app: AppHandle, port: u16, pid: u32) -> Result<(), String> {
    if win::listening_pid(port) != Some(pid) {
        return Err(format!("Le port {port} n'est plus occupé par le PID {pid}"));
    }
    if pid <= 4 {
        return Err("Port tenu par Windows (http.sys / IIS) : arrête le service IIS ou « Service de publication World Wide Web » dans services.msc".into());
    }
    if pid == std::process::id() || tracked_owner(pid, &running_by_pid(&app), &parents()).is_some() {
        return Err("Ce processus est un service lancé par Ruche : arrête-le avec son bouton".into());
    }
    let result = win::kill_tree(pid);
    emit_status(&app);
    result
}

#[derive(Serialize)]
pub struct PortEntry {
    port: u16,
    /// Adresses locales : 0.0.0.0 / [::] = tout le réseau, 127.0.0.1 / [::1] = ce PC seulement.
    addresses: Vec<String>,
    pid: u32,
    name: String,
    /// Service lancé par Ruche (à arrêter avec son bouton), sinon None.
    ruche: Option<String>,
}

/// Ports utilisés (§11.3) : qui écoute sur quel port, un élément par (port, processus).
#[tauri::command(async)]
pub fn ports_list(app: AppHandle) -> Vec<PortEntry> {
    let running = running_by_pid(&app);
    let parents = parents();
    let mut names: HashMap<u32, String> = HashMap::new();
    let mut out: Vec<PortEntry> = Vec::new();
    for (port, address, pid) in win::listeners() {
        if let Some(e) = out.iter_mut().find(|e| e.port == port && e.pid == pid) {
            if !e.addresses.contains(&address) {
                e.addresses.push(address);
            }
            continue;
        }
        let name = names.entry(pid).or_insert_with(|| win::process_name(pid)).clone();
        out.push(PortEntry { port, addresses: vec![address], pid, name, ruche: tracked_owner(pid, &running, &parents) });
    }
    out.sort_by_key(|e| (e.port, e.pid));
    out
}

// ---------- Commandes ----------

#[tauri::command(async)]
pub fn services_config(app: AppHandle) -> Result<Config, String> {
    load_config(&app)
}

/// Relance la détection pour les chemins manquants (garde ceux déjà choisis).
#[tauri::command(async)]
pub fn services_detect(app: AppHandle) -> Result<Config, String> {
    let mut config = load_config(&app)?;
    for s in &mut config.services {
        let Some(d) = new_service(&s.kind) else { continue };
        if s.binary.as_deref().is_none_or(|b| !Path::new(b).is_file()) {
            s.binary = d.binary;
            if s.kind == "apache" {
                s.port = s.binary.as_deref().map(Path::new).and_then(apache_port).unwrap_or(s.port);
            }
        }
        if s.dir.is_none() {
            s.dir = d.dir;
        }
    }
    save_config(&app, &config)?;
    emit_status(&app);
    Ok(config)
}

#[tauri::command(async)]
pub fn service_pick_binary(app: AppHandle, id: String) -> Result<Config, String> {
    let kind = load_config(&app)?.services.into_iter().find(|s| s.id == id).ok_or("service inconnu")?.kind;
    let Some(picked) = app.dialog().file().set_title("Choisir le programme du service").add_filter("Programmes", &["exe"]).blocking_pick_file() else {
        return load_config(&app);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    let file = path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
    if !valid_binary_name(&kind, &file) {
        return Err(format!("{file} ne correspond pas à ce service"));
    }
    set_binary(&app, &id, &path)
}

fn set_binary(app: &AppHandle, id: &str, path: &Path) -> Result<Config, String> {
    update_config(app, id, |s| {
        if s.kind == "apache" {
            s.port = apache_port(path).unwrap_or(s.port);
        }
        // Données PostgreSQL / MongoDB : celles de la nouvelle version si le dossier n'a pas été choisi
        if s.dir.is_none() {
            s.dir = default_dir(&s.kind, Some(path)).map(|p| p.to_string_lossy().to_string());
        }
        s.binary = Some(path.to_string_lossy().to_string());
    })
}

/// Versions installées pour ce type de service.
#[tauri::command(async)]
pub fn service_installs(kind: String) -> Vec<Install> {
    installs(&kind)
}

/// Change de version : le chemin doit être une des installations détectées.
#[tauri::command(async)]
pub fn service_set_binary(app: AppHandle, id: String, binary: String) -> Result<Config, String> {
    let kind = load_config(&app)?.services.into_iter().find(|s| s.id == id).ok_or("service inconnu")?.kind;
    if !installs(&kind).iter().any(|i| i.binary == binary) {
        return Err("version introuvable".into());
    }
    set_binary(&app, &id, Path::new(&binary))
}

#[tauri::command(async)]
pub fn service_pick_dir(app: AppHandle, id: String) -> Result<Config, String> {
    let kind = load_config(&app)?.services.into_iter().find(|s| s.id == id).ok_or("service inconnu")?.kind;
    let title = if kind == "php" { "Dossier servi par PHP" } else { "Dossier de données" };
    let Some(picked) = app.dialog().file().set_title(title).blocking_pick_folder() else {
        return load_config(&app);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    update_config(&app, &id, |s| s.dir = Some(path.to_string_lossy().to_string()))
}

/// Ajoute un service optionnel (MariaDB, PostgreSQL, MongoDB…) : un seul par type.
#[tauri::command(async)]
pub fn service_add(app: AppHandle, kind: String) -> Result<Config, String> {
    let mut config = load_config(&app)?;
    if config.services.iter().any(|s| s.id == kind) {
        return Err("service déjà ajouté".into());
    }
    config.services.push(new_service(&kind).ok_or("type de service inconnu")?);
    save_config(&app, &config)?;
    emit_status(&app);
    Ok(config)
}

/// Retire un service de Ruche (l'arrête d'abord) et supprime ce que Ruche a téléchargé pour lui
/// (`services\<type>`, données comprises). Les installations WAMP / XAMPP… ne sont jamais touchées.
#[tauri::command(async)]
pub fn service_remove(app: AppHandle, id: String) -> Result<Config, String> {
    service_download_cancel(app.clone(), id.clone());
    let start = Instant::now();
    while app.state::<Services>().downloading.lock().unwrap().contains_key(&id) && start.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(100));
    }
    stop(&app, &id);
    let start = Instant::now();
    while app.state::<Services>().running.lock().unwrap().contains_key(&id) && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(100));
    }
    // Seuls les types connus ont un dossier : jamais de chemin construit à partir d'un id quelconque
    if KINDS.iter().any(|k| k.0 == id) {
        let dir = ruche_services().join(&id);
        if dir.exists() {
            fs::remove_dir_all(&dir).map_err(|e| format!("Suppression de {} impossible : {e}", dir.display()))?;
        }
    }
    let mut config = load_config(&app)?;
    config.services.retain(|s| s.id != id);
    save_config(&app, &config)?;
    let state = app.state::<Services>();
    state.errors.lock().unwrap().remove(&id);
    state.logs.lock().unwrap().remove(&id);
    emit_status(&app);
    Ok(config)
}

/// Le port d'Apache est celui de httpd.conf : non modifiable ici.
#[tauri::command(async)]
pub fn service_set_port(app: AppHandle, id: String, port: u16) -> Result<Config, String> {
    if port == 0 {
        return Err("port invalide".into());
    }
    update_config(&app, &id, |s| {
        if s.kind != "apache" {
            s.port = port;
        }
    })
}

#[tauri::command(async)]
pub fn services_set_keep_running(app: AppHandle, keep: bool) -> Result<Config, String> {
    let mut config = load_config(&app)?;
    config.keep_running = keep;
    save_config(&app, &config)?;
    for r in app.state::<Services>().running.lock().unwrap().values() {
        r.job.set_kill_on_close(!keep);
    }
    Ok(config)
}

#[tauri::command]
pub fn service_status(app: AppHandle) -> Vec<Status> {
    statuses(&app)
}

#[tauri::command]
pub fn service_logs(app: AppHandle, id: String) -> Vec<String> {
    app.state::<Services>().logs.lock().unwrap().get(&id).map(|l| l.iter().cloned().collect()).unwrap_or_default()
}

/// Arguments construits selon le type : jamais de chaîne venue du frontend.
fn command_for(svc: &ServiceConfig, binary: &Path) -> Result<Command, String> {
    let dir = binary.parent().ok_or("chemin invalide")?;
    let mut cmd = Command::new(binary);
    match svc.kind.as_str() {
        // httpd.conf de XAMPP / WAMP : ServerRoot absolu, on lance depuis la racine d'Apache
        "apache" => {
            cmd.current_dir(dir.parent().unwrap_or(dir));
        }
        "mysql" | "mariadb" => {
            // --defaults-file doit être le premier argument
            if let Some(ini) = [dir.join("my.ini"), dir.parent().unwrap_or(dir).join("my.ini")].into_iter().find(|p| p.is_file()) {
                cmd.arg(format!("--defaults-file={}", ini.display()));
            }
            cmd.arg("--console").arg(format!("--port={}", svc.port)).current_dir(dir);
        }
        "php" => {
            let root = svc.dir.as_deref().ok_or("choisis le dossier servi par PHP dans les paramètres")?;
            cmd.arg("-S").arg(format!("127.0.0.1:{}", svc.port)).arg("-t").arg(root).current_dir(root);
        }
        "postgres" => {
            let data = svc.dir.as_deref().ok_or("choisis le dossier de données PostgreSQL dans les paramètres")?;
            if !Path::new(data).join("PG_VERSION").is_file() {
                return Err(format!("{data} n'est pas un dossier de données PostgreSQL (à créer avec initdb)"));
            }
            cmd.arg("-D").arg(data).arg("-p").arg(svc.port.to_string()).current_dir(dir);
        }
        "mongodb" => {
            // Sans dossier choisi : données dans le dossier de Ruche
            let data = svc.dir.as_deref().map(PathBuf::from).unwrap_or_else(|| ruche_services().join(r"mongodb\data"));
            fs::create_dir_all(&data).map_err(|e| e.to_string())?;
            cmd.arg("--dbpath").arg(&data).arg("--port").arg(svc.port.to_string()).arg("--bind_ip").arg("127.0.0.1").current_dir(dir);
        }
        "redis" => {
            // Instantané dump.rdb dans le dossier choisi, sinon dans celui de Ruche ; écoute en local seulement
            let data = svc.dir.as_deref().map(PathBuf::from).unwrap_or_else(|| ruche_services().join(r"redis\data"));
            fs::create_dir_all(&data).map_err(|e| e.to_string())?;
            match exe_name(binary).as_str() {
                // Image officielle (téléchargée au premier démarrage), port publié en local seulement
                "docker.exe" => {
                    cmd.args(["run", "--rm", "--name", REDIS_CONTAINER, "-p"])
                        .arg(format!("127.0.0.1:{}:6379", svc.port))
                        .arg("-v")
                        .arg(format!("{}:/data", data.display()))
                        .arg("redis:7-alpine");
                }
                // redis-server de la distribution WSL par défaut ; Windows le joint par localhost
                "wsl.exe" => {
                    cmd.args(["-e", "redis-server", "--port"]).arg(svc.port.to_string()).args(["--bind", "127.0.0.1", "--dir"]).arg(wsl_path(&data));
                }
                _ => {
                    cmd.arg("--port").arg(svc.port.to_string()).arg("--bind").arg("127.0.0.1").arg("--dir").arg(&data);
                }
            }
            cmd.current_dir(dir);
        }
        _ => return Err("type de service inconnu".into()),
    }
    Ok(cmd)
}

#[tauri::command(async)]
pub fn service_start(app: AppHandle, id: String) -> Result<(), String> {
    start(&app, &id, None)
}

/// Démarre un service ; `binary` remplace le programme configuré (version de PHP d'un projet,
/// toujours une des installations détectées).
pub(crate) fn start(app: &AppHandle, id: &str, binary: Option<&Path>) -> Result<(), String> {
    let (app, id) = (app.clone(), id.to_string());
    let svc = load_config(&app)?.services.into_iter().find(|s| s.id == id).ok_or("service inconnu")?;
    if app.state::<Services>().running.lock().unwrap().contains_key(&id) {
        return Ok(());
    }
    let binary = match binary {
        Some(b) => b.to_path_buf(),
        None => PathBuf::from(svc.binary.as_deref().ok_or("chemin du programme non configuré")?),
    };
    if !binary.is_file() {
        return Err(format!("{} introuvable", binary.display()));
    }
    if svc.kind == "redis" && exe_name(&binary) == "docker.exe" {
        if !Path::new(crate::docker::PIPE).exists() {
            return Err("Docker Desktop n'est pas lancé".into());
        }
        // Conteneur resté d'une session interrompue (plantage, rebuild en dev) : il garderait le port.
        // shortcut: retiré sans SHUTDOWN (perd ce qui a changé depuis son dernier dump.rdb), rare
        let mut rm = Command::new(&binary);
        rm.args(["rm", "-f", REDIS_CONTAINER]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        win::no_window(&mut rm);
        let _ = rm.status();
    }
    if let Some(owner) = port_owner(svc.port) {
        let msg = format!("Port {} déjà utilisé par {} (PID {})", svc.port, owner.name, owner.pid);
        notify(&app, format!("{} : conflit de port", svc.name), msg.clone(), "warning", json!({ "module": "services" }));
        return Err(msg);
    }

    let mut cmd = command_for(&svc, &binary)?;
    if svc.kind == "apache" {
        // Hôtes virtuels .test / .local et PHP par projet : conf de Ruche ajoutée après httpd.conf
        let conf = crate::vhosts::prepare_apache(&app, &id, &binary, svc.port)?;
        cmd.arg("-c").arg(format!("Include \"{}\"", conf.to_string_lossy().replace('\\', "/")));
    }
    spawn_tracked(&app, &id, &svc.name, cmd, json!({ "module": "services" }))?;
    log(&app, &id, format!("» {} · port {}", binary.display(), svc.port));
    Ok(())
}

/// Lance un processus suivi : sans fenêtre, dans un Job (arrêt de tout l'arbre), logs capturés,
/// surveillé jusqu'à sa fin (notification si l'arrêt n'a pas été demandé). Services et scripts npm des projets.
pub(crate) fn spawn_tracked(app: &AppHandle, id: &str, name: &str, mut cmd: Command, action: serde_json::Value) -> Result<(), String> {
    let id = id.to_string();
    let name = name.to_string();
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    win::no_window(&mut cmd);
    let state = app.state::<Services>();
    // Vérification et lancement sous le même verrou : deux « Démarrer » simultanés (double clic) ne lancent
    // qu'un processus. Sinon le second remplaçait le premier et la fermeture de son Job le tuait.
    let mut running = state.running.lock().unwrap();
    if running.contains_key(&id) {
        return Ok(());
    }
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    // ponytail: affectation au Job juste après le lancement ; un fils créé dans cet intervalle
    // y échapperait (Apache crée le sien bien plus tard). Créer suspendu si ça pose problème.
    let job = win::Job::assign(&child)?;
    // Si Ruche est tuée (rebuild en dev, plantage), Windows ferme le Job et arrête le processus
    job.set_kill_on_close(!load_config(app).is_ok_and(|c| c.keep_running));
    let pid = child.id();

    state.errors.lock().unwrap().remove(&id);
    state.logs.lock().unwrap().remove(&id);
    running.insert(id.clone(), Running { pid, job, stopping: false });
    drop(running);
    pipe_logs(app, &id, child.stdout.take().unwrap());
    pipe_logs(app, &id, child.stderr.take().unwrap());
    log(app, &id, format!("» {name} démarré (PID {pid})"));
    emit_status(app);

    // Surveille la fin du processus : arrêt demandé ou arrêt inattendu
    let watch_app = app.clone();
    std::thread::spawn(move || {
        let code = child.wait().ok().and_then(|s| s.code());
        let state = watch_app.state::<Services>();
        // Seulement notre entrée (même pid) : celle d'un processus relancé depuis reste suivie
        let removed = {
            let mut running = state.running.lock().unwrap();
            if running.get(&id).is_some_and(|r| r.pid == pid) { running.remove(&id) } else { None }
        };
        let expected = removed.is_none_or(|r| r.stopping);
        if expected {
            log(&watch_app, &id, format!("» {name} arrêté"));
        } else {
            let msg = format!("Arrêt inattendu (code {})", code.map_or("?".into(), |c| c.to_string()));
            log(&watch_app, &id, format!("» {msg}"));
            state.errors.lock().unwrap().insert(id.clone(), msg.clone());
            notify(&watch_app, format!("{name} s'est arrêté"), msg, "error", action);
        }
        emit_status(&watch_app);
    });
    Ok(())
}

/// Arrêt propre (signal d'arrêt d'Apache / MySQL / PostgreSQL), puis forcé après 10 s.
pub(crate) fn stop(app: &AppHandle, id: &str) {
    let state = app.state::<Services>();
    let svc = load_config(app).ok().and_then(|c| c.services.into_iter().find(|s| s.id == id));
    let kind = svc.as_ref().map(|s| s.kind.clone());
    let pid = {
        let mut running = state.running.lock().unwrap();
        let Some(r) = running.get_mut(id) else { return };
        r.stopping = true;
        r.pid
    };
    if kind.as_deref() == Some("apache") {
        // Serveurs FastCGI de PHP lancés avec Apache (versions de PHP des projets)
        let fcgi: Vec<String> = state.running.lock().unwrap().keys().filter(|k| k.starts_with("fcgi:")).cloned().collect();
        for f in fcgi {
            stop(app, &f);
        }
    }
    let graceful = match kind.as_deref() {
        Some("apache") => win::signal_event(&format!("ap{pid}_shutdown")),
        Some("mysql" | "mariadb") => win::signal_event(&format!("MySQLShutdown{pid}")),
        Some("postgres") => win::pg_fast_shutdown(pid),
        // Docker : Redis arrêté, le conteneur (--rm) et le client docker s'arrêtent avec lui
        Some("redis") => svc.as_ref().is_some_and(|s| redis_shutdown(s.port)),
        // php -S : rien à sauvegarder. MongoDB : pas de signal possible sans console.
        // ponytail: arrêt forcé de mongod (son journal rattrape au démarrage suivant)
        _ => false,
    };
    let start = Instant::now();
    while graceful && start.elapsed() < STOP_TIMEOUT {
        if !state.running.lock().unwrap().contains_key(id) {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if let Some(r) = state.running.lock().unwrap().get(id) {
        r.job.terminate();
    }
}

#[tauri::command(async)]
pub fn service_stop(app: AppHandle, id: String) {
    stop(&app, &id);
}

#[tauri::command(async)]
pub fn service_restart(app: AppHandle, id: String) -> Result<(), String> {
    stop(&app, &id);
    // Attendre la libération du port par le processus arrêté
    let start = Instant::now();
    while app.state::<Services>().running.lock().unwrap().contains_key(&id) && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(100));
    }
    service_start(app, id)
}

/// Fermeture de l'app : arrêt des services, sauf option « laisser tourner ».
pub fn stop_all(app: &AppHandle) {
    if load_config(app).is_ok_and(|c| c.keep_running) {
        return;
    }
    let ids: Vec<String> = app.state::<Services>().running.lock().unwrap().keys().cloned().collect();
    let handles: Vec<_> = ids
        .into_iter()
        .map(|id| {
            let app = app.clone();
            std::thread::spawn(move || stop(&app, &id))
        })
        .collect();
    for h in handles {
        let _ = h.join();
    }
}

// ---------- Windows ----------

pub(crate) mod win {
    use std::os::windows::io::AsRawHandle;
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command};

    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, E_ACCESSDENIED, HANDLE};
    use windows::Win32::NetworkManagement::IpHelper::*;
    use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    use windows::Win32::System::JobObjects::*;
    use windows::Win32::System::Threading::*;

    pub(crate) const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    pub fn no_window(cmd: &mut Command) {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    /// Job Windows : regroupe le processus et ses fils pour pouvoir tout arrêter.
    pub struct Job(HANDLE);
    // Le handle n'est utilisé que sous le Mutex de `Services`
    unsafe impl Send for Job {}

    impl Job {
        pub fn assign(child: &Child) -> Result<Job, String> {
            unsafe {
                let job = CreateJobObjectW(None, PCWSTR::null()).map_err(|e| e.to_string())?;
                AssignProcessToJobObject(job, HANDLE(child.as_raw_handle())).map_err(|e| e.to_string())?;
                Ok(Job(job))
            }
        }

        /// Job pour un processus déjà lancé (shell du terminal, créé par ConPTY) : ses fils futurs y entrent aussi.
        pub fn assign_pid(pid: u32) -> Result<Job, String> {
            unsafe {
                let process = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, false, pid).map_err(|e| e.to_string())?;
                let job = CreateJobObjectW(None, PCWSTR::null()).map_err(|e| e.to_string());
                let assigned = job.clone().and_then(|j| AssignProcessToJobObject(j, process).map_err(|e| e.to_string()));
                let _ = CloseHandle(process);
                assigned?;
                Ok(Job(job?))
            }
        }

        pub fn terminate(&self) {
            unsafe {
                let _ = TerminateJobObject(self.0, 1);
            }
        }

        /// Avec `true`, la fermeture du dernier handle (fin de Ruche, même brutale) tue tout le Job.
        pub fn set_kill_on_close(&self, on: bool) {
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            if on {
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            }
            unsafe {
                let _ = SetInformationJobObject(
                    self.0,
                    JobObjectExtendedLimitInformation,
                    (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
            }
        }
    }

    /// (pid, pid du parent, nom de l'exe) de tous les processus.
    pub(crate) fn processes() -> Vec<(u32, u32, String)> {
        let mut out = Vec::new();
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
            let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut ok = Process32FirstW(snap, &mut e).is_ok();
            while ok {
                let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                out.push((e.th32ProcessID, e.th32ParentProcessID, String::from_utf16_lossy(&e.szExeFile[..len])));
                ok = Process32NextW(snap, &mut e).is_ok();
            }
            let _ = CloseHandle(snap);
        }
        out
    }

    /// Arbre à arrêter : on remonte les parents du même exe (httpd parent → httpd fils),
    /// puis on prend tous les descendants de la racine.
    pub(super) fn tree(procs: &[(u32, u32, String)], pid: u32) -> Vec<u32> {
        let find = |p: u32| procs.iter().find(|x| x.0 == p);
        let mut root = pid;
        let mut seen = vec![pid];
        while let Some((_, parent, name)) = find(root) {
            match find(*parent) {
                Some(p) if p.2.eq_ignore_ascii_case(name) && !seen.contains(&p.0) => {
                    root = p.0;
                    seen.push(root);
                }
                _ => break,
            }
        }
        let mut out = vec![root];
        let mut i = 0;
        while i < out.len() {
            let cur = out[i];
            // Garde contre les PID réutilisés : pas de cycle, pas de doublon
            out.extend(procs.iter().filter(|x| x.1 == cur && x.0 != cur && !out.contains(&x.0)).map(|x| x.0).collect::<Vec<_>>());
            i += 1;
        }
        out
    }

    pub fn kill_tree(pid: u32) -> Result<(), String> {
        let me = std::process::id();
        let mut denied = false;
        for p in tree(&processes(), pid).into_iter().filter(|&p| p > 4 && p != me) {
            let killed = unsafe {
                OpenProcess(PROCESS_TERMINATE, false, p).is_ok_and(|h| {
                    let ok = TerminateProcess(h, 1).is_ok();
                    let _ = CloseHandle(h);
                    ok
                })
            };
            denied |= p == pid && !killed;
        }
        if denied {
            return Err(format!(
                "Accès refusé pour le PID {pid} : c'est sans doute un service Windows (WAMP, XAMPP…) ou un programme lancé en administrateur. Arrête-le depuis WAMP / XAMPP ou services.msc."
            ));
        }
        Ok(())
    }

    impl Drop for Job {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }

    /// Arrêt rapide de PostgreSQL : SIGINT via son tube de signaux (comme `pg_ctl stop -m fast`).
    pub fn pg_fast_shutdown(pid: u32) -> bool {
        use std::io::{Read, Write};
        let Ok(mut pipe) = std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\pgsignal_{pid}")) else {
            return false;
        };
        let mut ack = [0u8; 1];
        pipe.write_all(&[2]).is_ok() && pipe.read_exact(&mut ack).is_ok()
    }

    /// Signale l'événement nommé d'arrêt propre (créé par httpd / mysqld). false s'il n'existe pas.
    pub fn signal_event(name: &str) -> bool {
        let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        unsafe {
            let Ok(h) = OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(wide.as_ptr())) else { return false };
            let ok = SetEvent(h).is_ok();
            let _ = CloseHandle(h);
            ok
        }
    }

    fn table(af: u32) -> Vec<u8> {
        unsafe {
            let mut size = 0u32;
            GetExtendedTcpTable(None, &mut size, false, af, TCP_TABLE_OWNER_PID_LISTENER, 0);
            let mut buf = vec![0u8; size as usize + 1024];
            size = buf.len() as u32;
            if GetExtendedTcpTable(Some(buf.as_mut_ptr().cast()), &mut size, false, af, TCP_TABLE_OWNER_PID_LISTENER, 0) != 0 {
                return Vec::new();
            }
            buf
        }
    }

    /// Un processus qui vient de se terminer peut rester un instant dans la table TCP.
    fn alive(pid: u32) -> bool {
        const STILL_ACTIVE: u32 = 259;
        unsafe {
            match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                Ok(h) => {
                    let mut code = 0;
                    let running = GetExitCodeProcess(h, &mut code).is_ok() && code == STILL_ACTIVE;
                    let _ = CloseHandle(h);
                    running
                }
                // Processus protégé (service, admin) : il existe bien
                Err(e) => e.code() == E_ACCESSDENIED,
            }
        }
    }

    /// Tous les ports TCP en écoute : (port, adresse locale, pid). Processus terminés exclus.
    pub fn listeners() -> Vec<(u16, String, u32)> {
        let mut out = Vec::new();
        unsafe {
            let v4 = table(AF_INET.0 as u32);
            if !v4.is_empty() {
                let t = &*(v4.as_ptr() as *const MIB_TCPTABLE_OWNER_PID);
                for r in std::slice::from_raw_parts(t.table.as_ptr(), t.dwNumEntries as usize) {
                    let ip = std::net::Ipv4Addr::from(r.dwLocalAddr.to_ne_bytes());
                    out.push((u16::from_be((r.dwLocalPort & 0xffff) as u16), ip.to_string(), r.dwOwningPid));
                }
            }
            let v6 = table(AF_INET6.0 as u32);
            if !v6.is_empty() {
                let t = &*(v6.as_ptr() as *const MIB_TCP6TABLE_OWNER_PID);
                for r in std::slice::from_raw_parts(t.table.as_ptr(), t.dwNumEntries as usize) {
                    let ip = std::net::Ipv6Addr::from(r.ucLocalAddr);
                    out.push((u16::from_be((r.dwLocalPort & 0xffff) as u16), format!("[{ip}]"), r.dwOwningPid));
                }
            }
        }
        out.retain(|l| alive(l.2));
        out
    }

    pub fn listening_pid(port: u16) -> Option<u32> {
        let port_matches = |p: u32, pid: u32| u16::from_be((p & 0xffff) as u16) == port && alive(pid);
        unsafe {
            let v4 = table(AF_INET.0 as u32);
            if !v4.is_empty() {
                let t = &*(v4.as_ptr() as *const MIB_TCPTABLE_OWNER_PID);
                let rows = std::slice::from_raw_parts(t.table.as_ptr(), t.dwNumEntries as usize);
                if let Some(r) = rows.iter().find(|r| port_matches(r.dwLocalPort, r.dwOwningPid)) {
                    return Some(r.dwOwningPid);
                }
            }
            let v6 = table(AF_INET6.0 as u32);
            if !v6.is_empty() {
                let t = &*(v6.as_ptr() as *const MIB_TCP6TABLE_OWNER_PID);
                let rows = std::slice::from_raw_parts(t.table.as_ptr(), t.dwNumEntries as usize);
                if let Some(r) = rows.iter().find(|r| port_matches(r.dwLocalPort, r.dwOwningPid)) {
                    return Some(r.dwOwningPid);
                }
            }
        }
        None
    }

    pub fn process_name(pid: u32) -> String {
        if pid == 4 {
            return "System (http.sys / IIS)".into();
        }
        unsafe {
            let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return "processus protégé".into() };
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
            let _ = CloseHandle(h);
            if !ok {
                return "processus protégé".into();
            }
            let path = String::from_utf16_lossy(&buf[..len as usize]);
            path.rsplit('\\').next().unwrap_or(&path).to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wsl_paths() {
        assert_eq!(wsl_path(Path::new(r"C:\Users\A B\redis\data")), "/mnt/c/Users/A B/redis/data");
        assert_eq!(wsl_path(Path::new(r"D:\x")), "/mnt/d/x");
    }

    #[test]
    fn versions_sort_numerically() {
        let mut v = vec!["php8.4.9", "php8.4.10", "php7.4.33", "php8.4.0"];
        v.sort_by_key(|n| version_key(n));
        assert_eq!(v, ["php7.4.33", "php8.4.0", "php8.4.9", "php8.4.10"]);
    }

    #[test]
    fn listen_parsing() {
        assert_eq!(parse_listen("# Listen 12\nListen 0.0.0.0:80\nListen [::0]:80"), Some(80));
        assert_eq!(parse_listen("Listen 8080"), Some(8080));
        assert_eq!(parse_listen("Listen ${PORT}"), None);
    }

    #[test]
    fn kill_tree_climbs_same_exe_and_takes_children() {
        let p = |a: u32, b: u32, n: &str| (a, b, n.to_string());
        let procs = [p(10, 1, "explorer.exe"), p(20, 10, "httpd.exe"), p(21, 20, "HTTPD.EXE"), p(22, 21, "php-cgi.exe"), p(30, 30, "loop.exe")];
        // Le fils qui écoute : on remonte au parent httpd, pas jusqu'à explorer
        assert_eq!(win::tree(&procs, 21), [20, 21, 22]);
        // PID parent = lui-même : pas de boucle
        assert_eq!(win::tree(&procs, 30), [30]);
    }

    #[test]
    fn glob_matches_prefixed_versions() {
        let base = std::env::temp_dir().join(format!("ruche-glob-{}", std::process::id()));
        for v in ["mysql9.1.0", "mysql8.4.10", "mariadb11.5"] {
            fs::create_dir_all(base.join(format!(r"bin\mysql\{v}\bin"))).unwrap();
            fs::write(base.join(format!(r"bin\mysql\{v}\bin\mysqld.exe")), "").unwrap();
        }
        let mut found: Vec<String> = glob(&base, r"bin\mysql\mysql*\bin\mysqld.exe").into_iter().map(|(_, v)| v).collect();
        found.sort_by_key(|v| version_key(v));
        let _ = fs::remove_dir_all(&base);
        assert_eq!(found, ["mysql8.4.10", "mysql9.1.0"]);
    }

    #[test]
    fn hashes_in_text() {
        let fr = "Hachage SHA256 de x.zip :\r\nb15074c812d73ce59806bb5e8f52f6207caefb516a941e967b6e26cd84ae602a\r\nCertUtil: -hashfile La commande s'est terminée correctement.";
        assert_eq!(find_hex(fr, 64).as_deref(), Some("b15074c812d73ce59806bb5e8f52f6207caefb516a941e967b6e26cd84ae602a"));
        assert_eq!(find_hex("2e833921898a9a030ea6bfe81bd811bc  mysql-8.4.11-winx64.zip", 32).as_deref(), Some("2e833921898a9a030ea6bfe81bd811bc"));
        // Fichier .txt d'Apache Lounge : SHA1, SHA224 puis SHA256 (en majuscules)
        let lounge = "SHA1-Checksum for: httpd.zip:\n3493F205D220F13651AD564C48F51F43C080C5FC\n\nSHA224-Checksum for: httpd.zip:\nB92ADC147F2695D4A9D4C375A0AE8BA912065A4DF634AA148E46BA80\n\nSHA256-Checksum for: httpd.zip:\n44961A929DFF16B767B3ADBCEA55760A942A00239B2891DC55806BE34029E1FC\n";
        assert_eq!(find_hex(lounge, 64).as_deref(), Some("44961a929dff16b767b3adbcea55760a942a00239b2891dc55806be34029e1fc"));
        // Anciennes versions de Windows : octets séparés par des espaces
        assert_eq!(find_hex("SHA256 hash:\nab cd ef 01 23 45 67 89 ab cd ef 01 23 45 67 89 ab cd ef 01 23 45 67 89 ab cd ef 01 23 45 67 89", 64).map(|h| h.len()), Some(64));
    }

    #[test]
    fn owner_through_children() {
        let running = HashMap::from([(10, "project:a".to_string())]);
        let parents = HashMap::from([(30, 20), (20, 10), (10, 1), (40, 1)]);
        assert_eq!(tracked_owner(30, &running, &parents).as_deref(), Some("project:a"));
        assert_eq!(tracked_owner(40, &running, &parents), None);
        assert_eq!(tracked_owner(99, &running, &parents), None);
    }

    #[test]
    fn ansi_removed() {
        assert_eq!(strip_ansi("\x1b[32m  VITE\x1b[39m ready"), "  VITE ready");
    }

    #[test]
    fn releases_stay_on_official_hosts() {
        let php = RECIPES.iter().find(|r| r.kind == "php").unwrap();
        let ok = vec!["https://windows.php.net/downloads/releases/php.zip".to_string()];
        assert!(release(php, "8.5.12", ok.clone(), Hash::Known("SHA256", String::new())).is_some());
        assert!(release(php, "8.5.12", vec!["https://evil.example/php.zip".into()], Hash::Known("SHA256", String::new())).is_none());
        assert!(release(php, "8.5.12", vec!["http://windows.php.net/php.zip".into()], Hash::Known("SHA256", String::new())).is_none());
        // Le numéro de version devient un nom de dossier
        assert!(release(php, r"..\..\x", ok, Hash::Known("SHA256", String::new())).is_none());
        for r in RECIPES.iter().filter(|r| r.kind != "node") {
            assert!(valid_binary_name(r.kind, Path::new(r.exe).file_name().unwrap().to_str().unwrap()), "{}", r.exe);
        }
    }

    /// Interroge les vrais sites : `cargo test -- --ignored --nocapture online_releases`
    #[test]
    #[ignore]
    fn online_releases() {
        for r in RECIPES {
            match list_releases(r.kind) {
                Ok(list) => println!("{}: {:?}", r.kind, list.iter().map(|r| format!("{} ({} Mo)", r.version, r.size / 1_048_576)).collect::<Vec<_>>()),
                Err(e) => println!("{}: ERREUR {e}", r.kind),
            }
        }
    }

    #[test]
    fn binary_names() {
        assert!(valid_binary_name("apache", "HTTPD.EXE"));
        assert!(valid_binary_name("mysql", "mariadbd.exe"));
        assert!(!valid_binary_name("php", "cmd.exe"));
    }

    #[test]
    fn ports_list_sees_a_listener() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let me = std::process::id();
        assert!(win::listeners().iter().any(|(p, a, pid)| *p == port && a == "127.0.0.1" && *pid == me));
    }

    #[test]
    fn port_owner_finds_this_process() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let owner = port_owner(port).expect("port en écoute non trouvé");
        assert_eq!(owner.pid, std::process::id());
        drop(listener);
        assert!(port_owner(port).is_none());
    }

    /// Détection réelle sur ce PC : `cargo test -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_detection() {
        let _ = APP_DATA.set(PathBuf::from(std::env::var("APPDATA").unwrap()).join("fr.noann.ruche"));
        for (kind, ..) in KINDS {
            println!("{kind}: {:#?}", installs(kind).iter().map(|i| &i.label).collect::<Vec<_>>());
        }
        println!("port 80 : {:?}", port_owner(80).map(|p| p.name));
    }
}
