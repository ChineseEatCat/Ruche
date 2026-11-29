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
    Ok(cap(run(&dir, &["diff", "--no-color", "--no-ext-diff", base, "--", &path])?))
}

fn cap(out: String) -> String {
    if out.len() <= 300_000 {
        return out;
    }
    let mut end = 300_000;
    while !out.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n… (diff tronqué)", &out[..end])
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
        // Branches divergentes : fusion (les conflits éventuels se règlent dans la carte Conflits)
        "pull-merge" => run(&dir, &["pull", "--no-rebase", "--no-edit"])?,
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

/// Nouveau projet : `git init` (branche main) et premier commit de tout le dossier (hors .gitignore).
#[tauri::command(async)]
pub fn project_git_init(app: AppHandle, id: String) -> Result<String, String> {
    let dir = PathBuf::from(projects::find(&app, &id)?.path);
    if dir.join(".git").exists() {
        return Err("déjà un dépôt Git".into());
    }
    run(&dir, &["init", "-q", "-b", "main"])?;
    run(&dir, &["add", "-A"])?;
    run(&dir, &["commit", "-q", "-m", "Premier commit"])?;
    run(&dir, &["log", "-1", "--format=%h %s"]).map(|s| s.trim().to_string())
}

// ---------- Conflits ----------

/// Opération Git interrompue par un conflit : `merge`, `rebase`, `cherry-pick` ou `revert`.
fn operation(dir: &Path) -> Option<&'static str> {
    let git = PathBuf::from(run(dir, &["rev-parse", "--absolute-git-dir"]).ok()?.trim());
    [("MERGE_HEAD", "merge"), ("rebase-merge", "rebase"), ("rebase-apply", "rebase"), ("CHERRY_PICK_HEAD", "cherry-pick"), ("REVERT_HEAD", "revert")]
        .into_iter()
        .find(|(f, _)| git.join(f).exists())
        .map(|(_, op)| op)
}

#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Part {
    Text { text: String },
    Conflict { ours: String, theirs: String },
}

/// Découpe un fichier en texte commun et blocs `<<<<<<<` / `=======` / `>>>>>>>` (base `|||||||` ignorée).
/// None : pas de marqueurs complets.
fn split_conflicts(text: &str) -> Option<Vec<Part>> {
    let mut parts = Vec::new();
    let (mut common, mut ours, mut theirs) = (String::new(), String::new(), String::new());
    // 0 hors bloc, 1 notre côté, 2 base, 3 leur côté
    let mut side = 0;
    for line in text.split_inclusive('\n') {
        let bare = line.trim_end_matches(['\r', '\n']);
        match (side, bare) {
            (0, l) if l.starts_with("<<<<<<<") => {
                parts.push(Part::Text { text: std::mem::take(&mut common) });
                side = 1;
            }
            (1, l) if l.starts_with("|||||||") => side = 2,
            (1 | 2, "=======") => side = 3,
            (3, l) if l.starts_with(">>>>>>>") => {
                parts.push(Part::Conflict { ours: std::mem::take(&mut ours), theirs: std::mem::take(&mut theirs) });
                side = 0;
            }
            (0, _) => common.push_str(line),
            (1, _) => ours.push_str(line),
            (2, _) => {}
            _ => theirs.push_str(line),
        }
    }
    if side != 0 || !parts.iter().any(|p| matches!(p, Part::Conflict { .. })) {
        return None;
    }
    parts.push(Part::Text { text: common });
    parts.retain(|p| !matches!(p, Part::Text { text } if text.is_empty()));
    Some(parts)
}

#[derive(Serialize)]
pub struct ConflictFile {
    path: String,
    /// None : fichier binaire, supprimé d'un côté, ou marqueurs déjà retirés à la main.
    parts: Option<Vec<Part>>,
}

#[derive(Serialize)]
pub struct Conflicts {
    operation: Option<&'static str>,
    files: Vec<ConflictFile>,
}

#[tauri::command(async)]
pub fn project_git_conflicts(app: AppHandle, id: String) -> Result<Conflicts, String> {
    let dir = dir_of(&app, &id)?;
    let files = changes(&dir)?
        .into_iter()
        .filter(|c| c.status == 'U')
        .map(|c| {
            let parts = std::fs::read(dir.join(&c.path)).ok().filter(|b| !b.contains(&0)).and_then(|b| split_conflicts(&String::from_utf8_lossy(&b)));
            ConflictFile { path: c.path, parts }
        })
        .collect();
    Ok(Conflicts { operation: operation(&dir), files })
}

/// Règle un fichier en conflit : un choix par bloc (`ours`, `theirs`, `both`), ou aucun choix pour le marquer
/// résolu tel quel (corrigé dans l'éditeur). Puis `git add`.
#[tauri::command(async)]
pub fn project_git_resolve(app: AppHandle, id: String, path: String, choices: Vec<String>) -> Result<(), String> {
    let dir = dir_of(&app, &id)?;
    if !changes(&dir)?.iter().any(|c| c.status == 'U' && c.path == path) {
        return Err("fichier pas en conflit".into());
    }
    if !choices.is_empty() {
        let file = dir.join(&path);
        let text = std::fs::read_to_string(&file).map_err(|e| e.to_string())?;
        let parts = split_conflicts(&text).ok_or("marqueurs de conflit introuvables")?;
        let mut picks = choices.iter();
        let mut out = String::new();
        for part in parts {
            match part {
                Part::Text { text } => out.push_str(&text),
                Part::Conflict { ours, theirs } => match picks.next().map(String::as_str) {
                    Some("ours") => out.push_str(&ours),
                    Some("theirs") => out.push_str(&theirs),
                    Some("both") => {
                        out.push_str(&ours);
                        out.push_str(&theirs);
                    }
                    _ => return Err("un choix par bloc".into()),
                },
            }
        }
        if picks.next().is_some() {
            return Err("un choix par bloc".into());
        }
        std::fs::write(&file, out).map_err(|e| e.to_string())?;
    }
    run(&dir, &["add", "-A", "--", &path]).map(|_| ())
}

/// Termine (`continue`) ou annule (`abort`) l'opération en cours, sans ouvrir d'éditeur.
#[tauri::command(async)]
pub fn project_git_operation(app: AppHandle, id: String, action: String) -> Result<(), String> {
    let dir = dir_of(&app, &id)?;
    let op = operation(&dir).ok_or("aucune opération en cours")?;
    let flag = match action.as_str() {
        "continue" => "--continue",
        "abort" => "--abort",
        _ => return Err("action inconnue".into()),
    };
    let mut args = vec!["-c", "core.editor=true"];
    // Fusion terminée par un commit avec le message préparé par Git
    args.extend(if op == "merge" && flag == "--continue" { ["commit", "--no-edit"] } else { [op, flag] });
    run(&dir, &args).map(|_| ())
}

// ---------- Remise de côté (stash) ----------

#[derive(Serialize)]
pub struct Stash {
    index: usize,
    message: String,
    date: String,
}

/// `list`, `push` (fichiers nouveaux compris, message optionnel), `pop`, `apply` ou `drop` d'une remise ; renvoie la liste.
#[tauri::command(async)]
pub fn project_git_stash(app: AppHandle, id: String, action: String, index: Option<usize>, message: Option<String>) -> Result<Vec<Stash>, String> {
    let dir = dir_of(&app, &id)?;
    match (action.as_str(), index) {
        ("list", _) => {}
        ("push", _) => {
            if changes(&dir)?.is_empty() {
                return Err("aucune modification à mettre de côté".into());
            }
            let msg = message.unwrap_or_default();
            let mut args = vec!["stash", "push", "-u"];
            if !msg.trim().is_empty() {
                args.extend(["-m", msg.trim()]);
            }
            run(&dir, &args)?;
        }
        ("pop" | "apply" | "drop", Some(i)) => {
            run(&dir, &["stash", &action, &format!("stash@{{{i}}}")])?;
        }
        _ => return Err("action inconnue".into()),
    }
    let out = run(&dir, &["stash", "list", "--format=%gs%x1f%cr"])?;
    Ok(out
        .lines()
        .enumerate()
        .map(|(index, l)| {
            let (message, date) = l.split_once('\x1f').unwrap_or((l, ""));
            Stash { index, message: message.to_string(), date: date.to_string() }
        })
        .collect())
}

// ---------- Historique ----------

#[derive(Serialize)]
pub struct Commit {
    hash: String,
    author: String,
    date: String,
    subject: String,
    /// Branches et étiquettes qui pointent sur ce commit.
    refs: String,
    merge: bool,
}

fn parse_log(out: &str) -> Vec<Commit> {
    out.split('\x1e')
        .filter_map(|r| {
            let f: Vec<&str> = r.trim_start_matches('\n').split('\x1f').collect();
            let [hash, parents, author, date, subject, refs] = f[..] else { return None };
            Some(Commit {
                hash: hash.into(),
                author: author.into(),
                date: date.into(),
                subject: subject.into(),
                refs: refs.trim().into(),
                merge: parents.split_whitespace().count() > 1,
            })
        })
        .collect()
}

/// 50 commits de la branche courante à partir de `skip`.
#[tauri::command(async)]
pub fn project_git_log(app: AppHandle, id: String, skip: u32) -> Result<Vec<Commit>, String> {
    let dir = dir_of(&app, &id)?;
    if run(&dir, &["rev-parse", "--verify", "-q", "HEAD"]).is_err() {
        return Ok(Vec::new());
    }
    let skip = format!("--skip={skip}");
    let out = run(&dir, &["log", "-n", "50", &skip, "--format=%H%x1f%P%x1f%an%x1f%ad%x1f%s%x1f%D%x1e", "--date=format:%d/%m/%Y %H:%M"])?;
    Ok(parse_log(&out))
}

/// Commit connu du dépôt (empreinte complète en hexadécimal, jamais une option).
fn commit_of(dir: &Path, hash: &str) -> Result<String, String> {
    if hash.len() != 40 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("commit invalide".into());
    }
    run(dir, &["cat-file", "-e", &format!("{hash}^{{commit}}")]).map_err(|_| "commit inconnu".to_string())?;
    Ok(hash.to_string())
}

/// Fichiers touchés par un commit (premier parent pour une fusion).
fn commit_files(dir: &Path, hash: &str) -> Result<Vec<String>, String> {
    let out = run(dir, &["diff-tree", "--no-commit-id", "--name-only", "-r", "-z", "--root", "--diff-merges=first-parent", hash])?;
    Ok(out.split('\0').filter(|p| !p.is_empty()).map(String::from).collect())
}

#[derive(Serialize)]
pub struct CommitDetail {
    files: Vec<String>,
    diff: String,
}

#[tauri::command(async)]
pub fn project_git_show(app: AppHandle, id: String, hash: String) -> Result<CommitDetail, String> {
    let dir = dir_of(&app, &id)?;
    let hash = commit_of(&dir, &hash)?;
    let diff = run(&dir, &["show", "--no-color", "--no-ext-diff", "--diff-merges=first-parent", "--format=%an <%ae>%n%ad%n%n%B", &hash])?;
    Ok(CommitDetail { files: commit_files(&dir, &hash)?, diff: cap(diff) })
}

/// Annule un commit par un nouveau commit inverse (`git revert`, premier parent pour une fusion).
#[tauri::command(async)]
pub fn project_git_revert(app: AppHandle, id: String, hash: String) -> Result<String, String> {
    let dir = dir_of(&app, &id)?;
    let hash = commit_of(&dir, &hash)?;
    let parents = run(&dir, &["rev-list", "--parents", "-n", "1", &hash])?.split_whitespace().count() - 1;
    let mut args = vec!["revert", "--no-edit"];
    if parents > 1 {
        args.extend(["-m", "1"]);
    }
    args.push(&hash);
    run(&dir, &args)?;
    run(&dir, &["log", "-1", "--format=%h %s"]).map(|s| s.trim().to_string())
}

/// Remet un fichier comme il était après ce commit (copie de travail seulement, à commiter ensuite).
#[tauri::command(async)]
pub fn project_git_restore(app: AppHandle, id: String, hash: String, path: String) -> Result<(), String> {
    let dir = dir_of(&app, &id)?;
    let hash = commit_of(&dir, &hash)?;
    if !commit_files(&dir, &hash)?.contains(&path) {
        return Err("fichier absent de ce commit".into());
    }
    if run(&dir, &["cat-file", "-e", &format!("{hash}:{path}")]).is_err() {
        return Err("ce commit supprime le fichier : rien à remettre".into());
    }
    run(&dir, &["restore", &format!("--source={hash}"), "--worktree", "--", &path]).map(|_| ())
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

    #[test]
    fn conflict_blocks() {
        let t = "a\r\n<<<<<<< HEAD\r\nmine\r\n||||||| base\r\nold\r\n=======\r\ntheirs\r\n>>>>>>> other\r\nb\n";
        let p = split_conflicts(t).unwrap();
        assert_eq!(
            p,
            [
                Part::Text { text: "a\r\n".into() },
                Part::Conflict { ours: "mine\r\n".into(), theirs: "theirs\r\n".into() },
                Part::Text { text: "b\n".into() }
            ]
        );
        assert!(split_conflicts("a\n<<<<<<< HEAD\nx\n").is_none());
        assert!(split_conflicts("rien\n").is_none());
    }

    /// Dépôt temporaire : fusion en conflit, détection, règlement, fin de la fusion, historique, annulation.
    #[test]
    fn merge_conflict_and_log() {
        let dir = std::env::temp_dir().join(format!("ruche-merge-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let git = |args: &[&str]| run(&dir, args).unwrap();
        git(&["init", "-q", "-b", "main"]);
        git(&["config", "user.email", "t@example.com"]);
        git(&["config", "user.name", "Test"]);
        git(&["config", "core.autocrlf", "false"]);
        std::fs::write(dir.join("f.txt"), "a\nb\n").unwrap();
        git(&["add", "-A"]);
        git(&["commit", "-qm", "base"]);
        git(&["switch", "-qc", "autre"]);
        std::fs::write(dir.join("f.txt"), "a\nleur\n").unwrap();
        git(&["commit", "-qam", "leur"]);
        git(&["switch", "-q", "main"]);
        std::fs::write(dir.join("f.txt"), "a\nmien\n").unwrap();
        git(&["commit", "-qam", "mien"]);
        assert!(run(&dir, &["merge", "autre"]).is_err());
        assert_eq!(operation(&dir), Some("merge"));
        let text = std::fs::read_to_string(dir.join("f.txt")).unwrap();
        let parts = split_conflicts(&text).unwrap();
        assert!(matches!(&parts[1], Part::Conflict { ours, theirs } if ours == "mien\n" && theirs == "leur\n"));
        std::fs::write(dir.join("f.txt"), "a\nmien\nleur\n").unwrap();
        git(&["add", "-A", "--", "f.txt"]);
        git(&["-c", "core.editor=true", "commit", "--no-edit"]);
        assert_eq!(operation(&dir), None);
        let log = parse_log(&git(&["log", "--format=%H%x1f%P%x1f%an%x1f%ad%x1f%s%x1f%D%x1e"]));
        assert_eq!(log.len(), 4);
        assert!(log[0].merge && log[0].refs.contains("main"));
        assert_eq!(log[3].subject, "base");
        assert_eq!(commit_files(&dir, &log[0].hash).unwrap(), ["f.txt"]);
        assert!(commit_of(&dir, "--help").is_err());
        let _ = std::fs::remove_dir_all(&dir);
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
