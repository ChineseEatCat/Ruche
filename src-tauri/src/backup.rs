//! Paramètres > Données (§6.14) et sauvegarde sur OneDrive (§11.1).
//!
//! L'export réunit les données de l'interface (store.json, fournies par le frontend) et les fichiers JSON tenus
//! par Rust. Aucun secret : mots de passe et jetons sont dans le Gestionnaire d'identification Windows,
//! databases.json et github.json n'en contiennent pas, les fichiers .env des projets ne sont jamais lus ici.

use std::fs;
use std::path::PathBuf;
use std::time::UNIX_EPOCH;

use serde::Serialize;
use serde_json::{Map, Value};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

/// Fichiers de Rust inclus dans l'export, avec leur vérification à l'import.
const FILES: [&str; 6] = ["projects.json", "services.json", "databases.json", "notes.json", "system.json", "github.json"];
const MAX: usize = 20_000_000;

fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_data_dir().map_err(|e| e.to_string())
}

/// Le contenu a-t-il la forme attendue pour ce fichier ? (rien d'autre n'est écrit)
fn valid(name: &str, v: &Value) -> bool {
    let v = v.clone();
    match name {
        "projects.json" => serde_json::from_value::<Vec<crate::projects::Project>>(v).is_ok(),
        "services.json" => serde_json::from_value::<crate::services::Config>(v).is_ok(),
        "databases.json" => serde_json::from_value::<Vec<crate::databases::Connection>>(v).is_ok(),
        "system.json" => serde_json::from_value::<crate::system::System>(v).is_ok(),
        "github.json" => serde_json::from_value::<crate::github::Config>(v).is_ok(),
        "notes.json" => v.is_object(),
        _ => false,
    }
}

/// Fichiers JSON de Rust, pour l'export.
#[tauri::command(async)]
pub fn config_bundle(app: AppHandle) -> Result<Map<String, Value>, String> {
    let dir = data_dir(&app)?;
    Ok(FILES
        .iter()
        .filter_map(|f| {
            let v: Value = serde_json::from_str(&fs::read_to_string(dir.join(f)).ok()?).ok()?;
            Some((f.to_string(), v))
        })
        .collect())
}

/// Import : réécrit les fichiers connus, après vérification de chacun.
#[tauri::command(async)]
pub fn config_restore(app: AppHandle, files: Map<String, Value>) -> Result<(), String> {
    if let Some((name, _)) = files.iter().find(|(n, v)| !valid(n, v)) {
        return Err(format!("sauvegarde invalide ({name})"));
    }
    let dir = data_dir(&app)?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for (name, v) in files {
        fs::write(dir.join(&name), serde_json::to_string_pretty(&v).unwrap()).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// `<OneDrive>\Ruche\ruche-config.json`
fn onedrive_file() -> Result<PathBuf, String> {
    let root = crate::drive::roots().into_iter().next().ok_or("OneDrive n'est pas synchronisé sur ce PC")?;
    Ok(PathBuf::from(root.path).join(r"Ruche\ruche-config.json"))
}

/// Enregistre l'export : sur OneDrive, ou dans un fichier choisi. None = sélecteur annulé.
#[tauri::command(async)]
pub fn config_save(app: AppHandle, content: String, onedrive: bool) -> Result<Option<String>, String> {
    if content.len() > MAX || serde_json::from_str::<Value>(&content).is_err() {
        return Err("export invalide".into());
    }
    let path = if onedrive {
        onedrive_file()?
    } else {
        let Some(p) = app.dialog().file().set_file_name("ruche-config.json").add_filter("JSON", &["json"]).blocking_save_file() else {
            return Ok(None);
        };
        p.into_path().map_err(|e| e.to_string())?
    };
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::write(&path, content).map_err(|e| e.to_string())?;
    Ok(Some(path.to_string_lossy().to_string()))
}

/// Lit une sauvegarde : celle de OneDrive, ou un fichier choisi. None = sélecteur annulé.
#[tauri::command(async)]
pub fn config_load(app: AppHandle, onedrive: bool) -> Result<Option<String>, String> {
    let path = if onedrive {
        let f = onedrive_file()?;
        if !f.is_file() {
            return Err("aucune sauvegarde sur OneDrive".into());
        }
        f
    } else {
        let Some(p) = app.dialog().file().add_filter("JSON", &["json"]).blocking_pick_file() else {
            return Ok(None);
        };
        p.into_path().map_err(|e| e.to_string())?
    };
    if fs::metadata(&path).map(|m| m.len() as usize > MAX).unwrap_or(true) {
        return Err("fichier trop gros ou illisible".into());
    }
    fs::read_to_string(&path).map(Some).map_err(|e| e.to_string())
}

#[derive(Serialize)]
pub struct BackupInfo {
    path: String,
    /// Secondes Unix ; absent = pas encore de sauvegarde.
    modified: Option<u64>,
}

/// Emplacement de la sauvegarde OneDrive et sa date. None = OneDrive absent de ce PC.
#[tauri::command(async)]
pub fn config_backup_info() -> Option<BackupInfo> {
    let f = onedrive_file().ok()?;
    let modified = fs::metadata(&f).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs());
    Some(BackupInfo { path: f.to_string_lossy().to_string(), modified })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_shape() {
        assert!(valid("notes.json", &serde_json::json!({ "folder": null })));
        assert!(valid("projects.json", &serde_json::json!([])));
        assert!(!valid("projects.json", &serde_json::json!({ "x": 1 })));
        assert!(!valid("../evil.json", &serde_json::json!({})));
        assert!(!valid("store.json", &serde_json::json!({})));
    }
}
