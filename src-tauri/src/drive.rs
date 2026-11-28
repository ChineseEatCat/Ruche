//! Drive > OneDrive (§6.9) : explorateur natif des dossiers synchronisés (OneDrive perso, OneDrive école /
//! pro, Google Drive pour ordinateur s'il est installé). Pas de webview, pas de compte : Windows synchronise.
//!
//! Sécurité : racines détectées ici ; le frontend ne donne qu'un id de racine et un chemin relatif fait
//! de noms. Les programmes et scripts ne s'ouvrent pas depuis Ruche (« Afficher dans l'Explorateur »).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

use crate::notes::{fold, inside, rel_of};

#[derive(Serialize, Clone)]
pub struct DriveRoot {
    id: String,
    name: String,
    pub(crate) path: String,
}

/// Dossiers synchronisés présents sur le PC.
pub(crate) fn roots() -> Vec<DriveRoot> {
    let mut out: Vec<DriveRoot> = Vec::new();
    let mut add = |id: &str, name: String, path: PathBuf| {
        if path.is_dir() && !out.iter().any(|r| Path::new(&r.path) == path) {
            out.push(DriveRoot { id: id.into(), name, path: path.to_string_lossy().to_string() });
        }
    };
    let env = |k: &str| std::env::var(k).ok().map(PathBuf::from);
    // OneDriveConsumer : compte perso ; OneDrive : celui par défaut (perso, ou pro s'il n'y a que lui)
    if let Some(p) = env("OneDriveConsumer").or_else(|| env("OneDrive")) {
        add("onedrive", "OneDrive".into(), p);
    }
    if let Some(p) = env("OneDriveCommercial") {
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "OneDrive pro".into());
        add("onedrive-pro", name, p);
    }
    // Google Drive pour ordinateur : lecteur virtuel (G:\Mon Drive)
    for letter in 'D'..='Z' {
        for sub in ["Mon Drive", "My Drive"] {
            add("gdrive-local", "Google Drive (ordinateur)".into(), PathBuf::from(format!("{letter}:\\{sub}")));
        }
    }
    out
}

/// Racines trouvées par le dernier `drive_roots` : la navigation ne resonde pas les lettres de lecteur
/// (un lecteur réseau déconnecté fait attendre Windows plusieurs secondes à chaque essai).
static CACHE: Mutex<Vec<DriveRoot>> = Mutex::new(Vec::new());

fn root(id: &str) -> Result<PathBuf, String> {
    let mut cache = CACHE.lock().unwrap();
    if !cache.iter().any(|r| r.id == id) {
        *cache = roots();
    }
    cache.iter().find(|r| r.id == id).map(|r| PathBuf::from(&r.path)).ok_or_else(|| "dossier synchronisé introuvable".into())
}

#[tauri::command(async)]
pub fn drive_roots() -> Vec<DriveRoot> {
    let list = roots();
    *CACHE.lock().unwrap() = list.clone();
    list
}

#[derive(Serialize)]
pub struct Entry {
    name: String,
    path: String,
    dir: bool,
    size: u64,
    /// Secondes Unix.
    modified: u64,
    /// OneDrive seulement : `cloud` (en ligne uniquement), `pinned` (toujours conservé sur l'appareil) ou `local`.
    sync: Option<&'static str>,
}

/// État d'un fichier OneDrive d'après ses attributs Windows (fichiers à la demande).
// ponytail: pas d'état « en cours de synchronisation » ni d'erreur (API Cloud Files / propriétés du shell) ; à ajouter si utile
fn sync_state(attrs: u32) -> &'static str {
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x4_0000;
    const PINNED: u32 = 0x8_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
    if attrs & PINNED != 0 {
        "pinned"
    } else if attrs & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0 {
        "cloud"
    } else {
        "local"
    }
}

/// Racine synchronisée par OneDrive (les autres n'ont pas d'attributs de fichiers à la demande).
fn is_onedrive(root_id: &str) -> bool {
    root_id.starts_with("onedrive")
}

fn entry(root: &Path, e: &fs::DirEntry, onedrive: bool) -> Option<Entry> {
    let name = e.file_name().to_string_lossy().to_string();
    if name.eq_ignore_ascii_case("desktop.ini") || name.starts_with('~') {
        return None;
    }
    // Métadonnées locales : un fichier « à la demande » n'est pas téléchargé pour autant
    let meta = e.metadata().ok()?;
    let modified = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    let sync = onedrive.then(|| sync_state(std::os::windows::fs::MetadataExt::file_attributes(&meta)));
    Some(Entry { name, path: rel_of(root, &e.path()), dir: meta.is_dir(), size: if meta.is_dir() { 0 } else { meta.len() }, modified, sync })
}

fn sort(list: &mut [Entry]) {
    list.sort_by(|a, b| b.dir.cmp(&a.dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
}

#[tauri::command(async)]
pub fn drive_list(root_id: String, path: String) -> Result<Vec<Entry>, String> {
    let root = root(&root_id)?;
    let dir = inside(&root, &path)?;
    let onedrive = is_onedrive(&root_id);
    let mut list: Vec<Entry> = fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten().filter_map(|e| entry(&root, &e, onedrive)).collect();
    sort(&mut list);
    Ok(list)
}

/// Recherche par nom dans tout le dossier synchronisé (300 résultats au plus).
#[tauri::command(async)]
pub fn drive_search(root_id: String, text: String) -> Result<Vec<Entry>, String> {
    let root = root(&root_id)?;
    let needle = fold(text.trim());
    if needle.chars().count() < 2 {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    let mut stack = vec![(root.clone(), 0)];
    let mut visited = 0;
    // ponytail: parcours plafonné à 50 000 éléments ; un index si les dossiers deviennent énormes
    while let Some((dir, depth)) = stack.pop() {
        for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
            visited += 1;
            let Some(item) = entry(&root, &e, is_onedrive(&root_id)) else { continue };
            if item.dir && depth < 12 {
                stack.push((e.path(), depth + 1));
            }
            if fold(&item.name).contains(&needle) {
                found.push(item);
            }
            if found.len() >= 300 || visited > 50_000 {
                sort(&mut found);
                return Ok(found);
            }
        }
    }
    sort(&mut found);
    Ok(found)
}

/// Extensions qui lancent un programme : jamais ouvertes depuis Ruche.
const RUNNABLE: &[&str] = &[
    "exe", "com", "bat", "cmd", "msi", "msix", "appx", "ps1", "psm1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "scr", "pif", "lnk", "hta", "cpl",
    "reg", "jar", "url", "appref-ms",
];

/// Ouvre un fichier avec son application par défaut, ou un dossier dans l'Explorateur.
#[tauri::command(async)]
pub fn drive_open(app: AppHandle, root_id: String, path: String) -> Result<(), String> {
    let target = inside(&root(&root_id)?, &path)?;
    let ext = target.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if target.is_file() && RUNNABLE.contains(&ext.as_str()) {
        return Err(format!("Les fichiers .{ext} ne s'ouvrent pas depuis Ruche : utilise « Afficher dans l'Explorateur »"));
    }
    app.opener().open_path(target.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
}

/// Sélectionne l'élément dans l'Explorateur Windows.
#[tauri::command(async)]
pub fn drive_reveal(app: AppHandle, root_id: String, path: String) -> Result<(), String> {
    let target = inside(&root(&root_id)?, &path)?;
    app.opener().reveal_item_in_dir(target).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn sync_states() {
        // Normal, en ligne uniquement (OneDrive actuel, ancien), toujours conservé
        assert_eq!(super::sync_state(0x20), "local");
        assert_eq!(super::sync_state(0x40_0020), "cloud");
        assert_eq!(super::sync_state(0x1000), "cloud");
        assert_eq!(super::sync_state(0x8_0020), "pinned");
    }

    /// Dossiers réels : `cargo test -- --ignored --nocapture real_roots`
    #[test]
    #[ignore]
    fn real_roots() {
        for r in super::roots() {
            println!("{} · {} · {}", r.id, r.name, r.path);
        }
    }
}
