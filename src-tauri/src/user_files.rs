//! Fichiers importés par l'utilisateur (logo de l'app, avatar, police).
//! Stockés dans `<app_data>/identity/<kind>-<horodatage>.<ext>` (nom unique : l'interface recharge l'image). Le chemin n'est jamais pris tel quel
//! du frontend : il est reconstruit à partir d'un `kind` et d'une `ext` en liste blanche.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Manager};

const MAX_SIZE: usize = 5 * 1024 * 1024;

fn allowed_exts(kind: &str) -> Option<&'static [&'static str]> {
    match kind {
        "logo" | "avatar" => Some(&["png", "jpg", "jpeg", "webp", "gif", "svg"]),
        "font" => Some(&["ttf", "otf", "woff", "woff2"]),
        _ => None,
    }
}

fn validate(kind: &str, ext: &str) -> Result<(), String> {
    let exts = allowed_exts(kind).ok_or("type de fichier inconnu")?;
    if exts.contains(&ext) { Ok(()) } else { Err(format!("extension .{ext} non acceptée")) }
}

fn identity_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("identity"))
}

fn header<'a>(request: &'a Request<'_>, name: &str) -> Result<&'a str, String> {
    request
        .headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| format!("en-tête {name} manquant"))
}

/// Corps binaire brut + en-têtes `kind` et `ext`. Retourne le chemin relatif (`identity/logo-1700000000000.png`).
#[tauri::command]
pub fn save_user_file(app: AppHandle, request: Request<'_>) -> Result<String, String> {
    let InvokeBody::Raw(data) = request.body() else {
        return Err("corps binaire attendu".into());
    };
    let kind = header(&request, "kind")?;
    let ext = header(&request, "ext")?.to_ascii_lowercase();
    validate(kind, &ext)?;
    if data.len() > MAX_SIZE {
        return Err("fichier trop lourd (5 Mo maximum)".into());
    }

    let dir = identity_dir(&app)?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    remove_kind(&dir, kind);
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?.as_millis();
    let name = format!("{kind}-{stamp}.{ext}");
    fs::write(dir.join(&name), data).map_err(|e| e.to_string())?;
    Ok(format!("identity/{name}"))
}

/// Lit un fichier enregistré par `save_user_file`.
#[tauri::command]
pub fn read_user_file(app: AppHandle, path: String) -> Result<Response, String> {
    let name = parse(&path)?;
    let data = fs::read(identity_dir(&app)?.join(name)).map_err(|e| e.to_string())?;
    Ok(Response::new(data))
}

#[tauri::command]
pub fn delete_user_file(app: AppHandle, kind: String) -> Result<(), String> {
    allowed_exts(&kind).ok_or("type de fichier inconnu")?;
    remove_kind(&identity_dir(&app)?, &kind);
    Ok(())
}

/// Supprime les fichiers `<kind>-*` (une seule version par type).
fn remove_kind(dir: &Path, kind: &str) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with(&format!("{kind}-")) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// `identity/<kind>-<chiffres>.<ext>` → nom de fichier validé.
fn parse(path: &str) -> Result<&str, String> {
    let name = path.strip_prefix("identity/").ok_or("chemin invalide")?;
    let (stem, ext) = name.split_once('.').ok_or("chemin invalide")?;
    let (kind, stamp) = stem.split_once('-').ok_or("chemin invalide")?;
    if stamp.is_empty() || !stamp.bytes().all(|b| b.is_ascii_digit()) {
        return Err("chemin invalide".into());
    }
    validate(kind, ext)?;
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_rejects_traversal_and_unknown() {
        assert_eq!(parse("identity/logo-12.png"), Ok("logo-12.png"));
        assert_eq!(parse("identity/font-3.woff2"), Ok("font-3.woff2"));
        assert!(parse("identity/logo.png").is_err());
        assert!(parse("identity/../store.json").is_err());
        assert!(parse("identity/logo-1.png/../../x").is_err());
        assert!(parse("identity/logo-..\\x.png").is_err());
        assert!(parse("identity/logo-1.exe").is_err());
        assert!(parse("identity/font-1.png").is_err());
        assert!(parse("C:/Windows/win.ini").is_err());
    }
}
