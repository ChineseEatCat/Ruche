//! Vérification avant rendu : ce qui coûte des points (debug oublié, secret commité, README absent,
//! travail non poussé, composer.json invalide, fichiers trop gros). Rien n'est modifié.

use std::fs;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

use serde::Serialize;
use tauri::AppHandle;

use crate::projects::{deliverable_files, find, git, tools_path};

use crate::services::win::CREATE_NO_WINDOW;
/// Occurrences listées par type de problème.
const MAX_PER_KIND: usize = 15;

#[derive(Serialize, Debug, PartialEq)]
pub struct Finding {
    /// `error` (à corriger) ou `warning` (à vérifier).
    level: &'static str,
    title: String,
    /// Fichier relatif au projet (`/`) et ligne, pour l'ouvrir dans l'éditeur.
    file: Option<String>,
    line: Option<u32>,
}

fn finding(level: &'static str, title: impl Into<String>, at: Option<(&str, usize)>) -> Finding {
    Finding { level, title: title.into(), file: at.map(|a| a.0.to_string()), line: at.map(|a| a.1 as u32 + 1) }
}

fn ext(path: &str) -> &str {
    path.rsplit('/').next().and_then(|n| n.rsplit_once('.')).map_or("", |x| x.1)
}

/// Fichiers générés ou de test : le debug y est normal.
fn skip_debug(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    p.contains(".min.")
        || ["public/build/", "public/bundles/", "assets/vendor/", "dist/", "build/"].iter().any(|d| p.starts_with(d))
        || ["tests/", "test/", "__tests__/"].iter().any(|d| p.starts_with(d) || p.contains(&format!("/{d}")))
        || [".test.", ".spec."].iter().any(|s| p.contains(s))
}

fn is_comment(line: &str) -> bool {
    let t = line.trim_start();
    ["//", "#", "*", "/*", "<!--", "{#"].iter().any(|c| t.starts_with(c))
}

/// Appel de fonction `name(` qui n'est pas une méthode (`->dd(`, `::dump(`) ni un autre nom (`add(`).
fn calls(line: &str, name: &str) -> bool {
    line.match_indices(name).any(|(i, _)| {
        let before = line[..i].chars().next_back();
        !before.is_some_and(|c| c.is_alphanumeric() || "_$>:.".contains(c))
    })
}

/// Instruction de debug oubliée dans une ligne de code, selon le langage.
fn debug_call(ext: &str, line: &str) -> Option<&'static str> {
    if is_comment(line) {
        return None;
    }
    let found: &[&'static str] = match ext {
        "php" => &["var_dump(", "print_r(", "dd(", "dump(", "var_export("],
        "twig" => &["dump("],
        "js" | "jsx" | "ts" | "tsx" | "vue" | "mjs" | "cjs" | "svelte" => &["console.log(", "debugger;"],
        "py" => &["breakpoint(", "pdb.set_trace("],
        _ => &[],
    };
    found.iter().copied().find(|name| calls(line, name))
}

/// Préfixes de jetons connus et longueur minimale de la partie aléatoire.
const TOKENS: [(&str, usize, &str); 11] = [
    ("ghp_", 36, "jeton GitHub"),
    ("gho_", 36, "jeton GitHub"),
    ("github_pat_", 40, "jeton GitHub"),
    ("glpat-", 20, "jeton GitLab"),
    ("sk_live_", 16, "clé Stripe"),
    ("rk_live_", 16, "clé Stripe"),
    ("AKIA", 16, "clé AWS"),
    ("AIza", 35, "clé Google"),
    ("xoxb-", 20, "jeton Slack"),
    ("xoxp-", 20, "jeton Slack"),
    ("sk-proj-", 40, "clé OpenAI"),
];

/// Jeton ou clé privée dans une ligne (le secret lui-même n'est jamais renvoyé).
fn secret_in(line: &str) -> Option<&'static str> {
    if line.contains("PRIVATE KEY-----") && line.contains("-----BEGIN") {
        return Some("clé privée");
    }
    TOKENS.iter().find_map(|(prefix, min, what)| {
        line.match_indices(prefix)
            .any(|(i, _)| {
                let before = line[..i].chars().next_back();
                let tail = line[i + prefix.len()..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').count();
                !before.is_some_and(|c| c.is_ascii_alphanumeric()) && tail >= *min
            })
            .then_some(*what)
    })
}

const PLACEHOLDERS: [&str; 9] = ["", "!changeme!", "changeme", "password", "secret", "null", "root", "xxx", "your_password"];

/// `.env` suivi par Git : mot de passe ou secret renseigné (valeur réelle, pas un modèle).
fn env_secret(line: &str) -> bool {
    let Some((key, value)) = line.split_once('=') else { return false };
    let key = key.trim().trim_start_matches("export ").to_ascii_uppercase();
    let value = value.trim().trim_matches(['"', '\'']);
    if key.starts_with('#') || value.starts_with("%env") || value.starts_with("${") {
        return false;
    }
    if key.ends_with("_URL") || key.ends_with("_DSN") {
        // scheme://user:motdepasse@hôte
        let pass = value.split_once("://").and_then(|(_, rest)| rest.split_once('@')).and_then(|(auth, _)| auth.split_once(':')).map(|x| x.1);
        return pass.is_some_and(|p| !PLACEHOLDERS.contains(&p.to_ascii_lowercase().as_str()));
    }
    ["PASSWORD", "SECRET", "TOKEN", "API_KEY", "PRIVATE_KEY"].iter().any(|k| key.contains(k)) && !PLACEHOLDERS.contains(&value.to_ascii_lowercase().as_str())
}

const TEXT_EXT: [&str; 22] = [
    "php", "twig", "js", "jsx", "ts", "tsx", "vue", "mjs", "cjs", "svelte", "py", "java", "html", "yml", "yaml", "json", "xml", "ini", "properties", "md", "txt", "sh",
];

fn scan_files(dir: &Path, files: &[String], out: &mut Vec<Finding>) {
    let (mut debug, mut secrets, mut envs) = (0, 0, 0);
    for f in files {
        let name = f.rsplit('/').next().unwrap_or(f);
        let is_env = name.starts_with(".env");
        let e = ext(f);
        if !is_env && !TEXT_EXT.contains(&e) {
            continue;
        }
        let path = dir.join(f);
        if fs::metadata(&path).map_or(true, |m| m.len() > 1_000_000) {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else { continue };
        let check_debug = !skip_debug(f);
        for (i, line) in text.lines().enumerate() {
            if is_env {
                if envs < MAX_PER_KIND && env_secret(line) {
                    envs += 1;
                    out.push(finding("warning", format!("Mot de passe ou secret dans {name}, envoyé avec le rendu"), Some((f, i))));
                }
                continue;
            }
            if let Some(what) = secret_in(line).filter(|_| secrets < MAX_PER_KIND) {
                secrets += 1;
                out.push(finding("error", format!("{what} dans le code"), Some((f, i))));
            }
            if let Some(call) = debug_call(e, line).filter(|_| check_debug && debug < MAX_PER_KIND) {
                debug += 1;
                out.push(finding("warning", format!("{} oublié", call.trim_end_matches(['(', ';'])), Some((f, i))));
            }
        }
    }
}

/// Travail non commité ou non poussé (`git status --branch`).
fn git_state(dir: &Path, out: &mut Vec<Finding>) {
    let Some(status) = git(dir, &["status", "--porcelain=v1", "--branch"]) else { return };
    let mut lines = status.lines();
    let head = lines.next().unwrap_or_default();
    let changed = lines.count();
    if changed > 0 {
        out.push(finding("warning", format!("{changed} fichier(s) modifié(s) non commité(s)"), None));
    }
    let has_remote = git(dir, &["remote"]).is_some_and(|r| !r.is_empty());
    if let Some(n) = head.split("[ahead ").nth(1).and_then(|x| x.split([',', ']']).next()) {
        out.push(finding("warning", format!("{n} commit(s) non poussé(s)"), None));
    } else if has_remote && !head.contains("...") && !head.contains("(no branch)") {
        out.push(finding("warning", "Branche jamais poussée sur le dépôt distant", None));
    }
}

/// `composer validate` : composer.json et composer.lock cohérents.
fn composer(dir: &Path, p: &crate::projects::Project, out: &mut Vec<Finding>) {
    if !dir.join("composer.json").is_file() {
        return;
    }
    let mut cmd = Command::new("cmd.exe");
    cmd.args(["/D", "/C", "composer", "validate", "--no-check-publish", "--no-interaction"]).current_dir(dir).creation_flags(CREATE_NO_WINDOW).stdin(Stdio::null()).env("NO_COLOR", "1");
    if let Some(path) = tools_path(p) {
        cmd.env("PATH", path);
    }
    let Ok(o) = cmd.output() else { return };
    // 9009 : composer absent du PC
    if o.status.success() || o.status.code() == Some(9009) {
        return;
    }
    let text = String::from_utf8_lossy(&o.stderr).into_owned() + &String::from_utf8_lossy(&o.stdout);
    let first = text.lines().map(str::trim).find(|l| !l.is_empty() && !l.contains("is valid")).unwrap_or("composer validate a échoué");
    out.push(finding(if o.status.code() == Some(2) { "error" } else { "warning" }, format!("composer.json : {first}"), None));
}

#[tauri::command(async)]
pub fn project_precheck(app: AppHandle, id: String) -> Result<Vec<Finding>, String> {
    let p = find(&app, &id)?;
    let dir = Path::new(&p.path);
    let files = deliverable_files(dir);
    let mut out = Vec::new();

    if !files.iter().any(|f| !f.contains('/') && f.to_ascii_lowercase().starts_with("readme")) {
        out.push(finding("warning", "README absent : explique comment installer et lancer le projet", None));
    }
    scan_files(dir, &files, &mut out);
    git_state(dir, &mut out);
    composer(dir, &p, &mut out);

    let sizes: Vec<(&String, u64)> = files.iter().map(|f| (f, fs::metadata(dir.join(f)).map_or(0, |m| m.len()))).collect();
    for (f, size) in sizes.iter().filter(|(_, s)| *s > 50 * 1024 * 1024) {
        out.push(finding("warning", format!("Fichier de {} Mo", size / 1024 / 1024), Some((f, 0))));
    }
    let total: u64 = sizes.iter().map(|x| x.1).sum();
    if total > 100 * 1024 * 1024 {
        out.push(finding("warning", format!("Rendu de {} Mo avant compression : vérifie la taille acceptée par le dépôt", total / 1024 / 1024), None));
    }
    out.sort_by_key(|f| f.level != "error");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_calls() {
        assert_eq!(debug_call("php", "    dd($user);"), Some("dd("));
        assert_eq!(debug_call("php", "$this->dump($x); $foo->add(1);"), None);
        assert_eq!(debug_call("php", "// var_dump($x);"), None);
        assert_eq!(debug_call("ts", "  console.log(data)"), Some("console.log("));
        assert_eq!(debug_call("ts", "logger.console.log(x)"), None);
        assert_eq!(debug_call("twig", "{{ dump(user) }}"), Some("dump("));
        assert!(skip_debug("tests/Controller/HomeTest.php") && skip_debug("public/build/app.js") && !skip_debug("src/Kernel.php"));
    }

    /// Sur le dépôt de Ruche : `cargo test --lib precheck::tests::live -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut out = Vec::new();
        scan_files(dir, &deliverable_files(dir), &mut out);
        git_state(dir, &mut out);
        for f in &out {
            println!("{f:?}");
        }
    }

    #[test]
    fn secrets() {
        assert_eq!(secret_in(&format!("token = '{}{}'", "ghp_", "a".repeat(36))), Some("jeton GitHub"));
        assert_eq!(secret_in("-----BEGIN OPENSSH PRIVATE KEY-----"), Some("clé privée"));
        assert_eq!(secret_in("$ghp_ = 'court';"), None);
        assert!(env_secret("DATABASE_URL=\"mysql://app:Sup3r@127.0.0.1:3306/app\""));
        assert!(!env_secret("DATABASE_URL=\"mysql://app:!ChangeMe!@127.0.0.1:3306/app\""));
        assert!(!env_secret("DATABASE_URL=mysql://root:@127.0.0.1/app"));
        assert!(env_secret("MAILER_PASSWORD=hunter22"));
        assert!(!env_secret("DB_PASSWORD="));
        assert!(!env_secret("APP_ENV=dev"));
    }
}
