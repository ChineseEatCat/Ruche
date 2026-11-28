//! Sauvegarde du travail pas encore poussé (Paramètres > Système) : fichiers modifiés ou nouveaux (`git status`)
//! et fichiers des commits absents de tout dépôt distant, copiés dans
//! `<OneDrive>\Ruche\Sauvegardes\<projet>\<AAAA-MM-JJ_HH-MM>`. Une copie seulement si quelque chose a changé
//! depuis la précédente ; 7 jours gardés. Jamais de `.env*`, de clés privées ni de fichier de plus de 50 Mo :
//! OneDrive est en ligne.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::projects::git;

const MAX_FILE: u64 = 50_000_000;
const KEEP: Duration = Duration::from_secs(7 * 24 * 3600);

/// Fichier jamais copié : secrets d'environnement et clés privées.
fn secret(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    name.starts_with(".env")
        || name.starts_with("id_rsa")
        || name.starts_with("id_ed25519")
        || [".pem", ".key", ".p12", ".pfx", ".kdbx"].iter().any(|e| name.ends_with(e))
}

/// Chemins de `git status --porcelain -z` encore présents (supprimés exclus ; renommés : le nouveau nom).
fn status_paths(out: &str) -> Vec<String> {
    let mut paths = Vec::new();
    let mut parts = out.split('\0');
    while let Some(entry) = parts.next() {
        if entry.len() < 4 {
            continue;
        }
        let (xy, path) = entry.split_at(3);
        if xy.starts_with('R') || xy.starts_with('C') {
            parts.next(); // ancien nom
        }
        if !xy.contains('D') {
            paths.push(path.to_string());
        }
    }
    paths
}

/// Fichiers à sauvegarder d'un dépôt, chemins relatifs avec `/`, sans doublons ni secrets.
fn pending_files(dir: &Path) -> Vec<String> {
    let mut files = git(dir, &["status", "--porcelain", "-z", "--untracked-files=all"]).map(|o| status_paths(&o)).unwrap_or_default();
    // Commits présents sur aucun dépôt distant (avec ou sans branche suivie)
    if let Some(out) = git(dir, &["log", "--name-only", "--format=", "-z", "HEAD", "--not", "--remotes"]) {
        files.extend(out.split(['\0', '\n']).map(str::trim).filter(|p| !p.is_empty()).map(String::from));
    }
    files.sort();
    files.dedup();
    files.retain(|p| !secret(p) && !p.split('/').any(|c| c == ".."));
    files
}

/// Dossier daté selon l'heure locale de Windows.
fn stamp() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{:04}-{:02}-{:02}_{:02}-{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute)
}

fn safe_name(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_alphanumeric() || " -_.".contains(c) { c } else { '_' }).collect();
    let s = s.trim().trim_matches('.').to_string();
    if s.is_empty() { "projet".into() } else { s }
}

/// Copies de plus de 7 jours supprimées (seulement les dossiers datés créés ici).
fn prune(project_dir: &Path) {
    let Ok(entries) = fs::read_dir(project_dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let dated = name.len() == 16 && name.chars().all(|c| c.is_ascii_digit() || c == '-' || c == '_');
        let old = e.metadata().and_then(|m| m.created()).is_ok_and(|t| t.elapsed().unwrap_or_default() > KEEP);
        if dated && old {
            let _ = fs::remove_dir_all(e.path());
        }
    }
}

#[derive(Serialize, Default)]
pub struct WorkBackup {
    /// Projets copiés cette fois-ci.
    projects: usize,
    files: usize,
}

#[tauri::command(async)]
pub fn work_backup(app: AppHandle) -> Result<WorkBackup, String> {
    let root = crate::drive::roots().into_iter().next().ok_or("OneDrive n'est pas synchronisé sur ce PC")?;
    let base = PathBuf::from(root.path).join(r"Ruche\Sauvegardes");
    let seen_file = app.path().app_data_dir().map_err(|e| e.to_string())?.join("worksave.json");
    // Empreinte de la dernière copie par projet : rien de neuf, pas de nouvelle copie
    let mut seen: HashMap<String, u64> = fs::read(&seen_file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let mut done = WorkBackup::default();
    for p in crate::projects::load(&app)? {
        let dir = PathBuf::from(&p.path);
        if !dir.join(".git").exists() {
            continue;
        }
        let files: Vec<(String, fs::Metadata)> = pending_files(&dir)
            .into_iter()
            .filter_map(|f| fs::metadata(dir.join(&f)).ok().filter(|m| m.is_file() && m.len() <= MAX_FILE).map(|m| (f, m)))
            .collect();
        let target = base.join(safe_name(&p.name));
        prune(&target);
        if files.is_empty() {
            continue;
        }
        let mut h = DefaultHasher::new();
        for (f, m) in &files {
            (f, m.len(), m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok())).hash(&mut h);
        }
        let print = h.finish();
        if seen.get(&p.id) == Some(&print) {
            continue;
        }
        let dest = target.join(stamp());
        for (f, _) in &files {
            let to = dest.join(f);
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::copy(dir.join(f), &to).map_err(|e| format!("{f} : {e}"))?;
        }
        seen.insert(p.id.clone(), print);
        done.projects += 1;
        done.files += files.len();
    }
    let _ = fs::write(&seen_file, serde_json::to_vec(&seen).unwrap_or_default());
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_and_secrets() {
        let out = " M src/a.php\0?? notes/b.md\0R  new.txt\0old.txt\0 D gone.txt\0A  .env.local\0";
        assert_eq!(status_paths(out), ["src/a.php", "notes/b.md", "new.txt", ".env.local"]);
        assert!(secret(".env.local") && secret("config/jwt/private.pem") && secret("id_ed25519") && !secret("src/env.php"));
        assert_eq!(safe_name("Mon projet: v2"), "Mon projet_ v2");
    }
}
