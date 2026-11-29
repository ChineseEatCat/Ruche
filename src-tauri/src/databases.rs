//! Databases (§6.13) : connexions MySQL / MariaDB, PostgreSQL, SQLite, SQL Server, explorateur, éditeur SQL, export, dump.
//!
//! Sécurité (§9) :
//! - `databases.json` n'est écrit que par Rust ; les mots de passe vont dans le Gestionnaire d'identification
//!   Windows (secrets.rs) et ne repartent jamais vers l'interface ;
//! - toutes les requêtes s'exécutent ici, jamais depuis le frontend ;
//! - lecture seule par connexion (par défaut pour les bases distantes) : refus côté Ruche, et session en
//!   lecture seule côté serveur ; confirmation avant DROP / TRUNCATE / UPDATE ou DELETE sans WHERE ;
//! - TLS : mode « preferred » de sqlx (chiffré dès que le serveur le permet) ; SQL Server : chiffré (mssql.rs) ;
//! - SQL Server : lecture seule vérifiée par Ruche seulement (pas de session en lecture seule côté serveur) ;
//! - fichiers (SQLite, clé SSH, export, dump) choisis dans les sélecteurs natifs.

pub mod fake;
mod mssql;
pub mod relations;

use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use futures_util::TryStreamExt;
use serde::{Deserialize, Serialize};
use sqlx::mysql::{MySqlConnectOptions, MySqlPool, MySqlPoolOptions};
use sqlx::postgres::{PgConnectOptions, PgPool, PgPoolOptions};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePool, SqlitePoolOptions};
use sqlx::{AssertSqlSafe, Column, ConnectOptions, Either, Row};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

use crate::{secrets, services};

/// Lignes renvoyées par l'éditeur SQL (au-delà : `truncated`), et par page de données.
const MAX_ROWS: usize = 1000;
const PAGE: usize = 100;
const EXPORT_ROWS: usize = 200_000;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Ssh {
    pub host: String,
    pub port: u16,
    pub user: String,
    /// Clé privée (sans phrase de passe, ou chargée dans l'agent SSH).
    pub key: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Connection {
    pub id: String,
    pub name: String,
    /// `mysql` (MySQL / MariaDB), `postgres`, `sqlite` ou `mssql` (SQL Server ; utilisateur vide : authentification Windows).
    pub driver: String,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub port: u16,
    #[serde(default)]
    pub user: String,
    pub database: Option<String>,
    /// SQLite : fichier de la base.
    pub file: Option<String>,
    pub ssh: Option<Ssh>,
    pub read_only: bool,
    pub profile_ids: Vec<String>,
    /// Mot de passe présent dans le Gestionnaire d'identification Windows.
    #[serde(default)]
    pub has_password: bool,
}

#[derive(Serialize, Default, Debug)]
#[serde(rename_all = "camelCase")]
pub struct QueryResult {
    columns: Vec<String>,
    pub(crate) rows: Vec<Vec<Option<String>>>,
    /// Lignes modifiées (INSERT, UPDATE…).
    affected: u64,
    /// D'autres lignes existent (au-delà de la limite, ou page suivante).
    truncated: bool,
    elapsed_ms: u64,
}

#[derive(Clone)]
enum Pool {
    My(MySqlPool),
    Pg(PgPool),
    Lite(SqlitePool),
    Ms(mssql::Conn),
}

/// Tunnel SSH ouvert : processus ssh.exe (dans un Job : arrêté avec Ruche) et port local.
struct Tunnel {
    _child: Child,
    _job: services::win::Job,
    port: u16,
}

#[derive(Default)]
pub struct Databases {
    pools: Mutex<HashMap<String, Pool>>,
    tunnels: Mutex<HashMap<String, Tunnel>>,
}

// ---------- databases.json ----------

fn file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("databases.json"))
}

pub(crate) fn load(app: &AppHandle) -> Result<Vec<Connection>, String> {
    match fs::read_to_string(file(app)?) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| e.to_string()),
        Err(_) => Ok(Vec::new()),
    }
}

pub(crate) fn save(app: &AppHandle, list: &[Connection]) -> Result<(), String> {
    let f = file(app)?;
    crate::write_json(&f, list)
}

pub(crate) fn find(app: &AppHandle, id: &str) -> Result<Connection, String> {
    load(app)?.into_iter().find(|c| c.id == id).ok_or_else(|| "connexion inconnue".into())
}

fn secret_key(id: &str) -> String {
    format!("ruche/db/{id}")
}

// ---------- Validation ----------

/// Hôte ou utilisateur passé à ssh.exe / au pilote : pas d'espace, pas d'option déguisée (`-oProxyCommand…`).
fn valid_name(s: &str) -> bool {
    !s.is_empty() && s.len() <= 255 && !s.starts_with('-') && s.chars().all(|c| c.is_ascii_alphanumeric() || "._-:[]@".contains(c))
}

fn validate(c: &Connection) -> Result<(), String> {
    if c.name.trim().is_empty() || c.name.chars().count() > 80 {
        return Err("nom invalide".into());
    }
    if c.profile_ids.is_empty() {
        return Err("la connexion doit rester dans au moins un profil".into());
    }
    match c.driver.as_str() {
        "sqlite" => {
            if !c.file.as_deref().is_some_and(|f| Path::new(f).is_file()) {
                return Err("fichier SQLite introuvable".into());
            }
        }
        "mysql" | "postgres" | "mssql" => {
            if !valid_name(&c.host) {
                return Err("hôte invalide".into());
            }
            if c.port == 0 {
                return Err("port invalide".into());
            }
            if c.user.len() > 128 || c.database.as_deref().is_some_and(|d| d.len() > 128) {
                return Err("utilisateur ou base trop long".into());
            }
        }
        _ => return Err("type de base inconnu".into()),
    }
    if let Some(ssh) = &c.ssh {
        if !valid_name(&ssh.host) || !valid_name(&ssh.user) || ssh.port == 0 {
            return Err("paramètres SSH invalides".into());
        }
        if ssh.key.as_deref().is_some_and(|k| !Path::new(k).is_file()) {
            return Err("clé SSH introuvable".into());
        }
    }
    Ok(())
}

// ---------- Analyse des requêtes ----------

/// Instructions d'un texte SQL, sans les commentaires. Les `;` dans les chaînes et identifiants entre
/// guillemets ne coupent pas.
// ponytail: pas de gestion des blocs `$$ … $$` de PostgreSQL ni de DELIMITER MySQL (procédures stockées)
fn statements(sql: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut chars = sql.chars().peekable();
    let mut quote: Option<char> = None;
    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            cur.push(c);
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '\'' | '"' | '`' => {
                quote = Some(c);
                cur.push(c);
            }
            '-' if chars.peek() == Some(&'-') => {
                while chars.next().is_some_and(|c| c != '\n') {}
                cur.push(' ');
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut prev = ' ';
                for c in chars.by_ref() {
                    if prev == '*' && c == '/' {
                        break;
                    }
                    prev = c;
                }
                cur.push(' ');
            }
            ';' => out.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    out.push(cur);
    out.into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

fn words(stmt: &str) -> Vec<String> {
    stmt.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|w| !w.is_empty()).map(str::to_uppercase).collect()
}

/// Lecture seule : seules ces instructions passent (le serveur refuse aussi les écritures).
fn is_read(stmt: &str) -> bool {
    matches!(words(stmt).first().map(String::as_str), Some("SELECT" | "SHOW" | "DESCRIBE" | "DESC" | "EXPLAIN" | "WITH" | "VALUES" | "TABLE"))
}

/// Instruction destructive : raison à afficher dans la demande de confirmation.
fn destructive(stmt: &str) -> Option<String> {
    let w = words(stmt);
    let has = |k: &str| w.iter().any(|x| x == k);
    match w.first().map(String::as_str)? {
        "DROP" | "TRUNCATE" => Some(format!("{} {}", w[0], w.get(1).map(String::as_str).unwrap_or_default())),
        "DELETE" if !has("WHERE") => Some("DELETE sans WHERE (toutes les lignes)".into()),
        "UPDATE" if !has("WHERE") => Some("UPDATE sans WHERE (toutes les lignes)".into()),
        "ALTER" if has("DROP") => Some("ALTER … DROP".into()),
        _ => None,
    }
}

/// Refus en lecture seule, demande de confirmation (`CONFIRM:` + raison) pour les instructions destructives.
fn check(c: &Connection, sql: &str, confirmed: bool) -> Result<(), String> {
    let stmts = statements(sql);
    if stmts.is_empty() {
        return Err("requête vide".into());
    }
    if c.read_only {
        if let Some(s) = stmts.iter().find(|s| !is_read(s)) {
            let first = words(s).into_iter().next().unwrap_or_default();
            return Err(format!("Connexion en lecture seule : {first} refusé (désactive la lecture seule dans la connexion)"));
        }
    }
    if !confirmed {
        if let Some(reason) = stmts.iter().find_map(|s| destructive(s)) {
            return Err(format!("CONFIRM:{reason}"));
        }
    }
    Ok(())
}

// ---------- Connexion ----------

// ---------- Connexion lue dans le .env d'un projet ----------

/// Variables d'un fichier .env (`KEY=valeur`, guillemets retirés, commentaires ignorés).
pub(crate) fn env_vars(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter_map(|l| {
            let l = l.trim();
            let l = l.strip_prefix("export ").unwrap_or(l);
            let (k, v) = l.split_once('=')?;
            let k = k.trim();
            if k.is_empty() || k.starts_with('#') {
                return None;
            }
            let v = v.trim();
            let v = match v.chars().next() {
                Some(q @ ('"' | '\'')) => v[1..].split(q).next().unwrap_or(""),
                // `KEY= # commentaire` : valeur vide ; `KEY=val # commentaire` : commentaire retiré
                Some('#') => "",
                _ => v.find(" #").or_else(|| v.find("\t#")).map_or(v, |i| &v[..i]).trim(),
            };
            Some((k.to_string(), v.to_string()))
        })
        .collect()
}

/// Connexion décrite par les variables : `DATABASE_URL` (Symfony, Prisma…) ou `DB_*` (Laravel). Mot de passe à part.
fn env_connection(vars: &HashMap<String, String>, dir: &Path) -> Option<(Connection, Option<String>)> {
    let get = |k: &str| vars.get(k).map(String::as_str).filter(|v| !v.is_empty());
    let mut c = Connection { id: String::new(), name: String::new(), driver: String::new(), host: "127.0.0.1".into(), port: 0, user: String::new(), database: None, file: None, ssh: None, read_only: false, profile_ids: Vec::new(), has_password: false };
    let sqlite_file = |f: &str| {
        let f = f.replace("%kernel.project_dir%", &dir.to_string_lossy());
        let p = Path::new(&f);
        Some(if p.is_absolute() { f } else { dir.join(p).to_string_lossy().into_owned() })
    };
    let mut password = None;
    if let Some(raw) = get("DATABASE_URL") {
        let scheme = raw.split(':').next()?.to_ascii_lowercase();
        c.driver = match scheme.as_str() {
            "mysql" | "mariadb" => "mysql",
            "postgres" | "postgresql" | "pgsql" => "postgres",
            "sqlite" | "file" => "sqlite",
            _ => return None,
        }
        .into();
        if c.driver == "sqlite" {
            let path = raw.split_once(':')?.1.trim_start_matches("//");
            // sqlite:///C:/x.db ou sqlite:///%kernel.project_dir%/var/data.db
            let path = if path.starts_with("/%") || path.get(2..3) == Some(":") { &path[1..] } else { path };
            c.file = sqlite_file(path);
        } else {
            let u = url::Url::parse(raw).ok()?;
            let dec = |s: &str| url::form_urlencoded::parse(format!("x={s}").as_bytes()).next().map(|(_, v)| v.into_owned()).unwrap_or_default();
            c.host = u.host_str().unwrap_or("127.0.0.1").to_string();
            c.port = u.port().unwrap_or(0);
            c.user = dec(u.username());
            password = u.password().map(dec);
            c.database = Some(u.path().trim_start_matches('/').to_string()).filter(|d| !d.is_empty());
        }
    } else {
        let kind = get("DB_CONNECTION").unwrap_or("mysql").to_ascii_lowercase();
        c.driver = match kind.as_str() {
            "mysql" | "mariadb" => "mysql",
            "pgsql" | "postgres" | "postgresql" => "postgres",
            "sqlite" => "sqlite",
            _ => return None,
        }
        .into();
        if c.driver == "sqlite" {
            c.file = sqlite_file(get("DB_DATABASE").unwrap_or("database/database.sqlite"));
        } else {
            get("DB_DATABASE")?;
            c.host = get("DB_HOST").unwrap_or("127.0.0.1").into();
            c.port = get("DB_PORT").and_then(|p| p.parse().ok()).unwrap_or(0);
            c.user = get("DB_USERNAME").or(get("DB_USER")).unwrap_or("").into();
            c.database = get("DB_DATABASE").map(Into::into);
            password = get("DB_PASSWORD").map(Into::into);
        }
    }
    if c.port == 0 && c.driver != "sqlite" {
        c.port = if c.driver == "mysql" { 3306 } else { 5432 };
    }
    if c.host == "localhost" {
        c.host = "127.0.0.1".into();
    }
    // Base distante : lecture seule par défaut (§9)
    c.read_only = c.driver != "sqlite" && !is_local(&c.host);
    Some((c, password))
}

/// Base décrite dans le .env du projet (.env, puis .env.local qui le surcharge).
/// `create` : crée la connexion (mot de passe dans le Gestionnaire d'identification) et la relie au projet ; sinon aperçu.
#[tauri::command(async)]
pub fn project_env_db(app: AppHandle, id: String, create: bool) -> Result<Option<Connection>, String> {
    let p = crate::projects::find(&app, &id)?;
    let dir = Path::new(&p.path);
    let mut vars = HashMap::new();
    for f in [".env", ".env.local"] {
        if let Ok(text) = fs::read_to_string(dir.join(f)) {
            vars.extend(env_vars(&text));
        }
    }
    let Some((c, password)) = env_connection(&vars, dir) else { return Ok(None) };
    let name = format!("{} · {}", p.name, c.database.as_deref().unwrap_or("SQLite"));
    project_connection(&app, &p, c, password, name, create).map(Some)
}

/// Connexion d'un projet (nom, profils), enregistrée et liée au projet si `create`.
fn project_connection(app: &AppHandle, p: &crate::projects::Project, mut c: Connection, password: Option<String>, name: String, create: bool) -> Result<Connection, String> {
    c.name = name.chars().take(80).collect();
    c.profile_ids = p.profile_ids.clone();
    c.has_password = password.as_deref().is_some_and(|p| !p.is_empty());
    if !create {
        return Ok(c);
    }
    let list = db_save(app.clone(), c, password, false)?;
    let c = list.last().cloned().ok_or("connexion non créée")?;
    crate::projects::set_database(app, &p.id, &c.id)?;
    Ok(c)
}

/// Connexion Databases d'un projet depuis une URL (`postgresql://user:mdp@hôte:port/base`), liée au projet.
pub(crate) fn project_url_connection(app: &AppHandle, p: &crate::projects::Project, url: &str, name: String) -> Result<Connection, String> {
    let vars = HashMap::from([("DATABASE_URL".to_string(), url.to_string())]);
    let (c, password) = env_connection(&vars, Path::new(&p.path)).ok_or("adresse de base illisible")?;
    project_connection(app, p, c, password, name, true)
}

/// Connexion locale déjà enregistrée vers ce port (instantané avant une opération destructive).
pub(crate) fn local_connection_on(app: &AppHandle, port: u16) -> Option<String> {
    load(app).ok()?.into_iter().find(|c| c.port == port && c.ssh.is_none() && is_local(&c.host)).map(|c| c.id)
}

/// Serveur local choisi pour installer un projet : la connexion, son mot de passe et `SELECT VERSION()`.
pub(crate) async fn local_server(app: &AppHandle, id: &str) -> Result<(Connection, Option<String>, String), String> {
    let c = find(app, id)?;
    if !matches!(c.driver.as_str(), "mysql" | "postgres") || c.ssh.is_some() || !is_local(&c.host) {
        return Err("choisis un serveur MySQL ou PostgreSQL local".into());
    }
    let password = if c.has_password { secrets::get(&secret_key(&c.id)) } else { None };
    let r = run(app, id, None, "SELECT VERSION()".into(), 1).await?;
    let version = r.rows.first().and_then(|r| r.first().cloned().flatten()).unwrap_or_default();
    Ok((c, password, version))
}

/// Crée la base de la connexion sur son serveur local si elle n'existe pas encore (installation d'un projet).
#[tauri::command]
pub async fn db_create_database(app: AppHandle, id: String) -> Result<(), String> {
    let c = find(&app, &id)?;
    if c.driver == "sqlite" {
        return Ok(());
    }
    if c.driver == "mssql" {
        return Err("création de base non gérée pour SQL Server".into());
    }
    if c.read_only || c.ssh.is_some() || !is_local(&c.host) {
        return Err("création de base réservée aux serveurs locaux, hors lecture seule".into());
    }
    let db = c.database.clone().filter(|d| !d.is_empty()).ok_or("aucune base dans la connexion")?;
    let password = if c.has_password { secrets::get(&secret_key(&c.id)) } else { None };
    if c.driver == "mysql" {
        let mut o = MySqlConnectOptions::new().host(&c.host).port(c.port).username(&c.user);
        if let Some(p) = &password {
            o = o.password(p);
        }
        let mut conn = o.connect().await.map_err(err)?;
        let sql = format!("CREATE DATABASE IF NOT EXISTS {} CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci", quote_ident("mysql", &db));
        sqlx::raw_sql(AssertSqlSafe(sql)).execute(&mut conn).await.map_err(err)?;
    } else {
        let mut o = PgConnectOptions::new().host(&c.host).port(c.port).username(&c.user).database("postgres");
        if let Some(p) = &password {
            o = o.password(p);
        }
        let mut conn = o.connect().await.map_err(err)?;
        let exists = sqlx::raw_sql(AssertSqlSafe(format!("SELECT 1 FROM pg_database WHERE datname = {}", lit("postgres", &db)))).fetch_optional(&mut conn).await.map_err(err)?;
        if exists.is_none() {
            sqlx::raw_sql(AssertSqlSafe(format!("CREATE DATABASE {}", quote_ident("postgres", &db)))).execute(&mut conn).await.map_err(err)?;
        }
    }
    // Pool ouvert avant la création (base absente) : à rouvrir
    app.state::<Databases>().pools.lock().unwrap().remove(&id);
    Ok(())
}

pub(crate) fn is_local(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "::1")
}

fn free_port() -> Result<u16, String> {
    let l = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    Ok(l.local_addr().map_err(|e| e.to_string())?.port())
}

/// Tunnel `ssh -L` vers la base, avec le client OpenSSH de Windows. Renvoie le port local.
fn open_tunnel(app: &AppHandle, c: &Connection, ssh: &Ssh) -> Result<u16, String> {
    let state = app.state::<Databases>();
    if let Some(t) = state.tunnels.lock().unwrap().get_mut(&c.id) {
        if t._child.try_wait().ok().flatten().is_none() {
            return Ok(t.port);
        }
    }
    let port = free_port()?;
    let mut cmd = Command::new(services::system32(r"OpenSSH\ssh.exe"));
    cmd.args(["-N", "-o", "BatchMode=yes", "-o", "ExitOnForwardFailure=yes", "-o", "StrictHostKeyChecking=accept-new"])
        .arg("-p")
        .arg(ssh.port.to_string())
        .arg("-L")
        .arg(format!("127.0.0.1:{port}:{}:{}", c.host, c.port));
    if let Some(key) = &ssh.key {
        cmd.arg("-i").arg(key);
    }
    cmd.arg(format!("{}@{}", ssh.user, ssh.host)).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    services::win::no_window(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| format!("ssh.exe : {e}"))?;
    let job = services::win::Job::assign(&child)?;
    job.set_kill_on_close(true);

    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let start = Instant::now();
    loop {
        if let Some(_status) = child.try_wait().map_err(|e| e.to_string())? {
            let mut err = String::new();
            if let Some(mut e) = child.stderr.take() {
                let _ = e.read_to_string(&mut err);
            }
            return Err(format!("Tunnel SSH impossible : {}", err.trim()));
        }
        if TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_ok() {
            break;
        }
        if start.elapsed() > Duration::from_secs(15) {
            return Err("Tunnel SSH : délai dépassé".into());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    state.tunnels.lock().unwrap().insert(c.id.clone(), Tunnel { _child: child, _job: job, port });
    Ok(port)
}

/// Hôte et port à utiliser (127.0.0.1 et le port du tunnel si SSH).
fn endpoint(app: &AppHandle, c: &Connection) -> Result<(String, u16), String> {
    match &c.ssh {
        Some(ssh) => Ok(("127.0.0.1".into(), open_tunnel(app, c, ssh)?)),
        None => Ok((c.host.clone(), c.port)),
    }
}

fn err(e: sqlx::Error) -> String {
    match e {
        sqlx::Error::Database(d) => d.message().to_string(),
        sqlx::Error::PoolTimedOut => "Connexion impossible (délai dépassé)".into(),
        other => other.to_string(),
    }
}

async fn pool(app: &AppHandle, id: &str) -> Result<Pool, String> {
    if let Some(p) = app.state::<Databases>().pools.lock().unwrap().get(id) {
        return Ok(p.clone());
    }
    let c = find(app, id)?;
    let password = if c.has_password { secrets::get(&secret_key(&c.id)) } else { None };
    let ro = c.read_only;
    let timeout = Duration::from_secs(10);
    let db = c.database.clone().filter(|d| !d.is_empty());
    let pool = match c.driver.as_str() {
        "mysql" => {
            let (host, port) = tauri::async_runtime::spawn_blocking({
                let (app, c) = (app.clone(), c.clone());
                move || endpoint(&app, &c)
            })
            .await
            .map_err(|e| e.to_string())??;
            let mut o = MySqlConnectOptions::new().host(&host).port(port).username(&c.user);
            if let Some(p) = &password {
                o = o.password(p);
            }
            if let Some(db) = &db {
                o = o.database(db);
            }
            let p = MySqlPoolOptions::new()
                .max_connections(3)
                .acquire_timeout(timeout)
                .after_connect(move |conn, _| {
                    Box::pin(async move {
                        if ro {
                            sqlx::raw_sql("SET SESSION TRANSACTION READ ONLY").execute(conn).await?;
                        }
                        Ok(())
                    })
                })
                .connect_with(o)
                .await
                .map_err(err)?;
            Pool::My(p)
        }
        "postgres" => {
            let (host, port) = tauri::async_runtime::spawn_blocking({
                let (app, c) = (app.clone(), c.clone());
                move || endpoint(&app, &c)
            })
            .await
            .map_err(|e| e.to_string())??;
            let mut o = PgConnectOptions::new().host(&host).port(port).username(&c.user).database(db.as_deref().unwrap_or("postgres"));
            if let Some(p) = &password {
                o = o.password(p);
            }
            let p = PgPoolOptions::new()
                .max_connections(3)
                .acquire_timeout(timeout)
                .after_connect(move |conn, _| {
                    Box::pin(async move {
                        if ro {
                            sqlx::raw_sql("SET SESSION CHARACTERISTICS AS TRANSACTION READ ONLY").execute(conn).await?;
                        }
                        Ok(())
                    })
                })
                .connect_with(o)
                .await
                .map_err(err)?;
            Pool::Pg(p)
        }
        "mssql" => {
            let (host, port) = tauri::async_runtime::spawn_blocking({
                let (app, c) = (app.clone(), c.clone());
                move || endpoint(&app, &c)
            })
            .await
            .map_err(|e| e.to_string())??;
            // Certificat auto-signé accepté seulement en local ou au bout d'un tunnel SSH
            Pool::Ms(mssql::connect(&host, port, &c.user, password.as_deref(), db.as_deref(), is_local(&c.host) || c.ssh.is_some()).await?)
        }
        _ => {
            let o = SqliteConnectOptions::new().filename(c.file.as_deref().unwrap_or_default()).read_only(ro).create_if_missing(false);
            Pool::Lite(SqlitePoolOptions::new().max_connections(1).acquire_timeout(timeout).connect_with(o).await.map_err(err)?)
        }
    };
    app.state::<Databases>().pools.lock().unwrap().insert(c.id, pool.clone());
    Ok(pool)
}

/// Ferme la connexion et le tunnel (après modification, suppression, ou à la demande).
fn disconnect(app: &AppHandle, id: &str) {
    let state = app.state::<Databases>();
    let pool = state.pools.lock().unwrap().remove(id);
    if let Some(p) = pool {
        tauri::async_runtime::spawn(async move {
            match p {
                Pool::My(p) => p.close().await,
                Pool::Pg(p) => p.close().await,
                Pool::Lite(p) => p.close().await,
                Pool::Ms(_) => {}
            }
        });
    }
    // Le Job ferme ssh.exe en étant libéré
    state.tunnels.lock().unwrap().remove(id);
}

// ---------- Exécution ----------

/// Valeur affichable : texte, NULL, ou taille d'un contenu binaire.
fn cell(text: Result<Option<String>, sqlx::Error>, bytes: impl FnOnce() -> Result<Option<Vec<u8>>, sqlx::Error>) -> Option<String> {
    match text {
        Ok(v) => v,
        Err(_) => bytes().ok().flatten().map(|b| format!("(binaire, {} octets)", b.len())),
    }
}

/// Exécute en mode texte (pas de requête préparée) : chaque valeur se lit comme du texte, quel que soit son type.
/// Résultat : le dernier jeu de lignes, et le total des lignes modifiées.
macro_rules! collect {
    ($exec:expr, $sql:expr, $max:expr) => {{
        let mut out = QueryResult::default();
        let mut stream = sqlx::raw_sql(AssertSqlSafe($sql)).fetch_many($exec);
        let mut new_set = true;
        while let Some(item) = stream.try_next().await.map_err(err)? {
            match item {
                Either::Left(done) => {
                    out.affected += done.rows_affected();
                    new_set = true;
                }
                Either::Right(row) => {
                    if new_set {
                        out.columns = row.columns().iter().map(|c| c.name().to_string()).collect();
                        out.rows.clear();
                        out.truncated = false;
                        new_set = false;
                    }
                    if out.rows.len() >= $max {
                        out.truncated = true;
                        continue;
                    }
                    out.rows.push((0..row.len()).map(|i| cell(row.try_get_unchecked::<Option<String>, _>(i), || row.try_get_unchecked::<Option<Vec<u8>>, _>(i))).collect());
                }
            }
        }
        out
    }};
}

fn quote_ident(driver: &str, name: &str) -> String {
    match driver {
        "mysql" => format!("`{}`", name.replace('`', "``")),
        "mssql" => format!("[{}]", name.replace(']', "]]")),
        _ => format!("\"{}\"", name.replace('"', "\"\"")),
    }
}

fn lit(driver: &str, s: &str) -> String {
    let s = s.replace('\'', "''");
    match driver {
        "mysql" => format!("'{}'", s.replace('\\', "\\\\")),
        "mssql" => format!("N'{s}'"),
        _ => format!("'{s}'"),
    }
}

/// Exécute `sql` (dans `schema` si donné : USE / search_path) et renvoie au plus `max` lignes.
pub(crate) async fn run(app: &AppHandle, id: &str, schema: Option<&str>, sql: String, max: usize) -> Result<QueryResult, String> {
    let pool = pool(app, id).await?;
    let start = Instant::now();
    let mut out = match pool {
        Pool::My(p) => {
            let mut conn = p.acquire().await.map_err(err)?;
            if let Some(s) = schema {
                sqlx::raw_sql(AssertSqlSafe(format!("USE {}", quote_ident("mysql", s)))).execute(&mut *conn).await.map_err(err)?;
            }
            collect!(&mut *conn, sql, max)
        }
        Pool::Pg(p) => {
            let mut conn = p.acquire().await.map_err(err)?;
            if let Some(s) = schema {
                sqlx::raw_sql(AssertSqlSafe(format!("SET search_path TO {}, public", quote_ident("postgres", s)))).execute(&mut *conn).await.map_err(err)?;
            }
            collect!(&mut *conn, sql, max)
        }
        Pool::Lite(p) => {
            let mut conn = p.acquire().await.map_err(err)?;
            collect!(&mut *conn, sql, max)
        }
        // SQL Server : schéma ignoré (pas de schéma par défaut par session), les noms se qualifient en SQL
        Pool::Ms(conn) => {
            let read = statements(&sql).iter().all(|s| is_read(s));
            mssql::run(&conn, sql, max, read).await?
        }
    };
    out.elapsed_ms = start.elapsed().as_millis() as u64;
    Ok(out)
}

// ---------- Commandes : connexions ----------

#[tauri::command(async)]
pub fn db_list(app: AppHandle) -> Result<Vec<Connection>, String> {
    load(&app)
}

/// Crée ou modifie une connexion. Mot de passe : `Some` = remplacer, `clear_password` = effacer, sinon inchangé.
#[tauri::command(async)]
pub fn db_save(app: AppHandle, mut conn: Connection, password: Option<String>, clear_password: bool) -> Result<Vec<Connection>, String> {
    conn.name = conn.name.trim().to_string();
    conn.host = conn.host.trim().to_string();
    conn.database = conn.database.map(|d| d.trim().to_string()).filter(|d| !d.is_empty());
    if conn.driver == "sqlite" {
        conn.ssh = None;
    }
    validate(&conn)?;
    let mut list = load(&app)?;
    let existing = list.iter().position(|c| c.id == conn.id);
    if existing.is_none() {
        conn.id = format!("{:x}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0));
    }
    conn.has_password = existing.is_some_and(|i| list[i].has_password);
    if clear_password {
        secrets::delete(&secret_key(&conn.id));
        conn.has_password = false;
    }
    if let Some(p) = password.filter(|p| !p.is_empty()) {
        secrets::set(&secret_key(&conn.id), &p)?;
        conn.has_password = true;
    }
    disconnect(&app, &conn.id);
    match existing {
        Some(i) => list[i] = conn,
        None => list.push(conn),
    }
    save(&app, &list)?;
    Ok(list)
}

#[tauri::command(async)]
pub fn db_remove(app: AppHandle, id: String) -> Result<Vec<Connection>, String> {
    disconnect(&app, &id);
    let mut list = load(&app)?;
    // Corbeille : le mot de passe reste dans le Gestionnaire d'identification jusqu'à la purge
    if let Some(c) = list.iter().find(|c| c.id == id) {
        crate::trash::put(&app, "db", &c.name, serde_json::to_value(c).map_err(|e| e.to_string())?)?;
    }
    list.retain(|c| c.id != id);
    save(&app, &list)?;
    Ok(list)
}

/// Remet une connexion sortie de la corbeille.
pub(crate) fn restore(app: &AppHandle, data: serde_json::Value) -> Result<(), String> {
    let c: Connection = serde_json::from_value(data).map_err(|e| e.to_string())?;
    let mut list = load(app)?;
    if !list.iter().any(|x| x.id == c.id) {
        list.push(c);
        save(app, &list)?;
    }
    Ok(())
}

/// Corbeille vidée : le mot de passe part aussi.
pub(crate) fn forget_secret(data: &serde_json::Value) {
    if let Some(id) = data["id"].as_str() {
        secrets::delete(&secret_key(id));
    }
}

#[tauri::command(async)]
pub fn db_disconnect(app: AppHandle, id: String) {
    disconnect(&app, &id);
}

/// Sélecteur natif : base SQLite (`sqlite`) ou clé privée SSH (`key`).
#[tauri::command(async)]
pub fn db_pick_file(app: AppHandle, kind: String) -> Option<String> {
    let dialog = app.dialog().file();
    let dialog = if kind == "sqlite" {
        dialog.set_title("Base SQLite").add_filter("SQLite", &["db", "sqlite", "sqlite3", "db3"]).add_filter("Tous les fichiers", &["*"])
    } else {
        dialog.set_title("Clé privée SSH")
    };
    dialog.blocking_pick_file()?.into_path().ok().map(|p| p.to_string_lossy().to_string())
}

/// Test : connexion, puis version du serveur.
#[tauri::command]
pub async fn db_test(app: AppHandle, id: String) -> Result<String, String> {
    let c = find(&app, &id)?;
    let sql = match c.driver.as_str() {
        "mysql" => "SELECT VERSION()",
        "postgres" => "SHOW server_version",
        "mssql" => "SELECT @@VERSION",
        _ => "SELECT 'SQLite ' || sqlite_version()",
    };
    let r = run(&app, &id, None, sql.into(), 1).await.inspect_err(|_| disconnect(&app, &id))?;
    let version = r.rows.first().and_then(|r| r.first().cloned().flatten()).unwrap_or_default();
    let tls = if c.driver != "sqlite" && !is_local(&c.host) && c.ssh.is_none() { " · TLS si le serveur le permet" } else { "" };
    Ok(format!("{version}{tls}"))
}

// ---------- Commandes : explorateur ----------

/// Bases (MySQL), schémas (PostgreSQL) ou `main` (SQLite).
#[tauri::command]
pub async fn db_schemas(app: AppHandle, id: String) -> Result<Vec<String>, String> {
    let c = find(&app, &id)?;
    // Base choisie dans la connexion : on n'affiche qu'elle
    if let (Some(db), "mysql") = (&c.database, c.driver.as_str()) {
        return Ok(vec![db.clone()]);
    }
    let sql = match c.driver.as_str() {
        "mysql" => "SELECT SCHEMA_NAME FROM information_schema.SCHEMATA WHERE SCHEMA_NAME NOT IN ('information_schema', 'performance_schema', 'sys', 'mysql') ORDER BY 1",
        "postgres" => "SELECT schema_name FROM information_schema.schemata WHERE schema_name NOT LIKE 'pg\\_%' AND schema_name <> 'information_schema' ORDER BY 1",
        // Schémas créés (dbo compris), sans ceux du système et des rôles fixes
        "mssql" => "SELECT name FROM sys.schemas WHERE schema_id < 16384 AND name NOT IN ('sys', 'INFORMATION_SCHEMA', 'guest') ORDER BY 1",
        _ => return Ok(vec!["main".into()]),
    };
    let r = run(&app, &id, None, sql.into(), 10_000).await?;
    Ok(r.rows.into_iter().filter_map(|r| r.into_iter().next().flatten()).collect())
}

#[derive(Serialize)]
pub struct Table {
    name: String,
    view: bool,
}

#[tauri::command]
pub async fn db_tables(app: AppHandle, id: String, schema: String) -> Result<Vec<Table>, String> {
    let c = find(&app, &id)?;
    let d = c.driver.as_str();
    let sql = match d {
        "mysql" => format!("SELECT TABLE_NAME, TABLE_TYPE FROM information_schema.TABLES WHERE TABLE_SCHEMA = {} ORDER BY 1", lit(d, &schema)),
        "postgres" | "mssql" => format!("SELECT table_name, table_type FROM information_schema.tables WHERE table_schema = {} ORDER BY 1", lit(d, &schema)),
        _ => "SELECT name, type FROM sqlite_master WHERE type IN ('table', 'view') AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' ORDER BY 1".into(),
    };
    let r = run(&app, &id, None, sql, 100_000).await?;
    Ok(r.rows
        .into_iter()
        .filter_map(|r| {
            let name = r.first().cloned().flatten()?;
            let kind = r.get(1).cloned().flatten().unwrap_or_default().to_uppercase();
            Some(Table { name, view: kind.contains("VIEW") })
        })
        .collect())
}

/// Vue d'une table : `data` (page de lignes), `structure` (colonnes) ou `indexes`.
#[tauri::command]
pub async fn db_table(app: AppHandle, id: String, schema: String, table: String, view: String, page: usize) -> Result<QueryResult, String> {
    let c = find(&app, &id)?;
    let d = c.driver.as_str();
    let (s, t) = (lit(d, &schema), lit(d, &table));
    let (sql, headers): (String, &[&str]) = match (view.as_str(), d) {
        ("data", _) => {
            let target = target(d, &schema, &table);
            // Tri par clé primaire : sans lui, PostgreSQL déplace une ligne modifiée vers une autre page
            let pk = db_primary_key(app.clone(), id.clone(), schema.clone(), table.clone()).await.unwrap_or_default();
            let order = if pk.is_empty() { String::new() } else { format!(" ORDER BY {}", pk.iter().map(|c| quote_ident(d, c)).collect::<Vec<_>>().join(", ")) };
            let sql = if d == "mssql" {
                // OFFSET … FETCH exige un ORDER BY
                let order = if order.is_empty() { " ORDER BY (SELECT NULL)".into() } else { order };
                format!("SELECT * FROM {target}{order} OFFSET {} ROWS FETCH NEXT {} ROWS ONLY", page * PAGE, PAGE + 1)
            } else {
                format!("SELECT * FROM {target}{order} LIMIT {} OFFSET {}", PAGE + 1, page * PAGE)
            };
            let mut r = run(&app, &id, None, sql, PAGE + 1).await?;
            r.truncated = r.rows.len() > PAGE;
            r.rows.truncate(PAGE);
            return Ok(r);
        }
        ("structure", "mysql") => (
            format!("SELECT COLUMN_NAME, COLUMN_TYPE, IS_NULLABLE, COLUMN_DEFAULT, COLUMN_KEY, EXTRA FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = {s} AND TABLE_NAME = {t} ORDER BY ORDINAL_POSITION"),
            &["Colonne", "Type", "Null", "Défaut", "Clé", "Extra"],
        ),
        ("structure", "postgres") => (
            format!(
                "SELECT c.column_name, c.data_type, c.is_nullable, c.column_default, \
                 (SELECT string_agg(tc.constraint_type, ', ') FROM information_schema.key_column_usage k \
                  JOIN information_schema.table_constraints tc ON tc.constraint_name = k.constraint_name AND tc.table_schema = k.table_schema \
                  WHERE k.table_schema = c.table_schema AND k.table_name = c.table_name AND k.column_name = c.column_name) \
                 FROM information_schema.columns c WHERE c.table_schema = {s} AND c.table_name = {t} ORDER BY c.ordinal_position"
            ),
            &["Colonne", "Type", "Null", "Défaut", "Clé"],
        ),
        ("structure", "mssql") => (
            format!(
                "SELECT c.COLUMN_NAME, c.DATA_TYPE + COALESCE('(' + CASE c.CHARACTER_MAXIMUM_LENGTH WHEN -1 THEN 'max' ELSE CAST(c.CHARACTER_MAXIMUM_LENGTH AS varchar(10)) END + ')', ''), \
                 c.IS_NULLABLE, c.COLUMN_DEFAULT, \
                 (SELECT STRING_AGG(tc.CONSTRAINT_TYPE, ', ') FROM INFORMATION_SCHEMA.KEY_COLUMN_USAGE k \
                  JOIN INFORMATION_SCHEMA.TABLE_CONSTRAINTS tc ON tc.CONSTRAINT_NAME = k.CONSTRAINT_NAME AND tc.TABLE_SCHEMA = k.TABLE_SCHEMA \
                  WHERE k.TABLE_SCHEMA = c.TABLE_SCHEMA AND k.TABLE_NAME = c.TABLE_NAME AND k.COLUMN_NAME = c.COLUMN_NAME) \
                 FROM INFORMATION_SCHEMA.COLUMNS c WHERE c.TABLE_SCHEMA = {s} AND c.TABLE_NAME = {t} ORDER BY c.ORDINAL_POSITION"
            ),
            &["Colonne", "Type", "Null", "Défaut", "Clé"],
        ),
        ("structure", _) => (
            format!("SELECT name, type, CASE \"notnull\" WHEN 1 THEN 'NO' ELSE 'YES' END, dflt_value, CASE WHEN pk > 0 THEN 'PRI' ELSE '' END FROM pragma_table_info({t})"),
            &["Colonne", "Type", "Null", "Défaut", "Clé"],
        ),
        ("indexes", "mysql") => (
            format!(
                "SELECT INDEX_NAME, GROUP_CONCAT(COLUMN_NAME ORDER BY SEQ_IN_INDEX SEPARATOR ', '), IF(NON_UNIQUE = 0, 'oui', 'non') \
                 FROM information_schema.STATISTICS WHERE TABLE_SCHEMA = {s} AND TABLE_NAME = {t} GROUP BY INDEX_NAME, NON_UNIQUE ORDER BY 1"
            ),
            &["Index", "Colonnes", "Unique"],
        ),
        ("indexes", "postgres") => (
            format!("SELECT indexname, indexdef FROM pg_indexes WHERE schemaname = {s} AND tablename = {t} ORDER BY 1"),
            &["Index", "Définition"],
        ),
        ("indexes", "mssql") => (
            format!(
                "SELECT i.name, STRING_AGG(col.name, ', ') WITHIN GROUP (ORDER BY ic.key_ordinal), CASE i.is_unique WHEN 1 THEN 'oui' ELSE 'non' END \
                 FROM sys.indexes i JOIN sys.index_columns ic ON ic.object_id = i.object_id AND ic.index_id = i.index_id \
                 JOIN sys.columns col ON col.object_id = ic.object_id AND col.column_id = ic.column_id \
                 WHERE i.object_id = OBJECT_ID({}) AND i.name IS NOT NULL GROUP BY i.name, i.is_unique ORDER BY 1",
                lit(d, &target(d, &schema, &table))
            ),
            &["Index", "Colonnes", "Unique"],
        ),
        ("indexes", _) => (format!("SELECT name, sql FROM sqlite_master WHERE type = 'index' AND tbl_name = {t} ORDER BY 1"), &["Index", "Définition"]),
        _ => return Err("vue inconnue".into()),
    };
    let mut r = run(&app, &id, None, sql, 10_000).await?;
    r.columns = headers.iter().map(|h| h.to_string()).collect();
    Ok(r)
}

// ---------- Commandes : édition des données ----------

/// `schema.table` (SQLite : la table seule).
fn target(d: &str, schema: &str, table: &str) -> String {
    if d == "sqlite" { quote_ident(d, table) } else { format!("{}.{}", quote_ident(d, schema), quote_ident(d, table)) }
}

/// Colonnes de la clé primaire, dans l'ordre. Vide : vue, ou table sans clé (pas d'édition possible).
#[tauri::command]
pub async fn db_primary_key(app: AppHandle, id: String, schema: String, table: String) -> Result<Vec<String>, String> {
    let c = find(&app, &id)?;
    let d = c.driver.as_str();
    let sql = match d {
        "mysql" => format!(
            "SELECT COLUMN_NAME FROM information_schema.KEY_COLUMN_USAGE WHERE TABLE_SCHEMA = {} AND TABLE_NAME = {} AND CONSTRAINT_NAME = 'PRIMARY' ORDER BY ORDINAL_POSITION",
            lit(d, &schema),
            lit(d, &table)
        ),
        "postgres" => format!(
            "SELECT a.attname FROM pg_index i JOIN pg_attribute a ON a.attrelid = i.indrelid AND a.attnum = ANY(i.indkey) \
             WHERE i.indrelid = {}::regclass AND i.indisprimary ORDER BY array_position(i.indkey, a.attnum)",
            lit(d, &target(d, &schema, &table))
        ),
        "mssql" => format!(
            "SELECT k.COLUMN_NAME FROM INFORMATION_SCHEMA.TABLE_CONSTRAINTS tc JOIN INFORMATION_SCHEMA.KEY_COLUMN_USAGE k \
             ON k.CONSTRAINT_NAME = tc.CONSTRAINT_NAME AND k.TABLE_SCHEMA = tc.TABLE_SCHEMA \
             WHERE tc.CONSTRAINT_TYPE = 'PRIMARY KEY' AND tc.TABLE_SCHEMA = {} AND tc.TABLE_NAME = {} ORDER BY k.ORDINAL_POSITION",
            lit(d, &schema),
            lit(d, &table)
        ),
        _ => format!("SELECT name FROM pragma_table_info({}) WHERE pk > 0 ORDER BY pk", lit(d, &table)),
    };
    let r = run(&app, &id, None, sql, 100).await?;
    Ok(r.rows.into_iter().filter_map(|r| r.into_iter().next().flatten()).collect())
}

type Values = Vec<(String, Option<String>)>;

fn value(d: &str, v: &Option<String>) -> String {
    v.as_deref().map_or("NULL".into(), |s| lit(d, s))
}

/// Requêtes d'une modification : (contrôle `COUNT(*)` de la ligne visée, modification).
/// `key` : valeurs d'origine de la ligne (au moins la clé primaire) ; `values` : colonnes à écrire.
fn edit_sql(d: &str, target: &str, pk: &[String], kind: &str, key: &Values, values: &Values) -> Result<(Option<String>, String), String> {
    let set = |vals: &Values, sep: &str| vals.iter().map(|(c, v)| format!("{} = {}", quote_ident(d, c), value(d, v))).collect::<Vec<_>>().join(sep);
    if kind == "insert" {
        if values.is_empty() {
            return Ok((None, if d == "mysql" { format!("INSERT INTO {target} () VALUES ()") } else { format!("INSERT INTO {target} DEFAULT VALUES") }));
        }
        let cols = values.iter().map(|(c, _)| quote_ident(d, c)).collect::<Vec<_>>().join(", ");
        let vals = values.iter().map(|(_, v)| value(d, v)).collect::<Vec<_>>().join(", ");
        return Ok((None, format!("INSERT INTO {target} ({cols}) VALUES ({vals})")));
    }
    if pk.is_empty() {
        return Err("Pas de clé primaire : cette table ne se modifie qu'en SQL".into());
    }
    let mut cond = Vec::new();
    for col in pk {
        match key.iter().find(|(c, _)| c == col) {
            Some((_, Some(v))) if !v.starts_with("(binaire, ") => cond.push((col.clone(), Some(v.clone()))),
            _ => return Err(format!("Valeur de la clé « {col} » inconnue : modifie cette ligne en SQL")),
        }
    }
    let cond = set(&cond, " AND ");
    let count = format!("SELECT COUNT(*) FROM {target} WHERE {cond}");
    match kind {
        "update" if !values.is_empty() => Ok((Some(count), format!("UPDATE {target} SET {} WHERE {cond}", set(values, ", ")))),
        "delete" => Ok((Some(count), format!("DELETE FROM {target} WHERE {cond}"))),
        _ => Err("modification inconnue".into()),
    }
}

/// Modifie des cellules (`update`), ajoute (`insert`) ou supprime (`delete`) une ligne, repérée par sa clé primaire.
/// Refusé en lecture seule. Renvoie le nombre de lignes touchées.
#[tauri::command]
pub async fn db_edit(app: AppHandle, id: String, schema: String, table: String, kind: String, key: Values, values: Values) -> Result<u64, String> {
    let c = find(&app, &id)?;
    if c.read_only {
        return Err("Connexion en lecture seule : désactive l'option dans « Modifier » pour changer les données".into());
    }
    let d = c.driver.as_str();
    let pk = if kind == "insert" { Vec::new() } else { db_primary_key(app.clone(), id.clone(), schema.clone(), table.clone()).await? };
    let (count, sql) = edit_sql(d, &target(d, &schema, &table), &pk, &kind, &key, &values)?;
    if let Some(count) = count {
        let r = run(&app, &id, None, count, 1).await?;
        if r.rows.first().and_then(|r| r.first().cloned().flatten()).as_deref() != Some("1") {
            return Err("Ligne introuvable (modifiée ailleurs ?) : actualise la page".into());
        }
    }
    Ok(run(&app, &id, None, sql, 0).await?.affected)
}

// ---------- Commandes : éditeur SQL, export, dump ----------

#[tauri::command]
pub async fn db_query(app: AppHandle, id: String, schema: Option<String>, sql: String, confirmed: bool) -> Result<QueryResult, String> {
    check(&find(&app, &id)?, &sql, confirmed)?;
    run(&app, &id, schema.as_deref(), sql, MAX_ROWS).await
}

fn csv_field(v: &str) -> String {
    if v.contains([';', '"', '\n', '\r']) { format!("\"{}\"", v.replace('"', "\"\"")) } else { v.to_string() }
}

/// Résultat d'une requête vers un fichier CSV (séparateur `;`, lisible par Excel) ou JSON. Renvoie le chemin.
#[tauri::command]
pub async fn db_export(app: AppHandle, id: String, schema: Option<String>, sql: String, format: String) -> Result<Option<String>, String> {
    check(&find(&app, &id)?, &sql, false)?;
    // Export = lecture : un UPDATE exporté par erreur ne doit rien modifier
    if !statements(&sql).iter().all(|s| is_read(s)) {
        return Err("l'export n'accepte que des requêtes de lecture (SELECT…)".into());
    }
    let r = run(&app, &id, schema.as_deref(), sql, EXPORT_ROWS).await?;
    let content = if format == "json" {
        let rows: Vec<serde_json::Map<String, serde_json::Value>> = r
            .rows
            .iter()
            .map(|row| r.columns.iter().cloned().zip(row.iter().map(|v| v.clone().map_or(serde_json::Value::Null, serde_json::Value::String))).collect())
            .collect();
        serde_json::to_string_pretty(&rows).unwrap()
    } else {
        let mut out = String::from("\u{feff}");
        out += &r.columns.iter().map(|c| csv_field(c)).collect::<Vec<_>>().join(";");
        for row in &r.rows {
            out += "\r\n";
            out += &row.iter().map(|v| v.as_deref().map(csv_field).unwrap_or_default()).collect::<Vec<_>>().join(";");
        }
        out
    };
    let ext = if format == "json" { "json" } else { "csv" };
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app.dialog().file().set_title("Exporter les résultats").set_file_name(format!("export.{ext}")).add_filter(ext.to_uppercase(), &[ext]).blocking_save_file()
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(path) = picked.and_then(|p| p.into_path().ok()) else { return Ok(None) };
    fs::write(&path, content).map_err(|e| e.to_string())?;
    Ok(Some(path.to_string_lossy().to_string()))
}

/// Outil de dump officiel : à côté des MySQL / MariaDB / PostgreSQL connus de Ruche, sinon dans le PATH.
fn dump_tool(driver: &str) -> Option<PathBuf> {
    let (kinds, names): (&[&str], &[&str]) =
        if driver == "mysql" { (&["mysql", "mariadb"], &["mysqldump.exe", "mariadb-dump.exe"]) } else { (&["postgres"], &["pg_dump.exe"]) };
    let dirs = kinds
        .iter()
        .flat_map(|k| services::installs(k))
        .filter_map(|i| Path::new(&i.binary).parent().map(Path::to_path_buf))
        .chain(std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect::<Vec<_>>()).unwrap_or_default());
    let mut found: Vec<PathBuf> = dirs.flat_map(|d| names.iter().map(move |n| d.join(n))).filter(|p| p.is_file()).collect();
    // Le plus récent d'abord : pg_dump doit être au moins de la version du serveur
    found.sort_by_key(|p| std::cmp::Reverse(services::version_key(&p.to_string_lossy())));
    found.into_iter().next()
}

/// Dump `.sql` d'une base : mysqldump / mariadb-dump / pg_dump ; SQLite écrit ici. Renvoie le chemin.
#[tauri::command]
pub async fn db_dump(app: AppHandle, id: String, schema: String) -> Result<Option<String>, String> {
    find(&app, &id)?;
    let app2 = app.clone();
    let name = format!("{schema}.sql");
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app2.dialog().file().set_title("Dump SQL").set_file_name(name).add_filter("SQL", &["sql"]).blocking_save_file().and_then(|p| p.into_path().ok())
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(path) = picked else { return Ok(None) };
    dump_to(&app, &id, Some(&schema), &path, false).await?;
    Ok(Some(path.to_string_lossy().to_string()))
}

/// Dump d'une connexion dans `path`. MySQL : `schema` est la base ; PostgreSQL : le schéma (sinon toute la base).
/// `whole` : base recréée entièrement à la restauration (`--add-drop-database`, `--clean`).
pub(crate) async fn dump_to(app: &AppHandle, id: &str, schema: Option<&str>, path: &Path, whole: bool) -> Result<(), String> {
    let c = find(app, id)?;
    let d = c.driver.clone();
    if d == "mssql" {
        return Err("dump non géré pour SQL Server : utilise SQL Server Management Studio".into());
    }
    if d == "sqlite" {
        let text = sqlite_dump(app, id).await?;
        return fs::write(path, text).map_err(|e| e.to_string());
    }
    let tool = dump_tool(&d).ok_or(if d == "mysql" { "mysqldump introuvable : ajoute MySQL ou MariaDB dans Services" } else { "pg_dump introuvable : ajoute PostgreSQL dans Services" })?;
    if d == "mysql" && schema.is_none() {
        return Err("choisis la base dans la connexion".into());
    }
    let (app, path, schema) = (app.clone(), path.to_path_buf(), schema.map(String::from));
    tauri::async_runtime::spawn_blocking(move || {
        let (host, port) = endpoint(&app, &c)?;
        let password = if c.has_password { secrets::get(&secret_key(&c.id)) } else { None };
        let mut cmd = Command::new(tool);
        if d == "mysql" {
            cmd.arg(format!("--host={host}")).arg(format!("--port={port}")).arg(format!("--user={}", c.user)).args(["--single-transaction", "--routines"]);
            if whole {
                cmd.arg("--add-drop-database");
            }
            cmd.arg(format!("--result-file={}", path.display())).arg("--databases").arg(schema.as_deref().unwrap_or_default());
            // Mot de passe par variable d'environnement : jamais sur la ligne de commande
            if let Some(p) = &password {
                cmd.env("MYSQL_PWD", p);
            }
        } else {
            cmd.arg("-h").arg(&host).arg("-p").arg(port.to_string()).arg("-U").arg(&c.user).arg("--no-password");
            cmd.arg("-d").arg(c.database.as_deref().unwrap_or("postgres")).arg("-f").arg(&path);
            if let Some(s) = &schema {
                cmd.arg("-n").arg(s);
            }
            if whole {
                cmd.args(["--clean", "--if-exists"]);
            }
            if let Some(p) = &password {
                cmd.env("PGPASSWORD", p);
            }
        }
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
        services::win::no_window(&mut cmd);
        let out = cmd.output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            let _ = fs::remove_file(&path);
            return Err(format!("Dump impossible : {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

// ---------- Instantanés : sauvegarde avant une migration ou un test risqué, restaurée en un clic ----------

/// Instantanés gardés par connexion ; les plus anciens sont supprimés.
const SNAPSHOTS: usize = 10;

#[derive(Serialize)]
pub struct Snapshot {
    name: String,
    size: u64,
    /// Secondes Unix.
    time: u64,
}

fn snapshot_dir(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
    find(app, id)?;
    let dir: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("snapshots").join(dir))
}

/// Instantanés d'une connexion, du plus récent au plus ancien.
#[tauri::command(async)]
pub fn db_snapshots(app: AppHandle, id: String) -> Result<Vec<Snapshot>, String> {
    let mut list: Vec<Snapshot> = fs::read_dir(snapshot_dir(&app, &id)?)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok().filter(|m| m.is_file())?;
            let time = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
            Some(Snapshot { name: e.file_name().to_string_lossy().into_owned(), size: m.len(), time })
        })
        .collect();
    list.sort_by_key(|s| std::cmp::Reverse(s.time));
    Ok(list)
}

/// Prend un instantané de la base de la connexion (SQLite : copie du fichier).
#[tauri::command]
pub async fn db_snapshot(app: AppHandle, id: String) -> Result<Vec<Snapshot>, String> {
    let c = find(&app, &id)?;
    // PostgreSQL : toute la base de la connexion (pas de filtre de schéma)
    snapshot(&app, &id, if c.driver == "mysql" { c.database.as_deref() } else { None }).await
}

/// Instantané d'une base (MySQL : `schema`, obligatoire ; PostgreSQL : filtre de schéma facultatif).
pub(crate) async fn snapshot(app: &AppHandle, id: &str, schema: Option<&str>) -> Result<Vec<Snapshot>, String> {
    let (app, id) = (app.clone(), id.to_string());
    let c = find(&app, &id)?;
    let dir = snapshot_dir(&app, &id)?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // Nom unique et triable ; la date affichée vient de la date du fichier
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
    if c.driver == "sqlite" {
        let file = c.file.as_deref().ok_or("fichier SQLite non choisi")?;
        fs::copy(file, dir.join(format!("{stamp}.sqlite"))).map_err(|e| e.to_string())?;
    } else {
        dump_to(&app, &id, schema, &dir.join(format!("{stamp}.sql")), true).await?;
    }
    let list = db_snapshots(app, id)?;
    for old in list.iter().skip(SNAPSHOTS) {
        let _ = fs::remove_file(dir.join(&old.name));
    }
    Ok(list.into_iter().take(SNAPSHOTS).collect())
}

fn snapshot_file(app: &AppHandle, id: &str, name: &str) -> Result<PathBuf, String> {
    let known = db_snapshots(app.clone(), id.to_string())?.iter().any(|s| s.name == name);
    if !known {
        return Err("instantané introuvable".into());
    }
    Ok(snapshot_dir(app, id)?.join(name))
}

#[tauri::command(async)]
pub fn db_snapshot_delete(app: AppHandle, id: String, name: String) -> Result<(), String> {
    fs::remove_file(snapshot_file(&app, &id, &name)?).map_err(|e| e.to_string())
}

/// Bases qu'on peut écraser : locales, sans tunnel SSH, hors lecture seule.
// SQL Server : ni dump ni client en ligne de commande gérés, donc ni instantané, ni restauration, ni import
fn restorable(c: &Connection) -> bool {
    !c.read_only && c.ssh.is_none() && c.driver != "mssql" && (c.driver == "sqlite" || is_local(&c.host))
}

/// Remet la base dans l'état de l'instantané. L'état actuel est d'abord sauvegardé dans un nouvel instantané.
#[tauri::command]
pub async fn db_snapshot_restore(app: AppHandle, id: String, name: String) -> Result<Vec<Snapshot>, String> {
    let c = find(&app, &id)?;
    if !restorable(&c) {
        return Err("restauration réservée aux bases locales, hors lecture seule".into());
    }
    let file = snapshot_file(&app, &id, &name)?;
    let client = sql_client(&c)?;
    db_snapshot(app.clone(), id.clone()).await?;
    disconnect(&app, &id);
    match client {
        // L'instantané MySQL contient DROP DATABASE / CREATE DATABASE / USE : pas de base cible
        Some(client) => exec_file(&app, &c, client, file, None).await.map_err(|e| format!("Restauration impossible : {e}"))?,
        None => fs::copy(&file, c.file.as_deref().unwrap_or_default()).map(|_| ()).map_err(|e| e.to_string())?,
    }
    disconnect(&app, &id);
    db_snapshots(app, id)
}

/// Client en ligne de commande (`mysql`, `mariadb`, `psql`) à côté de l'outil de dump. SQLite : aucun.
fn sql_client(c: &Connection) -> Result<Option<PathBuf>, String> {
    if c.driver == "sqlite" {
        return Ok(None);
    }
    let dump = dump_tool(&c.driver).ok_or("outil de la base introuvable : ajoute le service dans Services")?;
    let names: &[&str] = if c.driver == "mysql" { &["mysql.exe", "mariadb.exe"] } else { &["psql.exe"] };
    Ok(Some(names.iter().map(|n| dump.with_file_name(n)).find(|p| p.is_file()).ok_or("client SQL introuvable à côté de l'outil de dump")?))
}

/// Exécute un fichier .sql avec le client officiel (gère DELIMITER, COPY, procédures…).
/// MySQL : `db` est la base par défaut des requêtes sans `USE`.
async fn exec_file(app: &AppHandle, c: &Connection, client: PathBuf, file: PathBuf, db: Option<String>) -> Result<(), String> {
    let (app, c) = (app.clone(), c.clone());
    tauri::async_runtime::spawn_blocking(move || {
        let (host, port) = endpoint(&app, &c)?;
        let password = if c.has_password { secrets::get(&secret_key(&c.id)) } else { None };
        let mut cmd = Command::new(client);
        if c.driver == "mysql" {
            cmd.arg(format!("--host={host}")).arg(format!("--port={port}")).arg(format!("--user={}", c.user)).arg("--default-character-set=utf8mb4");
            if let Some(db) = &db {
                cmd.arg(format!("--database={db}"));
            }
            cmd.stdin(fs::File::open(&file).map_err(|e| e.to_string())?);
            // Mot de passe par variable d'environnement : jamais sur la ligne de commande
            if let Some(p) = &password {
                cmd.env("MYSQL_PWD", p);
            }
        } else {
            cmd.arg("-h").arg(&host).arg("-p").arg(port.to_string()).arg("-U").arg(&c.user).arg("--no-password");
            cmd.arg("-d").arg(c.database.as_deref().unwrap_or("postgres")).args(["-v", "ON_ERROR_STOP=1", "-q", "-f"]).arg(&file);
            cmd.stdin(Stdio::null());
            if let Some(p) = &password {
                cmd.env("PGPASSWORD", p);
            }
        }
        cmd.stdout(Stdio::null()).stderr(Stdio::piped());
        services::win::no_window(&mut cmd);
        let out = cmd.output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Importe un fichier .sql (celui d'un prof, d'un camarade…) dans une base locale hors lecture seule.
/// Fichier : celui déposé sur la fenêtre (`dropped`), sinon choisi ici. Instantané de la base pris avant.
/// Renvoie le nom du fichier importé, `None` si le choix est annulé.
#[tauri::command]
pub async fn db_import(app: AppHandle, id: String, schema: String, dropped: Option<usize>) -> Result<Option<String>, String> {
    let c = find(&app, &id)?;
    if !restorable(&c) {
        return Err("import réservé aux bases locales, hors lecture seule".into());
    }
    let file = match dropped {
        Some(i) => Some(crate::drop::dropped_path(&app, i, "sql")?),
        None => {
            let app2 = app.clone();
            tauri::async_runtime::spawn_blocking(move || app2.dialog().file().set_title("Importer un fichier SQL").add_filter("SQL", &["sql"]).blocking_pick_file().and_then(|p| p.into_path().ok()))
                .await
                .map_err(|e| e.to_string())?
        }
    };
    let Some(file) = file else { return Ok(None) };
    let client = sql_client(&c)?;
    snapshot(&app, &id, (c.driver == "mysql").then_some(schema.as_str())).await?;
    disconnect(&app, &id);
    match client {
        Some(client) => exec_file(&app, &c, client, file.clone(), (c.driver == "mysql").then_some(schema)).await,
        None => {
            let sql = fs::read_to_string(&file).map_err(|e| e.to_string())?;
            run(&app, &id, None, sql, 0).await.map(|_| ())
        }
    }
    .map_err(|e| format!("Import interrompu (instantané pris avant) : {e}"))?;
    disconnect(&app, &id);
    Ok(file.file_name().map(|n| n.to_string_lossy().to_string()))
}

/// Copie une base (souvent distante, lue seulement) dans une connexion locale du même moteur : dump de la source,
/// instantané de la cible s'il y a déjà quelque chose à écraser, puis exécution du dump dans la cible.
/// MySQL : la base garde son nom ; PostgreSQL : le schéma va dans la base de la connexion cible.
#[tauri::command]
pub async fn db_copy_to_local(app: AppHandle, source: String, schema: String, target: String) -> Result<(), String> {
    let (src, dst) = (find(&app, &source)?, find(&app, &target)?);
    if !restorable(&dst) {
        return Err("la cible doit être une base locale, hors lecture seule".into());
    }
    if src.driver != dst.driver || !matches!(src.driver.as_str(), "mysql" | "postgres") {
        return Err("copie possible entre deux bases MySQL ou deux bases PostgreSQL".into());
    }
    if source == target {
        return Err("choisis une autre connexion comme cible".into());
    }
    let client = sql_client(&dst)?.ok_or("client SQL introuvable")?;
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("copy-tmp");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(format!("{}.sql", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis()));
    let done = async {
        // Dump complet (DROP puis CREATE) : la cible devient une copie exacte
        dump_to(&app, &source, Some(&schema), &file, true).await?;
        let exists = if dst.driver == "mysql" {
            !run(&app, &target, None, format!("SHOW DATABASES LIKE {}", lit("mysql", &schema)), 10).await?.rows.is_empty()
        } else {
            true
        };
        if exists {
            snapshot(&app, &target, Some(&schema)).await.map_err(|e| format!("instantané de la base locale impossible, rien n'est écrasé : {e}"))?;
        }
        disconnect(&app, &target);
        exec_file(&app, &dst, client, file.clone(), None).await
    }
    .await;
    // Le dump contient les données : jamais gardé
    let _ = fs::remove_file(&file);
    disconnect(&app, &target);
    done.map_err(|e| format!("Copie interrompue : {e}"))
}

/// Dump SQLite : schéma de sqlite_master, puis les lignes en littéraux SQL (`quote()` garde les blobs).
async fn sqlite_dump(app: &AppHandle, id: &str) -> Result<String, String> {
    let objects = run(app, id, None, "SELECT type, name, sql FROM sqlite_master WHERE sql IS NOT NULL AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' ORDER BY type = 'table' DESC, name".into(), 100_000).await?;
    let mut out = String::from("PRAGMA foreign_keys = OFF;\nBEGIN TRANSACTION;\n");
    for o in &objects.rows {
        let (kind, name, sql) = (o[0].as_deref().unwrap_or_default(), o[1].clone().unwrap_or_default(), o[2].clone().unwrap_or_default());
        out += &format!("{sql};\n");
        if kind != "table" {
            continue;
        }
        let cols = run(app, id, None, format!("SELECT name FROM pragma_table_info({})", lit("sqlite", &name)), 10_000).await?;
        let exprs: Vec<String> = cols.rows.iter().filter_map(|r| r[0].as_deref()).map(|c| format!("quote({})", quote_ident("sqlite", c))).collect();
        if exprs.is_empty() {
            continue;
        }
        let rows = run(app, id, None, format!("SELECT {} FROM {}", exprs.join(", "), quote_ident("sqlite", &name)), usize::MAX).await?;
        for r in rows.rows {
            let values: Vec<String> = r.into_iter().map(|v| v.unwrap_or_else(|| "NULL".into())).collect();
            out += &format!("INSERT INTO {} VALUES ({});\n", quote_ident("sqlite", &name), values.join(", "));
        }
    }
    out += "COMMIT;\n";
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_databases() {
        let dir = Path::new(r"C:\dev\app");
        let v = env_vars("# x\nDATABASE_URL=\"mysql://root:p%40ss@localhost:3307/shop?serverVersion=8\"\n");
        let (c, pw) = env_connection(&v, dir).unwrap();
        assert_eq!((c.driver.as_str(), c.host.as_str(), c.port, c.user.as_str(), c.database.as_deref()), ("mysql", "127.0.0.1", 3307, "root", Some("shop")));
        assert_eq!(pw.as_deref(), Some("p@ss"));
        assert!(!c.read_only);

        let v = env_vars("DB_CONNECTION=pgsql\nDB_HOST=db.example.com\nDB_DATABASE=app\nDB_USERNAME=u\nDB_PASSWORD='s3cret' # mdp\n");
        let (c, pw) = env_connection(&v, dir).unwrap();
        assert_eq!((c.driver.as_str(), c.port, pw.as_deref()), ("postgres", 5432, Some("s3cret")));
        assert!(c.read_only);

        let v = env_vars("DATABASE_URL=\"sqlite:///%kernel.project_dir%/var/data.db\"");
        let (c, _) = env_connection(&v, dir).unwrap();
        assert_eq!(c.file.as_deref(), Some(r"C:\dev\app/var/data.db"));

        assert!(env_connection(&env_vars("APP_ENV=dev"), dir).is_none());
    }

    #[test]
    fn split_and_comments() {
        assert_eq!(statements("SELECT 1; -- note ; ici\nSELECT ';' /* ; */ ;"), vec!["SELECT 1", "SELECT ';'"]);
    }

    #[test]
    fn guards() {
        let mut c = Connection {
            id: "x".into(),
            name: "x".into(),
            driver: "mysql".into(),
            host: "db.example.com".into(),
            port: 3306,
            user: "u".into(),
            database: None,
            file: None,
            ssh: None,
            read_only: true,
            profile_ids: vec!["ecole".into()],
            has_password: false,
        };
        assert!(check(&c, "SELECT * FROM t; SHOW TABLES", false).is_ok());
        assert!(check(&c, "UPDATE t SET a = 1 WHERE id = 2", false).unwrap_err().contains("lecture seule"));
        assert!(check(&c, "SET SESSION TRANSACTION READ WRITE", false).is_err());
        c.read_only = false;
        assert!(check(&c, "UPDATE t SET a = 1 WHERE id = 2", false).is_ok());
        assert_eq!(check(&c, "delete from t", false).unwrap_err(), "CONFIRM:DELETE sans WHERE (toutes les lignes)");
        assert!(check(&c, "DROP TABLE t", false).unwrap_err().starts_with("CONFIRM:DROP"));
        assert!(check(&c, "DROP TABLE t", true).is_ok());
        assert!(check(&c, "-- rien", false).is_err());
    }

    #[test]
    fn names() {
        assert!(valid_name("db.example.com") && valid_name("192.168.1.10") && valid_name("::1"));
        assert!(!valid_name("-oProxyCommand=calc") && !valid_name("a b") && !valid_name(""));
        assert_eq!(quote_ident("mysql", "a`b"), "`a``b`");
        assert_eq!(lit("mysql", r"o'\x"), r"'o''\\x'");
        assert_eq!(quote_ident("mssql", "a]b"), "[a]]b]");
        assert_eq!(lit("mssql", r"o'\x"), r"N'o''\x'");
    }

    /// Base SQLite réelle : tables, structure, données, dump.
    #[test]
    fn sqlite_end_to_end() {
        tauri::async_runtime::block_on(async {
            let path = std::env::temp_dir().join(format!("ruche-db-{}.sqlite", std::process::id()));
            let _ = fs::remove_file(&path);
            let o = SqliteConnectOptions::new().filename(&path).create_if_missing(true);
            let pool = SqlitePoolOptions::new().max_connections(1).connect_with(o).await.unwrap();
            let mut conn = pool.acquire().await.unwrap();
            let r = collect!(&mut *conn, "CREATE TABLE t (id INTEGER PRIMARY KEY, nom TEXT, b BLOB); INSERT INTO t VALUES (1, 'a', x'00ff'), (2, NULL, NULL); SELECT * FROM t".to_string(), 10);
            assert_eq!(r.columns, vec!["id", "nom", "b"]);
            assert_eq!(r.rows[0][..2], [Some("1".into()), Some("a".into())]);
            assert_eq!(r.rows[1], vec![Some("2".into()), None, None]);
            assert_eq!(r.affected, 2);
            let q = collect!(&mut *conn, "SELECT quote(b) FROM t WHERE id = 1".to_string(), 10);
            assert_eq!(q.rows[0][0].as_deref(), Some("X'00FF'"));

            // Édition sans SQL : la clé arrive en texte, comme affichée
            let pk = vec!["id".to_string()];
            let s = |v: &str| Some(v.to_string());
            let key = vec![("id".into(), s("2")), ("nom".into(), None)];
            let (count, sql) = edit_sql("sqlite", "\"t\"", &pk, "update", &key, &vec![("nom".into(), s("l'été"))]).unwrap();
            assert_eq!(collect!(&mut *conn, count.unwrap(), 1).rows[0][0].as_deref(), Some("1"));
            assert_eq!(collect!(&mut *conn, sql, 1).affected, 1);
            let (_, sql) = edit_sql("sqlite", "\"t\"", &pk, "insert", &key, &vec![("nom".into(), s("x"))]).unwrap();
            collect!(&mut *conn, sql, 1);
            let (_, sql) = edit_sql("sqlite", "\"t\"", &pk, "delete", &vec![("id".into(), s("1"))], &vec![]).unwrap();
            collect!(&mut *conn, sql, 1);
            let r = collect!(&mut *conn, "SELECT id, nom FROM t ORDER BY id".to_string(), 10);
            assert_eq!(r.rows, vec![vec![s("2"), s("l'été")], vec![s("3"), s("x")]]);
            assert!(edit_sql("sqlite", "t", &[], "delete", &key, &vec![]).is_err());
            assert!(edit_sql("sqlite", "t", &pk, "delete", &vec![("id".into(), s("(binaire, 2 octets)"))], &vec![]).is_err());
            drop(conn);
            pool.close().await;
            let _ = fs::remove_file(&path);
            Ok::<(), String>(())
        })
        .unwrap();
    }
}

// ---------- Statut (point vert / gris) ----------

/// Le serveur répond-il ? Simple connexion TCP (pas d'identifiants) vers la base, ou vers le serveur SSH s'il y a un
/// tunnel ; SQLite : le fichier existe. Toutes les adresses de l'hôte sont essayées (localhost = ::1 puis 127.0.0.1).
fn reachable(c: &Connection) -> bool {
    use std::net::ToSocketAddrs;
    if c.driver == "sqlite" {
        return c.file.as_deref().is_some_and(|f| Path::new(f).is_file());
    }
    let (host, port) = match &c.ssh {
        Some(s) => (s.host.as_str(), s.port),
        None => (c.host.as_str(), c.port),
    };
    (host, port).to_socket_addrs().is_ok_and(|mut addrs| addrs.any(|a| TcpStream::connect_timeout(&a, Duration::from_millis(1200)).is_ok()))
}

/// Statut de chaque connexion (id → joignable), vérifié en parallèle.
#[tauri::command(async)]
pub fn db_status(app: AppHandle) -> HashMap<String, bool> {
    let list = load(&app).unwrap_or_default();
    std::thread::scope(|s| {
        let handles: Vec<_> = list.iter().map(|c| s.spawn(move || (c.id.clone(), reachable(c)))).collect();
        handles.into_iter().filter_map(|h| h.join().ok()).collect()
    })
}

#[cfg(test)]
mod status_tests {
    use super::*;

    #[test]
    fn reachable_by_tcp() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let mut c: Connection = serde_json::from_value(serde_json::json!({
            "id": "t", "name": "t", "driver": "mysql", "host": "localhost", "port": port,
            "database": null, "file": null, "ssh": null, "readOnly": false, "profileIds": []
        }))
        .unwrap();
        assert!(reachable(&c));
        drop(l);
        assert!(!reachable(&c));
        c.driver = "sqlite".into();
        c.file = Some(std::env::current_exe().unwrap().to_string_lossy().into());
        assert!(reachable(&c));
    }
}
