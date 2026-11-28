//! Git dans la fiche projet : fichiers modifiés, diff, commit, pull / push, branches.
//!
//! Toujours `git -C <dossier du projet>` avec des arguments séparés (aucun shell). Les chemins viennent de
//! `git status` et sont revérifiés avant usage ; ils passent après `--`. Le message de commit est un argument.
//! Authentification (push / pull) : Gestionnaire d'identifiants Git, jamais de jeton en ligne de commande.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Serialize;
use tauri::AppHandle;

use crate::projects;

use crate::services::win::CREATE_NO_WINDOW;

fn run(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("git introuvable : {e}"))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr));
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let lines: Vec<&str> = err.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("hint:")).collect();
    let msg = lines[lines.len().saturating_sub(3)..].join(" ");
    Err(if msg.is_empty() { format!("git {} : échec", args[0]) } else { msg })
}

fn dir_of(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
    let dir = PathBuf::from(projects::find(app, id)?.path);
    if !dir.join(".git").exists() {
        return Err("pas de dépôt Git dans ce dossier".into());
    }
    Ok(dir)
}

#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct Change {
    path: String,
    /// Ancien chemin d'un fichier renommé.
    from: Option<String>,
    /// `M` modifié, `A` ajouté, `D` supprimé, `R` renommé, `?` non suivi, `U` en conflit.
    status: char,
    /// Déjà dans l'index (`git add`).
    staged: bool,
}

/// `git status --porcelain=v1 -z` : `XY chemin\0`, et pour un renommage `XY nouveau\0ancien\0`.
fn parse_status(out: &str) -> Vec<Change> {
    // Morceaux vides seulement : l'ancien chemin d'un renommage peut être court (`a.c`)
    let mut parts = out.split('\0').filter(|p| !p.is_empty());
    let mut list = Vec::new();
    while let Some(p) = parts.next() {
        if p.len() < 4 {
            continue;
        }
        let (x, y) = (p.as_bytes()[0] as char, p.as_bytes()[1] as char);
        let path = p[3..].to_string();
        let from = if x == 'R' || x == 'C' { parts.next().map(String::from) } else { None };
        let status = match (x, y) {
            ('?', '?') => '?',
            ('U', _) | (_, 'U') | ('A', 'A') | ('D', 'D') => 'U',
            ('R', _) => 'R',
            ('A', _) => 'A',
            ('D', _) | (_, 'D') => 'D',
            _ => 'M',
        };
        list.push(Change { path, from, status, staged: x != ' ' && x != '?' });
    }
    list
}

fn changes(dir: &Path) -> Result<Vec<Change>, String> {
    Ok(parse_status(&run(dir, &["status", "--porcelain=v1", "-z", "-uall"])?))
}

#[derive(Serialize)]
pub struct GitState {
    branch: String,
    branches: Vec<String>,
    /// Commits à envoyer / à récupérer (null : pas de branche distante suivie).
    ahead: Option<u32>,
    behind: Option<u32>,
    changes: Vec<Change>,
}

#[tauri::command(async)]
pub fn project_git_state(app: AppHandle, id: String) -> Result<GitState, String> {
    let dir = dir_of(&app, &id)?;
    let branch = run(&dir, &["branch", "--show-current"])?.trim().to_string();
    let branches = run(&dir, &["branch", "--format=%(refname:short)"])?.lines().map(str::to_string).collect();
    let counts = run(&dir, &["rev-list", "--left-right", "--count", "HEAD...@{upstream}"]).ok();
    let mut n = counts.iter().flat_map(|c| c.split_whitespace()).filter_map(|x| x.parse().ok());
    Ok(GitState { branch, branches, ahead: n.next(), behind: n.next(), changes: changes(&dir)? })
}

/// Diff d'un fichier modifié (index et copie de travail) ; contenu complet pour un fichier non suivi.
#[tauri::command(async)]
pub fn project_git_diff(app: AppHandle, id: String, path: String) -> Result<String, String> {
    let dir = dir_of(&app, &id)?;
    let change = changes(&dir)?.into_iter().find(|c| c.path == path).ok_or("fichier inconnu")?;
    if change.status == '?' {
        let bytes = std::fs::read(dir.join(&path)).map_err(|e| e.to_string())?;
        if bytes.contains(&0) {
            return Ok("Fichier binaire.".into());
        }
        let text = String::from_utf8_lossy(&bytes[..bytes.len().min(200_000)]).into_owned();
        return Ok(text.lines().map(|l| format!("+{l}")).collect::<Vec<_>>().join("\n"));
    }
    // Sans commit encore : diff de l'index
    let base = if run(&dir, &["rev-parse", "--verify", "-q", "HEAD"]).is_ok() { "HEAD" } else { "--cached" };
    let out = run(&dir, &["diff", "--no-color", "--no-ext-diff", base, "--", &path])?;
    if out.len() <= 300_000 {
        return Ok(out);
    }
    let mut end = 300_000;
    while !out.is_char_boundary(end) {
        end -= 1;
    }
    Ok(format!("{}\n… (diff tronqué)", &out[..end]))
}

/// Commit des fichiers choisis (et seulement eux), avec le message donné.
#[tauri::command(async)]
pub fn project_git_commit(app: AppHandle, id: String, message: String, paths: Vec<String>) -> Result<String, String> {
    let dir = dir_of(&app, &id)?;
    let message = message.trim();
    if message.is_empty() {
        return Err("message de commit vide".into());
    }
    if paths.is_empty() {
        return Err("aucun fichier choisi".into());
    }
    let known = changes(&dir)?;
    // Chemins tels que donnés par Git (renommage : l'ancien aussi), aucun autre
    let mut files: Vec<&str> = Vec::new();
    for p in &paths {
        let c = known.iter().find(|c| &c.path == p).ok_or_else(|| format!("{p} : fichier inconnu"))?;
        files.push(&c.path);
        if let Some(f) = &c.from {
            files.push(f);
        }
    }
    let mut add = vec!["add", "-A", "--"];
    add.extend(&files);
    run(&dir, &add)?;
    let mut commit = vec!["commit", "-m", message, "--"];
    commit.extend(&files);
    run(&dir, &commit)?;
    run(&dir, &["log", "-1", "--format=%h %s"]).map(|s| s.trim().to_string())
}

/// `pull` (avance rapide seulement), `push` (crée la branche distante si besoin) ou `fetch`.
#[tauri::command(async)]
pub fn project_git_sync(app: AppHandle, id: String, action: String) -> Result<String, String> {
    let dir = dir_of(&app, &id)?;
    let out = match action.as_str() {
        "pull" => run(&dir, &["pull", "--ff-only"])?,
        "fetch" => run(&dir, &["fetch", "--prune"])?,
        "push" => {
            if run(&dir, &["rev-parse", "--abbrev-ref", "@{upstream}"]).is_ok() {
                run(&dir, &["push"])?
            } else {
                run(&dir, &["push", "-u", "origin", "HEAD"])?
            }
        }
        _ => return Err("action inconnue".into()),
    };
    Ok(out.lines().map(str::trim).filter(|l| !l.is_empty()).last().unwrap_or("Terminé").to_string())
}

/// Avant de lancer : `git fetch` (6 s au plus), puis nombre de commits du dépôt distant pas encore récupérés.
/// None : pas de dépôt, pas de branche suivie, ou dépôt distant injoignable.
#[tauri::command(async)]
pub fn project_git_behind(app: AppHandle, id: String) -> Option<u32> {
    let dir = dir_of(&app, &id).ok()?;
    run(&dir, &["rev-parse", "--abbrev-ref", "@{upstream}"]).ok()?;
    let mut child = Command::new("git")
        .arg("-C")
        .arg(&dir)
        .args(["fetch", "--quiet"])
        .env("GIT_TERMINAL_PROMPT", "0")
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(None) if start.elapsed() < std::time::Duration::from_secs(6) => std::thread::sleep(std::time::Duration::from_millis(100)),
            _ => {
                let _ = child.kill();
                return None;
            }
        }
    }
    run(&dir, &["rev-list", "--count", "HEAD..@{upstream}"]).ok()?.trim().parse().ok()
}

/// Change de branche ; `create` : nouvelle branche depuis la position actuelle.
#[tauri::command(async)]
pub fn project_git_checkout(app: AppHandle, id: String, branch: String, create: bool) -> Result<(), String> {
    let dir = dir_of(&app, &id)?;
    if branch.starts_with('-') {
        return Err("nom de branche invalide".into());
    }
    if create {
        run(&dir, &["check-ref-format", "--branch", &branch]).map_err(|_| "nom de branche invalide".to_string())?;
        run(&dir, &["switch", "-c", &branch]).map(|_| ())
    } else {
        let exists = run(&dir, &["branch", "--format=%(refname:short)"])?.lines().any(|b| b == branch);
        if !exists {
            return Err("branche inconnue".into());
        }
        run(&dir, &["switch", &branch]).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_lines() {
        let out = " M src/a.ts\0A  b.rs\0R  main.c\0a.c\0?? c d.txt\0 D gone\0UU conflict\0";
        let c = parse_status(out);
        let short: Vec<(&str, char, bool)> = c.iter().map(|c| (c.path.as_str(), c.status, c.staged)).collect();
        assert_eq!(
            short,
            [("src/a.ts", 'M', false), ("b.rs", 'A', true), ("main.c", 'R', true), ("c d.txt", '?', false), ("gone", 'D', false), ("conflict", 'U', true)]
        );
        assert_eq!(c[2].from.as_deref(), Some("a.c"));
    }

    /// Dépôt temporaire : commit d'un seul fichier choisi, l'autre reste modifié.
    #[test]
    fn commit_only_chosen() {
        let dir = std::env::temp_dir().join(format!("ruche-git-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        run(&dir, &["init", "-q"]).unwrap();
        run(&dir, &["config", "user.email", "t@example.com"]).unwrap();
        run(&dir, &["config", "user.name", "Test"]).unwrap();
        std::fs::write(dir.join("a.txt"), "a").unwrap();
        std::fs::write(dir.join("b.txt"), "b").unwrap();
        run(&dir, &["add", "-A", "--", "a.txt"]).unwrap();
        run(&dir, &["commit", "-m", "-premier", "--", "a.txt"]).unwrap();
        let left = changes(&dir).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].path, "b.txt");
        assert!(run(&dir, &["log", "-1", "--format=%s"]).unwrap().starts_with("-premier"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
