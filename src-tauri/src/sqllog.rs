//! Requêtes SQL du projet en cours : journal des requêtes lentes du MySQL / MariaDB local avec un seuil de 0 s
//! (`long_query_time = 0` : toutes les requêtes, avec leur durée et le nombre de lignes), écrit dans `sqllog/`
//! du dossier de données et lu toutes les 2 s. Réglages d'origine du serveur remis à l'arrêt et à la fermeture.
//! Une page PHP = une connexion = un numéro de connexion : la même forme de requête 5 fois ou plus dans une
//! connexion est signalée (problème N+1).

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::{databases, projects};

const KEEP: usize = 400;
/// Journal arrêté au-delà (projet qui boucle sur la base).
const MAX_FILE: u64 = 200 * 1024 * 1024;

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Query {
    time: String,
    /// Numéro de connexion MySQL (une page ou une commande PHP).
    thread: u64,
    db: Option<String>,
    ms: f64,
    rows: u64,
    sql: String,
}

struct Running {
    project: String,
    connection: String,
    file: PathBuf,
    offset: u64,
    db: Option<String>,
    /// Base courante d'après les `use x;` du journal (MySQL ne la répète pas).
    current_db: Option<String>,
    /// Réglages d'origine : slow_query_log, slow_query_log_file, long_query_time, log_output.
    before: [String; 4],
    queries: VecDeque<Query>,
    /// Ligne incomplète (écriture en cours) gardée pour la lecture suivante.
    partial: String,
}

static RUNNING: LazyLock<Mutex<Option<Running>>> = LazyLock::new(Default::default);

/// Entrées complètes du texte du journal ; `current_db` suivi d'une entrée à l'autre.
fn parse(text: &str, current_db: &mut Option<String>) -> Vec<Query> {
    let mut out = Vec::new();
    let mut q: Option<Query> = None;
    let mut time = String::new();
    let flush = |q: &mut Option<Query>, out: &mut Vec<Query>| {
        if let Some(mut e) = q.take() {
            e.sql = e.sql.trim().trim_end_matches(';').trim().to_string();
            if !e.sql.is_empty() {
                out.push(e);
            }
        }
    };
    for line in text.lines() {
        if let Some(t) = line.strip_prefix("# Time: ") {
            flush(&mut q, &mut out);
            time = t.trim().to_string();
        } else if line.starts_with("# User@Host:") || line.starts_with("# Thread_id:") {
            if line.starts_with("# User@Host:") || q.as_ref().is_some_and(|e| !e.sql.is_empty()) {
                flush(&mut q, &mut out);
            }
            let e = q.get_or_insert_with(|| Query { time: time.clone(), db: current_db.clone(), ..Default::default() });
            let field = |name: &str| line.split(name).nth(1).and_then(|r| r.split_whitespace().next()).map(String::from);
            if let Some(id) = field("Id:").or_else(|| field("Thread_id:")).and_then(|v| v.parse().ok()) {
                e.thread = id;
            }
            if let Some(schema) = field("Schema:").filter(|s| !s.is_empty()) {
                *current_db = Some(schema.clone());
                e.db = Some(schema);
            }
        } else if let Some(rest) = line.strip_prefix("# Query_time:") {
            if let Some(e) = q.as_mut() {
                e.ms = rest.split_whitespace().next().and_then(|v| v.parse::<f64>().ok()).map_or(0.0, |s| (s * 1_000_000.0).round() / 1000.0);
                e.rows = line.split("Rows_sent:").nth(1).and_then(|r| r.split_whitespace().next()).and_then(|v| v.parse().ok()).unwrap_or(0);
            }
        } else if line.starts_with('#') {
            continue;
        } else if let Some(e) = q.as_mut() {
            let l = line.trim();
            if let Some(db) = l.strip_prefix("use ").and_then(|d| d.strip_suffix(';')).filter(|_| e.sql.is_empty()) {
                let db = db.trim_matches('`').to_string();
                *current_db = Some(db.clone());
                e.db = Some(db);
            } else if !(e.sql.is_empty() && l.starts_with("SET timestamp=")) {
                if !e.sql.is_empty() {
                    e.sql.push('\n');
                }
                e.sql.push_str(line);
            }
        }
    }
    flush(&mut q, &mut out);
    out
}

/// Forme d'une requête : valeurs remplacées par `?`, `IN (?, ?)` réduit, espaces normalisés.
fn shape(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len());
    let mut chars = sql.chars().peekable();
    let mut prev_word = false;
    while let Some(c) = chars.next() {
        match c {
            '\'' | '"' => {
                let mut escaped = false;
                for n in chars.by_ref() {
                    if escaped {
                        escaped = false;
                    } else if n == '\\' {
                        escaped = true;
                    } else if n == c {
                        break;
                    }
                }
                out.push('?');
                prev_word = false;
            }
            '0'..='9' if !prev_word => {
                while chars.peek().is_some_and(|n| n.is_ascii_digit() || *n == '.') {
                    chars.next();
                }
                out.push('?');
            }
            c if c.is_whitespace() => {
                if !out.ends_with(' ') {
                    out.push(' ');
                }
                prev_word = false;
            }
            c => {
                prev_word = c.is_alphanumeric() || c == '_' || c == '`';
                out.push(c);
            }
        }
    }
    let mut s = out.trim().to_string();
    while let Some(i) = s.find("?, ?").or_else(|| s.find("?,?")) {
        let len = if s[i..].starts_with("?, ?") { 4 } else { 3 };
        s.replace_range(i..i + len, "?");
    }
    s
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Repeated {
    thread: u64,
    count: usize,
    example: String,
}

/// Même forme de requête 5 fois ou plus dans une même connexion (boucle qui interroge la base à chaque tour).
fn repeated<'a>(queries: impl IntoIterator<Item = &'a Query>) -> Vec<Repeated> {
    let mut counts: HashMap<(u64, String), (usize, &str)> = HashMap::new();
    for q in queries {
        let e = counts.entry((q.thread, shape(&q.sql))).or_insert((0, &q.sql));
        e.0 += 1;
    }
    let mut out: Vec<Repeated> = counts.into_iter().filter(|(_, (n, _))| *n >= 5).map(|((thread, _), (count, ex))| Repeated { thread, count, example: ex.to_string() }).collect();
    out.sort_by(|a, b| b.count.cmp(&a.count));
    out
}

/// Requêtes du texte d'un journal pour la base `db` (toutes si None) ; pour `ruche agent queries`.
pub(crate) fn parse_for(text: &str, db: Option<&str>) -> Vec<Query> {
    parse(text, &mut None).into_iter().filter(|q| db.is_none() || q.db.as_deref() == db).collect()
}

pub(crate) fn repeated_in(queries: &[Query]) -> Vec<Repeated> {
    repeated(queries)
}

async fn exec(app: &AppHandle, id: &str, sql: String) -> Result<Vec<Option<String>>, String> {
    let r = databases::run(app, id, None, sql, 1).await?;
    Ok(r.rows.into_iter().next().unwrap_or_default())
}

/// Lance le journal des requêtes sur le serveur de la base liée au projet (MySQL / MariaDB local).
#[tauri::command]
pub async fn sql_log_start(app: AppHandle, id: String) -> Result<(), String> {
    let p = projects::find(&app, &id)?;
    let cid = p.database.ok_or("aucune base liée au projet (fiche projet > Base de données)")?;
    let c = databases::find(&app, &cid)?;
    if c.driver != "mysql" || c.ssh.is_some() || !databases::is_local(&c.host) || c.read_only {
        return Err("journal des requêtes : connexion MySQL / MariaDB locale, hors lecture seule".into());
    }
    sql_log_stop(app.clone()).await?;
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("sqllog");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join("queries.log");
    let _ = fs::remove_file(&file);
    let path = file.to_string_lossy().replace('\\', "/");
    if path.contains('\'') {
        return Err("chemin du dossier de données inattendu".into());
    }
    let before = exec(&app, &cid, "SELECT @@global.slow_query_log, @@global.slow_query_log_file, @@global.long_query_time, @@global.log_output".into()).await?;
    let before: [String; 4] = std::array::from_fn(|i| before.get(i).cloned().flatten().unwrap_or_default());
    for sql in [format!("SET GLOBAL slow_query_log_file = '{path}'"), "SET GLOBAL long_query_time = 0".into(), "SET GLOBAL log_output = 'FILE'".into(), "SET GLOBAL slow_query_log = 'ON'".into()] {
        exec(&app, &cid, sql).await.map_err(|e| format!("{e} (droit SUPER ou SYSTEM_VARIABLES_ADMIN requis)"))?;
    }
    *RUNNING.lock().unwrap() = Some(Running { project: id, connection: cid, file, offset: 0, db: c.database, current_db: None, before, queries: VecDeque::new(), partial: String::new() });
    Ok(())
}

/// Remet les réglages d'origine du serveur et supprime le journal.
#[tauri::command]
pub async fn sql_log_stop(app: AppHandle) -> Result<(), String> {
    let Some(r) = RUNNING.lock().unwrap().take() else { return Ok(()) };
    let [on, file, time, output] = r.before;
    let quote = |v: &str| v.replace('\\', "\\\\").replace('\'', "\\'");
    let mut sqls = vec![format!("SET GLOBAL slow_query_log = '{}'", if on == "1" { "ON" } else { "OFF" })];
    if !file.is_empty() {
        sqls.push(format!("SET GLOBAL slow_query_log_file = '{}'", quote(&file)));
    }
    if time.parse::<f64>().is_ok() {
        sqls.push(format!("SET GLOBAL long_query_time = {time}"));
    }
    if !output.is_empty() {
        sqls.push(format!("SET GLOBAL log_output = '{}'", quote(&output)));
    }
    let mut first_err = None;
    for sql in sqls {
        if let Err(e) = exec(&app, &r.connection, sql).await {
            first_err.get_or_insert(e);
        }
    }
    let _ = fs::remove_file(&r.file);
    first_err.map_or(Ok(()), Err)
}

/// Fermeture de Ruche : le serveur ne doit pas continuer à tout journaliser.
pub fn stop_on_exit(app: &AppHandle) {
    if RUNNING.lock().unwrap().is_some() {
        let app = app.clone();
        let _ = tauri::async_runtime::block_on(async move { tokio::time::timeout(std::time::Duration::from_secs(5), sql_log_stop(app)).await });
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SqlLogState {
    project: Option<String>,
    queries: Vec<Query>,
    repeated: Vec<Repeated>,
    /// Journal arrêté seul (trop gros).
    error: Option<String>,
}

/// Lit la suite du journal ; requêtes de la base du projet (les plus récentes en dernier).
#[tauri::command]
pub async fn sql_log_state(app: AppHandle) -> SqlLogState {
    let mut too_big = false;
    let state = {
        let mut guard = RUNNING.lock().unwrap();
        let Some(r) = guard.as_mut() else { return SqlLogState { project: None, queries: Vec::new(), repeated: Vec::new(), error: None } };
        if let Ok(mut f) = fs::File::open(&r.file) {
            let len = f.metadata().map(|m| m.len()).unwrap_or(0);
            too_big = len > MAX_FILE;
            if len > r.offset && f.seek(SeekFrom::Start(r.offset)).is_ok() {
                let mut buf = Vec::new();
                let _ = f.take(8 * 1024 * 1024).read_to_end(&mut buf);
                r.offset += buf.len() as u64;
                let mut text = std::mem::take(&mut r.partial) + &String::from_utf8_lossy(&buf);
                // Dernière entrée peut-être incomplète : gardée jusqu'au prochain en-tête
                if let Some(i) = text.rfind("\n# Time:").or_else(|| text.rfind("\n# User@Host:")).or_else(|| text.rfind("\n# Thread_id:")) {
                    r.partial = text.split_off(i + 1);
                }
                for q in parse(&text, &mut r.current_db) {
                    if r.db.is_none() || q.db == r.db {
                        r.queries.push_back(q);
                    }
                }
                while r.queries.len() > KEEP {
                    r.queries.pop_front();
                }
            }
        }
        SqlLogState { project: Some(r.project.clone()), queries: r.queries.iter().cloned().collect(), repeated: repeated(&r.queries), error: None }
    };
    if too_big {
        let _ = sql_log_stop(app).await;
        return SqlLogState { project: None, error: Some("journal arrêté : plus de 200 Mo de requêtes".into()), ..state };
    }
    state
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mysql_log() {
        let text = "C:\\mysql\\bin\\mysqld.exe, Version: 8.0.31. started with:\nTCP Port: 3306, Named Pipe: (null)\nTime                 Id Command    Argument\n# Time: 2026-11-29T10:00:00.123456Z\n# User@Host: root[root] @ localhost [127.0.0.1]  Id:    12\n# Query_time: 0.001500  Lock_time: 0.000010 Rows_sent: 3  Rows_examined: 3\nuse shop;\nSET timestamp=1795947863;\nSELECT *\nFROM product;\n# Time: 2026-11-29T10:00:00.200000Z\n# User@Host: root[root] @ localhost [127.0.0.1]  Id:    12\n# Query_time: 0.000200  Lock_time: 0.000000 Rows_sent: 1  Rows_examined: 1\nSET timestamp=1795947863;\nSELECT * FROM category WHERE id = 4;\n";
        let mut db = None;
        let q = parse(text, &mut db);
        assert_eq!(q.len(), 2);
        assert_eq!((q[0].thread, q[0].db.as_deref(), q[0].rows, q[0].sql.as_str()), (12, Some("shop"), 3, "SELECT *\nFROM product"));
        assert_eq!(q[0].ms, 1.5);
        assert_eq!((q[1].db.as_deref(), q[1].sql.as_str()), (Some("shop"), "SELECT * FROM category WHERE id = 4"));
    }

    #[test]
    fn mariadb_log() {
        let text = "# Time: 261129 10:00:00\n# User@Host: root[root] @ localhost [127.0.0.1]\n# Thread_id: 8  Schema: shop  QC_hit: No\n# Query_time: 0.000300  Lock_time: 0.000100  Rows_sent: 2  Rows_examined: 2\n# Rows_affected: 0  Bytes_sent: 120\nSET timestamp=1795947863;\nSELECT 1;\n";
        let q = parse(text, &mut None);
        assert_eq!((q[0].thread, q[0].db.as_deref(), q[0].rows, q[0].sql.as_str()), (8, Some("shop"), 2, "SELECT 1"));
    }

    #[test]
    fn n_plus_one() {
        assert_eq!(shape("SELECT * FROM t2 WHERE id = 42 AND name = 'a\\'b'"), "SELECT * FROM t2 WHERE id = ? AND name = ?");
        assert_eq!(shape("SELECT * FROM t WHERE id IN (1, 2, 3)"), "SELECT * FROM t WHERE id IN (?)");
        let qs: VecDeque<Query> = (0..6).map(|i| Query { thread: 3, sql: format!("SELECT * FROM author WHERE id = {i}"), ..Default::default() }).chain([Query { thread: 4, sql: "SELECT 1".into(), ..Default::default() }]).collect();
        let r = repeated(&qs);
        assert_eq!((r.len(), r[0].thread, r[0].count), (1, 3, 6));
    }
}
