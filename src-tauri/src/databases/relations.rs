//! Schéma relationnel (§6.13) : tables d'un schéma, leurs colonnes et les clés étrangères qui les relient.
//! Lecture seule : deux requêtes sur le catalogue de la base, le dessin est fait par l'interface.

use std::collections::BTreeMap;

use serde::Serialize;
use tauri::AppHandle;

use super::{find, lit, run};

#[derive(Serialize)]
pub struct Column {
    name: String,
    kind: String,
    pk: bool,
}

#[derive(Serialize)]
pub struct Table {
    name: String,
    columns: Vec<Column>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    from: String,
    from_col: String,
    to: String,
    to_col: String,
}

#[derive(Serialize)]
pub struct Relations {
    tables: Vec<Table>,
    links: Vec<Link>,
}

/// (colonnes : table, colonne, type, clé primaire `1`/`0` ; clés étrangères : table, colonne, table visée, colonne visée)
fn queries(d: &str, schema: &str) -> (String, String) {
    let s = lit(d, schema);
    // INFORMATION_SCHEMA commun à PostgreSQL et SQL Server ; tables seulement (pas les vues)
    let info_columns = format!(
        "SELECT c.table_name, c.column_name, c.data_type, \
         CASE WHEN EXISTS (SELECT 1 FROM information_schema.table_constraints tc JOIN information_schema.key_column_usage k \
         ON k.constraint_name = tc.constraint_name AND k.table_schema = tc.table_schema \
         WHERE tc.constraint_type = 'PRIMARY KEY' AND k.table_schema = c.table_schema AND k.table_name = c.table_name AND k.column_name = c.column_name) \
         THEN '1' ELSE '0' END \
         FROM information_schema.columns c JOIN information_schema.tables t ON t.table_schema = c.table_schema AND t.table_name = c.table_name \
         WHERE t.table_type = 'BASE TABLE' AND c.table_schema = {s} ORDER BY c.table_name, c.ordinal_position"
    );
    match d {
        "mysql" => (
            format!(
                "SELECT c.TABLE_NAME, c.COLUMN_NAME, c.COLUMN_TYPE, IF(c.COLUMN_KEY = 'PRI', '1', '0') FROM information_schema.COLUMNS c \
                 JOIN information_schema.TABLES t ON t.TABLE_SCHEMA = c.TABLE_SCHEMA AND t.TABLE_NAME = c.TABLE_NAME \
                 WHERE t.TABLE_TYPE = 'BASE TABLE' AND c.TABLE_SCHEMA = {s} ORDER BY c.TABLE_NAME, c.ORDINAL_POSITION"
            ),
            format!(
                "SELECT TABLE_NAME, COLUMN_NAME, REFERENCED_TABLE_NAME, REFERENCED_COLUMN_NAME FROM information_schema.KEY_COLUMN_USAGE \
                 WHERE TABLE_SCHEMA = {s} AND REFERENCED_TABLE_SCHEMA = {s} AND REFERENCED_TABLE_NAME IS NOT NULL"
            ),
        ),
        "postgres" => (
            info_columns,
            // pg_constraint : colonnes appariées une à une, même pour une clé composée
            format!(
                "SELECT cl.relname, a.attname, rcl.relname, ra.attname FROM pg_constraint co \
                 JOIN pg_class cl ON cl.oid = co.conrelid JOIN pg_namespace n ON n.oid = cl.relnamespace \
                 JOIN pg_class rcl ON rcl.oid = co.confrelid JOIN pg_namespace rn ON rn.oid = rcl.relnamespace \
                 CROSS JOIN LATERAL unnest(co.conkey, co.confkey) AS k(col, rcol) \
                 JOIN pg_attribute a ON a.attrelid = co.conrelid AND a.attnum = k.col \
                 JOIN pg_attribute ra ON ra.attrelid = co.confrelid AND ra.attnum = k.rcol \
                 WHERE co.contype = 'f' AND n.nspname = {s} AND rn.nspname = {s}"
            ),
        ),
        "mssql" => (
            info_columns,
            format!(
                "SELECT OBJECT_NAME(f.parent_object_id), pc.name, OBJECT_NAME(f.referenced_object_id), rc.name FROM sys.foreign_key_columns f \
                 JOIN sys.columns pc ON pc.object_id = f.parent_object_id AND pc.column_id = f.parent_column_id \
                 JOIN sys.columns rc ON rc.object_id = f.referenced_object_id AND rc.column_id = f.referenced_column_id \
                 WHERE OBJECT_SCHEMA_NAME(f.parent_object_id) = {s} AND OBJECT_SCHEMA_NAME(f.referenced_object_id) = {s}"
            ),
        ),
        _ => (
            "SELECT m.name, p.name, p.type, CASE WHEN p.pk > 0 THEN '1' ELSE '0' END FROM sqlite_master m JOIN pragma_table_info(m.name) p \
             WHERE m.type = 'table' AND m.name NOT LIKE 'sqlite\\_%' ESCAPE '\\' ORDER BY m.name, p.cid"
                .into(),
            // `to` vide : la clé vise la clé primaire de la table parente
            "SELECT m.name, f.\"from\", f.\"table\", f.\"to\" FROM sqlite_master m JOIN pragma_foreign_key_list(m.name) f WHERE m.type = 'table'".into(),
        ),
    }
}

fn build(columns: Vec<Vec<Option<String>>>, fks: Vec<Vec<Option<String>>>) -> Relations {
    let g = |r: &[Option<String>], i: usize| r.get(i).cloned().flatten().unwrap_or_default();
    let mut tables: BTreeMap<String, Vec<Column>> = BTreeMap::new();
    for r in &columns {
        tables.entry(g(r, 0)).or_default().push(Column { name: g(r, 1), kind: g(r, 2).to_lowercase(), pk: g(r, 3) == "1" });
    }
    let links = fks
        .iter()
        .filter(|r| tables.contains_key(&g(r, 0)) && tables.contains_key(&g(r, 2)))
        .map(|r| {
            let to = g(r, 2);
            let to_col = Some(g(r, 3)).filter(|c| !c.is_empty()).or_else(|| tables[&to].iter().find(|c| c.pk).map(|c| c.name.clone())).unwrap_or_default();
            Link { from: g(r, 0), from_col: g(r, 1), to, to_col }
        })
        .collect();
    Relations { tables: tables.into_iter().map(|(name, columns)| Table { name, columns }).collect(), links }
}

/// Tables du schéma (MySQL : la base) et clés étrangères entre elles. Les liens vers un autre schéma sont ignorés.
#[tauri::command]
pub async fn db_relations(app: AppHandle, id: String, schema: String) -> Result<Relations, String> {
    let c = find(&app, &id)?;
    let (cols, fks) = queries(&c.driver, &schema);
    let cols = run(&app, &id, None, cols, 100_000).await?.rows;
    let fks = run(&app, &id, None, fks, 100_000).await?.rows;
    Ok(build(cols, fks))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sqlite_relations() {
        let rt = tauri::async_runtime::block_on(async {
            let pool = sqlx::sqlite::SqlitePoolOptions::new().connect("sqlite::memory:").await.unwrap();
            sqlx::raw_sql(
                "CREATE TABLE client (id INTEGER PRIMARY KEY, nom TEXT); \
                 CREATE TABLE commande (id INTEGER PRIMARY KEY, client_id INTEGER REFERENCES client, ref TEXT); \
                 CREATE VIEW v AS SELECT * FROM client;",
            )
            .execute(&pool)
            .await
            .unwrap();
            let (cols, fks) = queries("sqlite", "main");
            let read = |sql: String| {
                let pool = pool.clone();
                async move {
                    use sqlx::Row;
                    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
                        .fetch_all(&pool)
                        .await
                        .unwrap()
                        .iter()
                        .map(|r| (0..4).map(|i| r.try_get_unchecked::<Option<String>, _>(i).unwrap()).collect::<Vec<_>>())
                        .collect::<Vec<_>>()
                }
            };
            build(read(cols).await, read(fks).await)
        });
        assert_eq!(rt.tables.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["client", "commande"]);
        assert!(rt.tables[0].columns[0].pk && !rt.tables[0].columns[1].pk);
        // `REFERENCES client` sans colonne : la clé primaire de client
        let l = &rt.links[0];
        assert_eq!((l.from.as_str(), l.from_col.as_str(), l.to.as_str(), l.to_col.as_str()), ("commande", "client_id", "client", "id"));
    }
}
