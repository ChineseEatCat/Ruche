//! Données de test : remplit les tables d'une base locale de fausses données réalistes (en français),
//! d'après le schéma : types, longueurs, valeurs d'ENUM, clés étrangères (tables parentes d'abord).
//! Un instantané est pris avant : tout s'annule en un clic. Bases locales hors lecture seule uniquement.

use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::AppHandle;

use super::{find, lit, quote_ident, restorable, run, target};

/// Tables techniques des frameworks : jamais remplies par défaut.
const SYSTEM: [&str; 14] = [
    "doctrine_migration_versions", "messenger_messages", "migrations", "failed_jobs", "password_reset_tokens", "password_resets", "sessions",
    "cache", "cache_locks", "jobs", "job_batches", "personal_access_tokens", "reset_password_request", "sqlite_sequence",
];
const MAX_ROWS: u32 = 1000;
/// Hachage bcrypt de « password » : les comptes générés se connectent avec ce mot de passe.
const BCRYPT_PASSWORD: &str = "$2y$10$92IXUNpkjO0rOQ5byMi.Ye4oKoEa3Ro9llC/.og/at2.uheWG/igi";

const FIRST: [&str; 30] = [
    "Emma", "Lucas", "Léa", "Hugo", "Chloé", "Louis", "Manon", "Gabriel", "Camille", "Arthur", "Inès", "Jules", "Sarah", "Nathan", "Jade",
    "Raphaël", "Lina", "Tom", "Zoé", "Théo", "Alice", "Noah", "Juliette", "Adam", "Clara", "Maël", "Rose", "Ethan", "Anna", "Noann",
];
const LAST: [&str; 30] = [
    "Martin", "Bernard", "Dubois", "Thomas", "Robert", "Richard", "Petit", "Durand", "Leroy", "Moreau", "Simon", "Laurent", "Lefèvre", "Michel",
    "Garcia", "David", "Bertrand", "Roux", "Vincent", "Fournier", "Morel", "Girard", "André", "Mercier", "Dupont", "Lambert", "Bonnet", "François",
    "Martinez", "Legrand",
];
const CITIES: [(&str, &str); 15] = [
    ("Paris", "75011"), ("Lyon", "69003"), ("Marseille", "13006"), ("Toulouse", "31000"), ("Nice", "06000"), ("Nantes", "44000"), ("Bordeaux", "33000"),
    ("Lille", "59000"), ("Rennes", "35000"), ("Strasbourg", "67000"), ("Montpellier", "34000"), ("Aix-en-Provence", "13100"), ("Grenoble", "38000"),
    ("Dijon", "21000"), ("Angers", "49000"),
];
const STREETS: [&str; 10] = [
    "rue de la République", "avenue Victor Hugo", "boulevard Voltaire", "rue Pasteur", "rue des Lilas", "place de la Mairie", "rue Jean Jaurès",
    "allée des Tilleuls", "chemin du Moulin", "rue Nationale",
];
const COMPANIES: [&str; 10] = ["Atelier Numérique", "Solutions Horizon", "Datavia", "Kéops Informatique", "Nexa Conseil", "Boréal Studio", "Optima Services", "Lumen Tech", "Vertigo Web", "Altis Groupe"];
const WORDS: [&str; 40] = [
    "projet", "atelier", "cours", "module", "rapport", "réunion", "client", "commande", "produit", "service", "équipe", "planning", "facture", "devis",
    "stage", "examen", "dossier", "ticket", "article", "catégorie", "évènement", "formation", "mission", "contrat", "livraison", "agenda", "note",
    "message", "rendu", "soutenance", "maquette", "base", "serveur", "application", "site", "outil", "tâche", "bilan", "suivi", "compte",
];
const SENTENCES: [&str; 10] = [
    "Ce projet a été réalisé dans le cadre de la formation.",
    "La livraison est prévue pour la fin du mois.",
    "Merci de vérifier les informations avant de valider.",
    "Le client souhaite une version plus simple de la maquette.",
    "Une réunion est organisée pour faire le point sur l'avancement.",
    "Les résultats sont encourageants et l'équipe reste motivée.",
    "Le document a été mis à jour avec les dernières corrections.",
    "Plusieurs améliorations ont été proposées par les utilisateurs.",
    "La mise en production aura lieu après la phase de tests.",
    "Ce texte est généré automatiquement pour remplir la base.",
];

/// xorshift64* : pas besoin d'aléatoire cryptographique pour de fausses données.
struct Rng(u64);
impl Rng {
    fn new() -> Rng {
        Rng(SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos() as u64 | 1)
    }
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() % (hi - lo + 1).max(1) as u64) as i64
    }
    fn pick<'a, T>(&mut self, list: &'a [T]) -> &'a T {
        &list[self.next() as usize % list.len()]
    }
}

#[derive(Debug, Clone, Default)]
struct Col {
    name: String,
    /// Type de base en minuscules (`varchar`, `int`, `enum`…).
    kind: String,
    /// Type complet (`varchar(180)`, `enum('a','b')`, `tinyint(1)`).
    full: String,
    nullable: bool,
    /// Auto-incrément, identité ou colonne générée : laissée à la base.
    skip: bool,
    max_len: Option<usize>,
    /// Chiffres et décimales des DECIMAL.
    precision: Option<(u32, u32)>,
    unique: bool,
    fk: Option<(String, String)>,
}

fn yes(v: &Option<String>) -> bool {
    matches!(v.as_deref().map(str::to_ascii_lowercase).as_deref(), Some("yes" | "true" | "t" | "1"))
}

fn num<T: std::str::FromStr>(v: &Option<String>) -> Option<T> {
    v.as_deref().and_then(|s| s.parse().ok())
}

/// Colonnes de toutes les tables du schéma, par table.
async fn columns(app: &AppHandle, id: &str, d: &str, schema: &str, tables: &[String]) -> Result<HashMap<String, Vec<Col>>, String> {
    let mut out: HashMap<String, Vec<Col>> = HashMap::new();
    let s = lit(d, schema);
    match d {
        "mysql" => {
            let sql = format!(
                "SELECT c.TABLE_NAME, c.COLUMN_NAME, c.DATA_TYPE, c.COLUMN_TYPE, c.IS_NULLABLE, c.EXTRA, c.CHARACTER_MAXIMUM_LENGTH, c.COLUMN_KEY, \
                 k.REFERENCED_TABLE_NAME, k.REFERENCED_COLUMN_NAME, c.NUMERIC_PRECISION, c.NUMERIC_SCALE \
                 FROM information_schema.COLUMNS c LEFT JOIN information_schema.KEY_COLUMN_USAGE k ON k.TABLE_SCHEMA = c.TABLE_SCHEMA \
                 AND k.TABLE_NAME = c.TABLE_NAME AND k.COLUMN_NAME = c.COLUMN_NAME AND k.REFERENCED_TABLE_NAME IS NOT NULL \
                 WHERE c.TABLE_SCHEMA = {s} ORDER BY c.TABLE_NAME, c.ORDINAL_POSITION"
            );
            for r in run(app, id, None, sql, 100_000).await?.rows {
                let g = |i: usize| r.get(i).cloned().flatten();
                let extra = g(5).unwrap_or_default().to_ascii_lowercase();
                let col = Col {
                    name: g(1).unwrap_or_default(),
                    kind: g(2).unwrap_or_default().to_ascii_lowercase(),
                    full: g(3).unwrap_or_default().to_ascii_lowercase(),
                    nullable: yes(&g(4)),
                    skip: extra.contains("auto_increment") || extra.contains("generated"),
                    max_len: num(&g(6)),
                    precision: num::<u32>(&g(10)).zip(num::<u32>(&g(11))),
                    unique: g(7).as_deref() == Some("UNI"),
                    fk: g(8).zip(g(9)),
                };
                push(&mut out, g(0).unwrap_or_default(), col);
            }
        }
        "postgres" => {
            let sql = format!(
                "SELECT c.table_name, c.column_name, c.data_type, c.udt_name, c.is_nullable, \
                 (c.is_identity = 'YES' OR c.is_generated = 'ALWAYS' OR coalesce(c.column_default, '') LIKE 'nextval%'), c.character_maximum_length, \
                 (SELECT ccu.table_name || '.' || ccu.column_name FROM information_schema.key_column_usage k \
                  JOIN information_schema.table_constraints tc ON tc.constraint_name = k.constraint_name AND tc.table_schema = k.table_schema AND tc.constraint_type = 'FOREIGN KEY' \
                  JOIN information_schema.constraint_column_usage ccu ON ccu.constraint_name = tc.constraint_name AND ccu.table_schema = tc.table_schema \
                  WHERE k.table_schema = c.table_schema AND k.table_name = c.table_name AND k.column_name = c.column_name LIMIT 1), \
                 c.numeric_precision, c.numeric_scale \
                 FROM information_schema.columns c JOIN information_schema.tables t ON t.table_schema = c.table_schema AND t.table_name = c.table_name AND t.table_type = 'BASE TABLE' \
                 WHERE c.table_schema = {s} ORDER BY c.table_name, c.ordinal_position"
            );
            for r in run(app, id, None, sql, 100_000).await?.rows {
                let g = |i: usize| r.get(i).cloned().flatten();
                let data_type = g(2).unwrap_or_default().to_ascii_lowercase();
                let kind = if data_type == "user-defined" || data_type == "array" { "unknown".to_string() } else { g(3).unwrap_or_default().to_ascii_lowercase() };
                let col = Col {
                    name: g(1).unwrap_or_default(),
                    full: data_type,
                    kind,
                    nullable: yes(&g(4)),
                    skip: yes(&g(5)),
                    max_len: num(&g(6)),
                    precision: num::<u32>(&g(8)).zip(num::<u32>(&g(9))),
                    unique: false,
                    fk: g(7).and_then(|x| x.split_once('.').map(|(t, c)| (t.to_string(), c.to_string()))),
                };
                push(&mut out, g(0).unwrap_or_default(), col);
            }
            // `enum` de Laravel sous PostgreSQL : varchar + CHECK (col = ANY (ARRAY['a', 'b'])) ; valeurs permises seulement
            let sql = format!(
                "SELECT rel.relname, pg_get_constraintdef(con.oid) FROM pg_constraint con JOIN pg_class rel ON rel.oid = con.conrelid \
                 JOIN pg_namespace n ON n.oid = rel.relnamespace WHERE con.contype = 'c' AND n.nspname = {s}"
            );
            for r in run(app, id, None, sql, 10_000).await?.rows {
                let (Some(table), Some(def)) = (r.first().cloned().flatten(), r.get(1).cloned().flatten()) else { continue };
                let Some((name, values)) = check_enum(&def) else { continue };
                if let Some(c) = out.get_mut(&table).into_iter().flatten().find(|c| c.name == name && c.kind != "unknown") {
                    c.full = format!("enum({})", values.iter().map(|v| format!("'{v}'")).collect::<Vec<_>>().join(","));
                }
            }
        }
        _ => {
            for t in tables {
                let info = run(app, id, None, format!("SELECT name, type, \"notnull\", pk FROM pragma_table_info({})", lit(d, t)), 1000).await?.rows;
                let fks = run(app, id, None, format!("SELECT \"from\", \"table\", \"to\" FROM pragma_foreign_key_list({})", lit(d, t)), 1000).await?.rows;
                let pk_count = info.iter().filter(|r| num::<i32>(&r[3]).unwrap_or(0) > 0).count();
                for r in info {
                    let name = r[0].clone().unwrap_or_default();
                    let full = r[1].clone().unwrap_or_default().to_ascii_lowercase();
                    let fk = fks.iter().find(|f| f[0].as_deref() == Some(&name)).map(|f| (f[1].clone().unwrap_or_default(), f[2].clone().unwrap_or_else(|| "id".into())));
                    let col = Col {
                        kind: full.split('(').next().unwrap_or_default().trim().to_string(),
                        max_len: full.split_once('(').and_then(|x| x.1.trim_end_matches(')').parse().ok()),
                        nullable: num::<i32>(&r[2]) != Some(1),
                        // INTEGER PRIMARY KEY : alias de rowid, numéroté par SQLite
                        skip: pk_count == 1 && num::<i32>(&r[3]) == Some(1) && full.starts_with("int"),
                        full,
                        name,
                        fk,
                        ..Default::default()
                    };
                    push(&mut out, t.clone(), col);
                }
            }
        }
    }
    Ok(out)
}

/// `CHECK (((statut)::text = ANY ((ARRAY['brouillon'::character varying, 'publie'::character varying])::text[])))`
/// → (`statut`, [`brouillon`, `publie`]). None : autre forme de contrainte.
fn check_enum(def: &str) -> Option<(String, Vec<String>)> {
    let body = def.strip_prefix("CHECK")?.trim_start_matches([' ', '(']);
    let (left, list) = body.split_once("= ANY")?;
    let name = left.split("::").next()?.trim().trim_matches(['(', ')', ' ']).trim_matches('"').to_string();
    if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return None;
    }
    let list = list.split_once("ARRAY[")?.1.split_once(']')?.0;
    // Littéraux entre apostrophes ('' = apostrophe) ; une virgule ou une apostrophe casserait le format enum(...) : refusée
    let mut values = Vec::new();
    let mut chars = list.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\'' {
            continue;
        }
        let mut v = String::new();
        while let Some(c) = chars.next() {
            if c == '\'' {
                if chars.peek() == Some(&'\'') {
                    chars.next();
                } else {
                    break;
                }
            }
            v.push(c);
        }
        if v.contains([',', '\'']) {
            return None;
        }
        values.push(v);
    }
    (!values.is_empty()).then_some((name, values))
}

fn push(out: &mut HashMap<String, Vec<Col>>, table: String, col: Col) {
    let cols = out.entry(table).or_default();
    if !cols.iter().any(|c| c.name == col.name) {
        cols.push(col);
    }
}

/// Tables parentes d'abord (clés étrangères) ; les cycles gardent leur ordre.
fn order(tables: &[String], cols: &HashMap<String, Vec<Col>>) -> Vec<String> {
    let mut done: Vec<String> = Vec::new();
    let mut left: Vec<String> = tables.to_vec();
    while !left.is_empty() {
        let ready: Vec<String> = left
            .iter()
            .filter(|t| cols.get(*t).into_iter().flatten().filter_map(|c| c.fk.as_ref()).all(|(p, _)| p == *t || done.contains(p) || !left.contains(p)))
            .cloned()
            .collect();
        let next = if ready.is_empty() { vec![left[0].clone()] } else { ready };
        left.retain(|t| !next.contains(t));
        done.extend(next);
    }
    done
}

fn ascii(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter_map(|c| match c {
            'à' | 'â' | 'ä' | 'á' => Some('a'),
            'é' | 'è' | 'ê' | 'ë' => Some('e'),
            'î' | 'ï' => Some('i'),
            'ô' | 'ö' => Some('o'),
            'ù' | 'û' | 'ü' => Some('u'),
            'ç' => Some('c'),
            c if c.is_ascii_alphanumeric() => Some(c),
            ' ' | '-' | '\'' => Some('-'),
            _ => None,
        })
        .collect()
}

/// Date civile d'un timestamp Unix (UTC) : `2026-11-21 14:05:09`.
pub(super) fn datetime(ts: i64) -> String {
    let (days, secs) = (ts.div_euclid(86_400), ts.rem_euclid(86_400));
    // Howard Hinnant, civil_from_days
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}", secs / 3600, secs % 3600 / 60, secs % 60)
}

/// Une personne cohérente par ligne : prénom, nom, email, ville vont ensemble.
struct Person {
    first: &'static str,
    last: &'static str,
    city: (&'static str, &'static str),
}

fn has(name: &str, keys: &[&str]) -> bool {
    keys.iter().any(|k| name == *k || name.starts_with(&format!("{k}_")) || name.ends_with(&format!("_{k}")) || name.contains(&format!("_{k}_")))
}

/// Valeur SQL (littéral déjà échappé, nombre ou NULL) pour une colonne.
fn value(d: &str, table: &str, c: &Col, rng: &mut Rng, row: usize, who: &Person, parents: Option<&Vec<String>>) -> Option<String> {
    let n = c.name.to_ascii_lowercase();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
    let tag = format!("{row}{}", rng.range(10, 99));
    let text = |s: String| Some(lit(d, &cut(&s, c.max_len)));
    let boolean = |b: bool| Some(if d == "postgres" { b.to_string() } else { u8::from(b).to_string() });

    if let Some((parent, _)) = &c.fk {
        return Some(match parents.filter(|p| !p.is_empty()) {
            // Arborescence facultative (parent_id NULL possible) : une ligne sur quatre reste à la racine
            Some(p) if !(parent == table && c.nullable && rng.range(0, 3) == 0) => lit(d, rng.pick(p)),
            _ => "NULL".into(),
        });
    }
    let k = c.kind.as_str();
    let is_text = matches!(k, "varchar" | "char" | "text" | "tinytext" | "mediumtext" | "longtext" | "character varying" | "character" | "bpchar" | "string" | "clob" | "nvarchar");
    let is_int = matches!(k, "int" | "integer" | "smallint" | "bigint" | "mediumint" | "tinyint" | "int2" | "int4" | "int8" | "serial" | "bigserial");
    let is_dec = matches!(k, "decimal" | "numeric" | "float" | "double" | "real" | "float4" | "float8" | "double precision" | "money");
    let is_date = matches!(k, "date" | "datetime" | "timestamp" | "timestamptz" | "time");

    // Le nom de la colonne d'abord (email, prénom, prix…), puis le type
    if is_text || k == "json" || k == "jsonb" || k == "uuid" {
        // Valeurs permises d'abord (CHECK d'un enum Laravel sous PostgreSQL), avant les règles par nom (role…)
        if let Some(values) = c.full.strip_prefix("enum(").or_else(|| c.full.strip_prefix("set(")) {
            let options: Vec<&str> = values.trim_end_matches(')').split(',').map(|v| v.trim().trim_matches('\'')).collect();
            return text(rng.pick(&options).to_string());
        }
        if has(&n, &["email", "mail", "courriel"]) {
            return text(format!("{}.{}{tag}@exemple.fr", ascii(who.first), ascii(who.last)));
        }
        if has(&n, &["password", "mot_de_passe", "mdp", "pwd"]) {
            return text(BCRYPT_PASSWORD.into());
        }
        if n == "roles" || n == "role" {
            return text(if k.contains("json") || n == "roles" { r#"["ROLE_USER"]"#.into() } else { "ROLE_USER".into() });
        }
        if k == "uuid" || has(&n, &["uuid", "guid"]) || c.full == "char(36)" {
            let h: String = (0..32).map(|_| char::from_digit(rng.range(0, 15) as u32, 16).unwrap()).collect();
            return text(format!("{}-{}-4{}-a{}-{}", &h[..8], &h[8..12], &h[13..16], &h[17..20], &h[20..32]));
        }
        if k.contains("json") {
            return text("{}".into());
        }
        // Avant « nom » : `nom_complet` commence par `nom_`
        if has(&n, &["full_name", "fullname", "nom_complet", "author", "auteur"]) || (n == "name" && (table.contains("user") || table.contains("utilisateur") || table.contains("client") || table.contains("personne"))) {
            return text(format!("{} {}", who.first, who.last));
        }
        if has(&n, &["prenom", "first_name", "firstname", "first"]) {
            return text(who.first.into());
        }
        if has(&n, &["nom", "last_name", "lastname", "surname"]) && !table.contains("produit") && !table.contains("product") {
            return text(who.last.into());
        }
        if has(&n, &["username", "pseudo", "login", "identifiant"]) {
            return text(format!("{}.{}{tag}", ascii(who.first), ascii(who.last)));
        }
        if has(&n, &["phone", "tel", "telephone", "mobile", "portable"]) {
            return text(format!("06 {:02} {:02} {:02} {:02}", rng.range(0, 99), rng.range(0, 99), rng.range(0, 99), rng.range(0, 99)));
        }
        if has(&n, &["address", "adresse", "street", "rue"]) {
            return text(format!("{} {}", rng.range(1, 120), rng.pick(&STREETS)));
        }
        if has(&n, &["city", "ville", "commune"]) {
            return text(who.city.0.into());
        }
        if has(&n, &["zip", "zipcode", "postal", "postal_code", "code_postal", "cp"]) {
            return text(who.city.1.into());
        }
        if has(&n, &["country", "pays"]) {
            return text("France".into());
        }
        if has(&n, &["company", "entreprise", "societe", "organisation"]) {
            return text(rng.pick(&COMPANIES).to_string());
        }
        if has(&n, &["image", "photo", "avatar", "picture", "thumbnail", "cover", "illustration"]) {
            return text(format!("https://picsum.photos/seed/{tag}/640/480"));
        }
        if has(&n, &["url", "website", "site", "lien", "link"]) {
            return text(format!("https://exemple.fr/{}-{tag}", rng.pick(&WORDS)));
        }
        if has(&n, &["slug"]) {
            return text(format!("{}-{}-{tag}", ascii(rng.pick(&WORDS)), ascii(rng.pick(&WORDS))));
        }
        if has(&n, &["color", "couleur"]) {
            return text(format!("#{:06x}", rng.next() & 0xff_ffff));
        }
        if has(&n, &["token", "hash", "api_key", "secret", "code"]) {
            let h: String = (0..32).map(|_| char::from_digit(rng.range(0, 15) as u32, 16).unwrap()).collect();
            return text(h);
        }
        if has(&n, &["ip", "ip_address"]) {
            return text(format!("192.168.1.{}", rng.range(2, 254)));
        }
        let long = matches!(k, "text" | "tinytext" | "mediumtext" | "longtext" | "clob")
            || has(&n, &["description", "content", "contenu", "body", "texte", "text", "message", "comment", "commentaire", "resume", "bio", "details"]);
        if long {
            let count = rng.range(1, 3);
            return text((0..count).map(|_| *rng.pick(&SENTENCES)).collect::<Vec<_>>().join(" "));
        }
        let mut words = format!("{} {}", rng.pick(&WORDS), rng.pick(&WORDS));
        if let Some(first) = words.get(..1) {
            words = first.to_uppercase() + &words[1..];
        }
        if c.unique {
            words = format!("{words} {tag}");
        }
        return text(words);
    }
    if k == "enum" || k == "set" {
        let options: Vec<&str> = c.full.split_once('(').map(|x| x.1.trim_end_matches(')').split(',').map(|v| v.trim().trim_matches('\'')).collect()).unwrap_or_default();
        return (!options.is_empty()).then(|| lit(d, rng.pick(&options)));
    }
    if matches!(k, "bool" | "boolean") || c.full == "tinyint(1)" || has(&n, &["is", "has", "active", "actif", "enabled", "verified", "is_verified", "published", "visible"]) && is_int {
        return boolean(rng.range(0, 3) > 0);
    }
    if is_int {
        let v = if has(&n, &["age"]) {
            rng.range(18, 65)
        } else if has(&n, &["quantity", "quantite", "qty", "stock"]) {
            rng.range(0, 100)
        } else if has(&n, &["note", "rating", "score"]) {
            rng.range(0, 20)
        } else if has(&n, &["year", "annee"]) {
            rng.range(2015, 2026)
        } else if k == "tinyint" {
            rng.range(0, 100)
        } else {
            rng.range(1, 1000)
        };
        return Some(v.to_string());
    }
    if is_dec {
        if has(&n, &["lat", "latitude"]) {
            return Some(format!("{:.6}", 43.0 + rng.range(0, 6_000_000) as f64 / 1e6));
        }
        if has(&n, &["lng", "lon", "longitude"]) {
            return Some(format!("{:.6}", -1.0 + rng.range(0, 8_000_000) as f64 / 1e6));
        }
        // Respect de la précision : DECIMAL(5,2) → au plus 999.99
        let max = c.precision.map_or(500.0, |(p, s)| (10f64.powi(p.saturating_sub(s) as i32) - 1.0).min(500.0));
        return Some(format!("{:.2}", (rng.range(100, (max * 100.0) as i64 + 100) as f64 / 100.0).min(max.max(1.0))));
    }
    if is_date {
        if has(&n, &["deleted_at", "deleted"]) && c.nullable {
            return Some("NULL".into());
        }
        let ts = if has(&n, &["birth", "naissance", "birthday", "date_naissance", "birthdate", "born"]) {
            now - rng.range(18 * 365, 30 * 365) * 86_400
        } else if has(&n, &["end", "fin", "expires", "expire", "due", "echeance", "deadline", "start", "debut"]) {
            now + rng.range(-30, 90) * 86_400
        } else {
            now - rng.range(0, 365 * 86_400)
        };
        let full = datetime(ts);
        return text(match k {
            "date" => full[..10].to_string(),
            "time" => full[11..].to_string(),
            _ => full,
        });
    }
    if k == "year" {
        return Some(rng.range(2015, 2026).to_string());
    }
    // Binaire, type inconnu : NULL si permis, sinon chaîne vide
    Some(if c.nullable { "NULL".into() } else { lit(d, "") })
}

/// Coupe à la longueur de la colonne (en caractères).
fn cut(s: &str, max: Option<usize>) -> String {
    match max {
        Some(m) if s.chars().count() > m => s.chars().take(m).collect(),
        _ => s.to_string(),
    }
}

#[derive(Serialize)]
pub struct FillTable {
    name: String,
    rows: u64,
    /// Table technique d'un framework (migrations, sessions…) : décochée par défaut.
    system: bool,
}

/// Base (MySQL) ou schéma (PostgreSQL) à remplir : celui de la connexion, sinon celui choisi dans l'outil.
async fn schema_for(app: &AppHandle, c: &super::Connection, schema: Option<String>) -> Result<String, String> {
    let s = match c.driver.as_str() {
        "sqlite" => return Ok("main".into()),
        "mysql" => c.database.clone().or(schema),
        _ => schema.or_else(|| Some("public".into())),
    }
    .filter(|s| !s.is_empty())
    .ok_or("choisis la base à remplir")?;
    if !super::db_schemas(app.clone(), c.id.clone()).await?.contains(&s) {
        return Err(format!("base {s} introuvable"));
    }
    Ok(s)
}

/// Tables de la base avec leur nombre de lignes.
#[tauri::command]
pub async fn db_fill_tables(app: AppHandle, id: String, schema: Option<String>) -> Result<Vec<FillTable>, String> {
    let c = find(&app, &id)?;
    if !restorable(&c) {
        return Err("données de test réservées aux bases locales, hors lecture seule".into());
    }
    let schema = schema_for(&app, &c, schema).await?;
    let mut out = Vec::new();
    for t in super::db_tables(app.clone(), id.clone(), schema.clone()).await?.into_iter().filter(|t| !t.view) {
        let count = run(&app, &id, None, format!("SELECT COUNT(*) FROM {}", target(&c.driver, &schema, &t.name)), 1).await?;
        let rows = count.rows.first().and_then(|r| num(&r[0])).unwrap_or(0);
        out.push(FillTable { system: SYSTEM.contains(&t.name.to_ascii_lowercase().as_str()), name: t.name, rows });
    }
    Ok(out)
}

#[derive(Serialize)]
pub struct FillResult {
    table: String,
    inserted: u64,
    error: Option<String>,
}

/// Valeurs d'une colonne d'une table (au plus 1000), pour les clés étrangères.
async fn sample(app: &AppHandle, id: &str, d: &str, schema: &str, table: &str, col: &str) -> Vec<String> {
    let sql = format!("SELECT {} FROM {} LIMIT 1000", quote_ident(d, col), target(d, schema, table));
    run(app, id, None, sql, 1000).await.map(|r| r.rows.into_iter().filter_map(|r| r.into_iter().next().flatten()).collect()).unwrap_or_default()
}

fn person(rng: &mut Rng) -> Person {
    Person { first: rng.pick(&FIRST), last: rng.pick(&LAST), city: *rng.pick(&CITIES) }
}

/// Première ligne d'une table vide dont une clé étrangère obligatoire pointe sur elle-même (`parent_id NOT NULL`) :
/// la ligne se référence elle-même. Clé auto-incrémentée : 1 imposé (table vide) en MySQL / SQLite,
/// valeur suivante de la séquence en PostgreSQL.
#[allow(clippy::too_many_arguments)]
fn seed_sql(d: &str, schema: &str, table: &str, all: &[Col], fill: &[&Col], selfs: &[&Col], parents: &HashMap<String, Vec<String>>, rng: &mut Rng) -> Result<String, String> {
    let referenced = selfs[0].fk.as_ref().map(|f| f.1.clone()).unwrap_or_default();
    let pk = all.iter().find(|c| c.name == referenced).ok_or_else(|| format!("colonne {referenced} introuvable"))?;
    let who = person(rng);
    let v = if !pk.skip {
        value(d, table, pk, rng, 0, &who, None).unwrap_or_else(|| "NULL".into())
    } else if d == "postgres" {
        "n.v".into()
    } else {
        "1".into()
    };
    let (mut names, mut values) = (Vec::new(), Vec::new());
    if pk.skip {
        names.push(quote_ident(d, &pk.name));
        values.push(v.clone());
    }
    for c in fill {
        names.push(quote_ident(d, &c.name));
        values.push(if c.name == pk.name || selfs.iter().any(|s| s.name == c.name) {
            v.clone()
        } else {
            value(d, table, c, rng, 0, &who, parents.get(&c.name)).unwrap_or_else(|| "NULL".into())
        });
    }
    let (t, names, values) = (target(d, schema, table), names.join(", "), values.join(", "));
    Ok(if v == "n.v" {
        format!(
            "INSERT INTO {t} ({names}) OVERRIDING SYSTEM VALUE SELECT {values} FROM (SELECT nextval(pg_get_serial_sequence({}, {})) AS v) n",
            lit(d, &t),
            lit(d, &pk.name)
        )
    } else {
        format!("INSERT INTO {t} ({names}) VALUES ({values})")
    })
}

/// Remplit les tables choisies (parentes d'abord) de `count` lignes chacune, après un instantané.
#[tauri::command]
pub async fn db_fill(app: AppHandle, id: String, schema: Option<String>, tables: Vec<String>, count: u32) -> Result<Vec<FillResult>, String> {
    let c = find(&app, &id)?;
    if !restorable(&c) {
        return Err("données de test réservées aux bases locales, hors lecture seule".into());
    }
    let count = count.clamp(1, MAX_ROWS) as usize;
    let d = c.driver.as_str();
    let schema = schema_for(&app, &c, schema).await?;
    let known: HashSet<String> = super::db_tables(app.clone(), id.clone(), schema.clone()).await?.into_iter().map(|t| t.name).collect();
    let tables: Vec<String> = tables.into_iter().filter(|t| known.contains(t)).collect();
    let all: Vec<String> = known.into_iter().collect();
    let cols = columns(&app, &id, d, &schema, &all).await?;
    // MySQL : instantané de la base remplie seulement ; PostgreSQL : toute la base de la connexion
    super::snapshot(&app, &id, (d == "mysql").then_some(schema.as_str())).await?;

    let mut rng = Rng::new();
    let mut results = Vec::new();
    for table in order(&tables, &cols) {
        let Some(table_cols) = cols.get(&table) else { continue };
        let fill: Vec<&Col> = table_cols.iter().filter(|c| !c.skip).collect();
        if fill.is_empty() {
            results.push(FillResult { table, inserted: 0, error: Some("aucune colonne à remplir".into()) });
            continue;
        }
        // Valeurs existantes des tables parentes, pour les clés étrangères
        let mut parents: HashMap<String, Vec<String>> = HashMap::new();
        let mut missing = None;
        for col in fill.iter().filter(|c| c.fk.is_some()) {
            let (p, pc) = col.fk.clone().unwrap();
            let values = sample(&app, &id, d, &schema, &p, &pc).await;
            if values.is_empty() && !col.nullable && p != table {
                missing = Some(p.clone());
            }
            parents.insert(col.name.clone(), values);
        }
        if let Some(p) = missing {
            results.push(FillResult { table, inserted: 0, error: Some(format!("remplis d'abord la table {p}")) });
            continue;
        }
        // Clés vers la table elle-même (arborescence : parent_id) : relues après chaque paquet
        let selfs: Vec<&Col> = fill.iter().copied().filter(|c| c.fk.as_ref().is_some_and(|(p, _)| *p == table)).collect();
        let mut inserted = 0;
        let mut error = None;
        let required: Vec<&Col> = selfs.iter().copied().filter(|c| !c.nullable).collect();
        if required.iter().any(|c| parents.get(&c.name).is_none_or(|v| v.is_empty())) {
            match seed_sql(d, &schema, &table, table_cols, &fill, &required, &parents, &mut rng) {
                Ok(sql) => match run(&app, &id, None, sql, 0).await {
                    Ok(r) => inserted += r.affected,
                    Err(e) => error = Some(e),
                },
                Err(e) => error = Some(e),
            }
        }
        let names = fill.iter().map(|c| quote_ident(d, &c.name)).collect::<Vec<_>>().join(", ");
        let (insert, conflict) = match d {
            "mysql" => ("INSERT IGNORE INTO", ""),
            "postgres" => ("INSERT INTO", " ON CONFLICT DO NOTHING"),
            _ => ("INSERT OR IGNORE INTO", ""),
        };
        // Petits paquets pour une arborescence : chaque paquet peut pointer sur les lignes des précédents
        let size = if selfs.is_empty() { 100 } else { 10 };
        let start = inserted as usize;
        for chunk in (start..count).collect::<Vec<_>>().chunks(size) {
            if error.is_some() {
                break;
            }
            for col in &selfs {
                let pc = col.fk.as_ref().map(|f| f.1.as_str()).unwrap_or("id");
                parents.insert(col.name.clone(), sample(&app, &id, d, &schema, &table, pc).await);
            }
            let rows: Vec<String> = chunk
                .iter()
                .map(|&i| {
                    let who = person(&mut rng);
                    let values: Vec<String> = fill.iter().map(|col| value(d, &table, col, &mut rng, i, &who, parents.get(&col.name)).unwrap_or_else(|| "NULL".into())).collect();
                    format!("({})", values.join(", "))
                })
                .collect();
            let sql = format!("{insert} {} ({names}) VALUES {}{conflict}", target(d, &schema, &table), rows.join(", "));
            match run(&app, &id, None, sql, 0).await {
                Ok(r) => inserted += r.affected,
                Err(e) => error = Some(e),
            }
        }
        results.push(FillResult { table, inserted, error });
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_order() {
        assert_eq!(datetime(0), "1970-01-01 00:00:00");
        assert_eq!(datetime(1_795_305_909), "2026-11-22 00:05:09");
        assert_eq!(datetime(951_782_400), "2000-02-29 00:00:00");
        assert_eq!(ascii("Léa François"), "lea-francois");
        let fk = |t: &str| Col { name: format!("{t}_id"), fk: Some((t.into(), "id".into())), ..Default::default() };
        let cols = HashMap::from([("commande".to_string(), vec![fk("client")]), ("ligne".to_string(), vec![fk("commande"), fk("produit")]), ("client".to_string(), vec![])]);
        let tables: Vec<String> = ["ligne", "commande", "client", "produit"].map(String::from).to_vec();
        let o = order(&tables, &cols);
        let pos = |t: &str| o.iter().position(|x| x == t).unwrap();
        assert!(pos("client") < pos("commande") && pos("commande") < pos("ligne") && pos("produit") < pos("ligne"));
    }

    #[test]
    fn values() {
        let mut rng = Rng::new();
        let who = Person { first: "Léa", last: "Dupont", city: ("Lyon", "69003") };
        let col = |name: &str, kind: &str, full: &str, max: Option<usize>| Col { name: name.into(), kind: kind.into(), full: full.into(), max_len: max, ..Default::default() };
        let email = value("mysql", "user", &col("email", "varchar", "varchar(180)", Some(180)), &mut rng, 3, &who, None).unwrap();
        assert!(email.starts_with("'lea.dupont3") && email.ends_with("@exemple.fr'"), "{email}");
        assert_eq!(value("mysql", "user", &col("password", "varchar", "varchar(255)", Some(255)), &mut rng, 0, &who, None).unwrap(), format!("'{BCRYPT_PASSWORD}'"));
        assert_eq!(value("mysql", "user", &col("ville", "varchar", "varchar(5)", Some(5)), &mut rng, 0, &who, None).unwrap(), "'Lyon'");
        assert_eq!(value("mysql", "user", &col("city", "varchar", "varchar(3)", Some(3)), &mut rng, 0, &who, None).unwrap(), "'Lyo'");
        let status = value("mysql", "t", &col("status", "enum", "enum('draft','done')", None), &mut rng, 0, &who, None).unwrap();
        assert!(status == "'draft'" || status == "'done'");
        let price: f64 = value("mysql", "t", &Col { precision: Some((5, 2)), ..col("prix", "decimal", "decimal(5,2)", None) }, &mut rng, 0, &who, None).unwrap().parse().unwrap();
        assert!((1.0..=500.0).contains(&price));
        let parent = vec!["7".to_string()];
        assert_eq!(value("mysql", "t", &Col { fk: Some(("client".into(), "id".into())), ..col("client_id", "int", "int", None) }, &mut rng, 0, &who, Some(&parent)).unwrap(), "'7'");
        assert_eq!(value("postgres", "t", &col("is_active", "bool", "boolean", None), &mut rng, 0, &who, None).map(|v| v == "true" || v == "false"), Some(true));
        let date = value("mysql", "t", &col("created_at", "datetime", "datetime", None), &mut rng, 0, &who, None).unwrap();
        assert_eq!(date.len(), 21, "{date}");
        assert_eq!(value("mysql", "user", &col("nom_complet", "varchar", "varchar(80)", Some(80)), &mut rng, 0, &who, None).unwrap(), "'Léa Dupont'");
        assert_eq!(value("mysql", "user", &col("nom", "varchar", "varchar(80)", Some(80)), &mut rng, 0, &who, None).unwrap(), "'Dupont'");
    }

    #[test]
    fn laravel_enum_on_postgres() {
        let def = "CHECK (((role)::text = ANY ((ARRAY['admin'::character varying, 'membre'::character varying])::text[])))";
        assert_eq!(check_enum(def), Some(("role".into(), vec!["admin".into(), "membre".into()])));
        assert_eq!(check_enum("CHECK (((statut)::text = ANY ((ARRAY['l''ami'::character varying])::text[])))"), None);
        assert_eq!(check_enum("CHECK ((prix > (0)::numeric))"), None);
        let mut rng = Rng::new();
        let who = Person { first: "Léa", last: "Dupont", city: ("Lyon", "69003") };
        let col = Col { name: "role".into(), kind: "varchar".into(), full: "enum('admin','membre')".into(), ..Default::default() };
        let v = value("postgres", "users", &col, &mut rng, 0, &who, None).unwrap();
        assert!(v == "'admin'" || v == "'membre'", "{v}");
    }

    /// Table vide avec `parent_id NOT NULL` vers elle-même : la première ligne pointe sur sa propre clé.
    #[test]
    fn self_reference() {
        let mut rng = Rng::new();
        let id = Col { name: "id".into(), kind: "int".into(), skip: true, ..Default::default() };
        let parent = Col { name: "parent_id".into(), kind: "int".into(), fk: Some(("categorie".into(), "id".into())), ..Default::default() };
        let label = Col { name: "libelle".into(), kind: "varchar".into(), max_len: Some(50), ..Default::default() };
        let all = vec![id, parent, label];
        let fill: Vec<&Col> = all.iter().filter(|c| !c.skip).collect();
        let my = seed_sql("mysql", "app", "categorie", &all, &fill, &[fill[0]], &HashMap::new(), &mut rng).unwrap();
        assert!(my.starts_with("INSERT INTO `app`.`categorie` (`id`, `parent_id`, `libelle`) VALUES (1, 1, '"), "{my}");
        let pg = seed_sql("postgres", "public", "categorie", &all, &fill, &[fill[0]], &HashMap::new(), &mut rng).unwrap();
        assert!(pg.contains("OVERRIDING SYSTEM VALUE SELECT n.v, n.v, '") && pg.contains("pg_get_serial_sequence('\"public\".\"categorie\"', 'id')"), "{pg}");
        println!("{}", seed_sql("sqlite", "main", "categorie", &all, &fill, &[fill[0]], &HashMap::new(), &mut rng).unwrap());
    }
}
