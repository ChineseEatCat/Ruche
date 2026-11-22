//! Fichiers déposés sur la fenêtre de Ruche : un dossier devient un projet, un `.ics` va dans l'agenda,
//! un `.md` dans Notes, un `.exe` dans les applications, un `.sql` dans une base (`databases::db_import`).
//!
//! Sécurité : les chemins viennent de l'événement de dépôt de Windows, reçu ici. L'interface ne renvoie
//! qu'un numéro (`index`) : jamais un chemin qu'elle aurait fabriqué.

use std::path::PathBuf;
use std::sync::Mutex;

use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Default)]
pub struct Dropped(Mutex<Vec<PathBuf>>);

#[derive(Serialize, Clone)]
struct DropItem {
    index: usize,
    name: String,
    /// `folder`, `ics`, `md`, `exe`, `sql` ou `other`.
    kind: &'static str,
}

fn kind(p: &std::path::Path) -> &'static str {
    if p.is_dir() {
        return "folder";
    }
    match p.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
        Some("ics") => "ics",
        Some("md" | "markdown") => "md",
        Some("exe") => "exe",
        Some("sql") => "sql",
        _ => "other",
    }
}

/// Dépôt sur la webview principale : chemins gardés ici, liste envoyée à l'interface.
pub fn received(app: &AppHandle, paths: &[PathBuf]) {
    let items: Vec<DropItem> = paths
        .iter()
        .take(20)
        .enumerate()
        .map(|(index, p)| DropItem { index, name: p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), kind: kind(p) })
        .collect();
    *app.state::<Dropped>().0.lock().unwrap() = paths.iter().take(20).cloned().collect();
    let _ = app.emit_to("main", "files-dropped", items);
}

/// Chemin du fichier déposé n° `index`, s'il est du type attendu.
pub(crate) fn dropped_path(app: &AppHandle, index: usize, expected: &str) -> Result<PathBuf, String> {
    let path = app.state::<Dropped>().0.lock().unwrap().get(index).cloned().ok_or("fichier déposé introuvable")?;
    if kind(&path) != expected {
        return Err("type de fichier inattendu".into());
    }
    Ok(path)
}

/// Range le fichier déposé n° `index` : `project`, `agenda`, `note` ou `app`.
#[tauri::command(async)]
pub fn drop_apply(app: AppHandle, index: usize, action: String, profile_id: String) -> Result<Value, String> {
    let path = app.state::<Dropped>().0.lock().unwrap().get(index).cloned().ok_or("fichier déposé introuvable")?;
    let stem = path.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    match (action.as_str(), kind(&path)) {
        ("project", "folder") => crate::projects::add_dir(&app, profile_id, &path).map(|p| json!(p)),
        ("agenda", "ics") => crate::agenda::add_file(&app, &path, stem.chars().take(60).collect(), "autre".into(), "#4cb3ff".into()).map(|_| Value::Null),
        ("app", "exe") => crate::apps::add_exe(&app, &path).map(|a| json!(a)),
        ("note", "md") => {
            let root = crate::notes::folder(&app)?;
            let name = path.file_name().ok_or("nom invalide")?;
            // Jamais d'écrasement : `note (2).md`…
            let mut target = root.join(name);
            let mut n = 2;
            while target.exists() {
                target = root.join(format!("{stem} ({n}).md"));
                n += 1;
            }
            std::fs::copy(&path, &target).map_err(|e| e.to_string())?;
            Ok(json!(target.strip_prefix(&root).unwrap_or(&target).to_string_lossy().replace('\\', "/")))
        }
        _ => Err("action impossible pour ce fichier".into()),
    }
}
