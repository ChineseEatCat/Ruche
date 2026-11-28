//! SQL Server (§6.13) : sqlx ne le gère plus, client TDS `tiberius`.
//!
//! Une connexion par base (pas de pool : un utilisateur, des requêtes l'une après l'autre). Utilisateur vide :
//! authentification Windows (SQL Server Express installé en local). Chiffrement si le serveur le permet ;
//! certificat auto-signé accepté seulement pour un serveur local.
//! Non géré pour SQL Server : dump, instantanés, import `.sql`, données de test (outils propres à MySQL / PostgreSQL).

use std::sync::Arc;

use futures_util::TryStreamExt;
use tauri::async_runtime::Mutex;
use tiberius::{AuthMethod, Client, ColumnData, Config, EncryptionLevel, QueryItem};
use tokio::net::TcpStream;
use tokio_util::compat::{Compat, TokioAsyncWriteCompatExt};

use super::QueryResult;

pub(super) type Conn = Arc<Mutex<Client<Compat<TcpStream>>>>;

pub(super) async fn connect(host: &str, port: u16, user: &str, password: Option<&str>, database: Option<&str>, local: bool) -> Result<Conn, String> {
    let mut config = Config::new();
    config.host(host);
    config.port(port);
    config.application_name("Ruche");
    config.authentication(if user.is_empty() { AuthMethod::Integrated } else { AuthMethod::sql_server(user, password.unwrap_or_default()) });
    if let Some(db) = database {
        config.database(db);
    }
    config.encryption(EncryptionLevel::On);
    if local {
        config.trust_cert();
    }
    let tcp = tokio::time::timeout(std::time::Duration::from_secs(10), TcpStream::connect(config.get_addr()))
        .await
        .map_err(|_| "Connexion impossible (délai dépassé)".to_string())?
        .map_err(|e| format!("Connexion impossible : {e}"))?;
    let _ = tcp.set_nodelay(true);
    let client = Client::connect(config, tcp.compat_write()).await.map_err(err)?;
    Ok(Arc::new(Mutex::new(client)))
}

fn err(e: tiberius::error::Error) -> String {
    match e {
        tiberius::error::Error::Server(t) => t.message().to_string(),
        other => other.to_string(),
    }
}

/// Exécute `sql`. Lecture : dernier jeu de lignes (au plus `max`). Écriture : total des lignes modifiées.
pub(super) async fn run(conn: &Conn, sql: String, max: usize, read: bool) -> Result<QueryResult, String> {
    let mut client = conn.lock().await;
    let mut out = QueryResult::default();
    if !read {
        let r = client.execute(sql, &[]).await.map_err(err)?;
        out.affected = r.rows_affected().iter().sum();
        return Ok(out);
    }
    let mut stream = client.simple_query(sql).await.map_err(err)?;
    while let Some(item) = stream.try_next().await.map_err(err)? {
        match item {
            QueryItem::Metadata(meta) => {
                out.columns = meta.columns().iter().map(|c| c.name().to_string()).collect();
                out.rows.clear();
                out.truncated = false;
            }
            QueryItem::Row(row) => {
                if out.rows.len() >= max {
                    out.truncated = true;
                    continue;
                }
                out.rows.push(row.into_iter().map(text).collect());
            }
        }
    }
    Ok(out)
}

/// Date civile depuis un nombre de jours avant / après l'époque Unix, plus des secondes dans la journée.
fn civil(unix_days: i64, secs: f64, digits: usize) -> String {
    let whole = secs.floor() as i64;
    let base = super::fake::datetime(unix_days * 86_400 + whole);
    if digits == 0 {
        return base;
    }
    let scale = 10u64.pow(digits as u32);
    let frac = ((secs.fract() * scale as f64).round() as u64).min(scale - 1);
    format!("{base}.{frac:0digits$}")
}

/// 0001-01-01 et 1900-01-01 en jours depuis 1970-01-01.
const DAY_1: i64 = -719_162;
const DAY_1900: i64 = -25_567;

/// Valeur affichable d'une cellule (texte, NULL, taille d'un binaire).
fn text(v: ColumnData<'static>) -> Option<String> {
    let time = |t: tiberius::time::Time| t.increments() as f64 / 10f64.powi(t.scale() as i32);
    match v {
        ColumnData::U8(x) => x.map(|x| x.to_string()),
        ColumnData::I16(x) => x.map(|x| x.to_string()),
        ColumnData::I32(x) => x.map(|x| x.to_string()),
        ColumnData::I64(x) => x.map(|x| x.to_string()),
        ColumnData::F32(x) => x.map(|x| x.to_string()),
        ColumnData::F64(x) => x.map(|x| x.to_string()),
        ColumnData::Bit(x) => x.map(|x| u8::from(x).to_string()),
        ColumnData::String(x) => x.map(|x| x.into_owned()),
        ColumnData::Guid(x) => x.map(|x| x.to_string().to_uppercase()),
        ColumnData::Binary(x) => x.map(|b| format!("(binaire, {} octets)", b.len())),
        ColumnData::Numeric(x) => x.map(|x| x.to_string()),
        ColumnData::Xml(x) => x.map(|x| x.to_string()),
        ColumnData::DateTime(x) => x.map(|d| civil(DAY_1900 + d.days() as i64, d.seconds_fragments() as f64 / 300.0, 3)),
        ColumnData::SmallDateTime(x) => x.map(|d| civil(DAY_1900 + d.days() as i64, d.seconds_fragments() as f64 * 60.0, 0)),
        ColumnData::Date(x) => x.map(|d| civil(DAY_1 + d.days() as i64, 0.0, 0)[..10].to_string()),
        ColumnData::Time(x) => x.map(|t| {
            let digits = t.scale() as usize;
            civil(0, time(t), digits)[11..].to_string()
        }),
        ColumnData::DateTime2(x) => x.map(|d| civil(DAY_1 + d.date().days() as i64, time(d.time()), d.time().scale() as usize)),
        ColumnData::DateTimeOffset(x) => x.map(|d| {
            let dt = d.datetime2();
            let off = d.offset();
            // DATETIMEOFFSET est stocké en UTC : heure locale = UTC + décalage
            let secs = time(dt.time()) + off as f64 * 60.0;
            let days = DAY_1 + dt.date().days() as i64 + secs.div_euclid(86_400.0) as i64;
            let sign = if off < 0 { '-' } else { '+' };
            format!("{} {sign}{:02}:{:02}", civil(days, secs.rem_euclid(86_400.0), dt.time().scale() as usize), off.abs() / 60, off.abs() % 60)
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiberius::time::{Date, DateTime, DateTime2, Time};

    #[test]
    fn dates() {
        // 2026-11-28 = 739 947 jours après le 1er janvier de l'an 1
        assert_eq!(text(ColumnData::Date(Some(Date::new(739_947)))).as_deref(), Some("2026-11-28"));
        assert_eq!(text(ColumnData::DateTime(Some(DateTime::new(0, 300 * 3600)))).as_deref(), Some("1900-01-01 01:00:00.000"));
        let t = Time::new(9 * 3600 * 10_000_000 + 5_000_000, 7);
        assert_eq!(text(ColumnData::Time(Some(t))).as_deref(), Some("09:00:00.5000000"));
        assert_eq!(text(ColumnData::DateTime2(Some(DateTime2::new(Date::new(739_947), Time::new(0, 0))))).as_deref(), Some("2026-11-28 00:00:00"));
        assert_eq!(text(ColumnData::Bit(Some(true))).as_deref(), Some("1"));
        assert_eq!(text(ColumnData::I32(None)), None);
    }
}
