//! Agenda école + entreprise (§11.2) : calendriers ICS, par adresse (calendrier Outlook publié…) ou fichier .ics.
//!
//! Rust garde la liste (`agenda.json`) et une copie de chaque calendrier (`agenda/<id>.ics`, lisible hors ligne).
//! Le frontend lit le texte ICS et le découpe en événements.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

const MAX: u64 = 10_000_000;

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Calendar {
    id: String,
    name: String,
    /// `ecole`, `entreprise` ou `autre` : jours d'école et d'entreprise dans les vues.
    kind: String,
    color: String,
    /// Adresse https du calendrier ; absente = fichier importé.
    url: Option<String>,
}

fn dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("agenda"))
}

fn list_file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("agenda.json"))
}

fn load(app: &AppHandle) -> Result<Vec<Calendar>, String> {
    Ok(fs::read_to_string(list_file(app)?).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default())
}

fn save(app: &AppHandle, list: &[Calendar]) -> Result<Vec<Calendar>, String> {
    let f = list_file(app)?;
    crate::write_json(&f, &list)?;
    Ok(list.to_vec())
}

/// Copie locale d'un calendrier. L'id vient de agenda.json (lettres et chiffres), jamais d'un chemin.
fn cache(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
    Ok(dir(app)?.join(format!("{id}.ics")))
}

fn check_fields(name: &str, kind: &str, color: &str) -> Result<(), String> {
    if name.trim().is_empty() || name.chars().count() > 60 {
        return Err("nom invalide".into());
    }
    if !["ecole", "entreprise", "autre"].contains(&kind) {
        return Err("type de calendrier inconnu".into());
    }
    if !(color.len() == 7 && color.starts_with('#') && color[1..].chars().all(|c| c.is_ascii_hexdigit())) {
        return Err("couleur invalide".into());
    }
    Ok(())
}

/// `webcal://` (lien d'abonnement) devient `https://`. Seul https est accepté.
fn normalize_url(url: &str) -> Result<String, String> {
    let url = url.trim();
    let url = url.strip_prefix("webcal://").map(|r| format!("https://{r}")).unwrap_or_else(|| url.to_string());
    if !url.starts_with("https://") || url.len() > 2000 || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("adresse invalide : https:// ou webcal:// attendu".into());
    }
    Ok(url)
}

fn looks_like_ics(text: &str) -> bool {
    text.trim_start_matches('\u{feff}').trim_start().starts_with("BEGIN:VCALENDAR")
}

fn fetch(url: &str) -> Result<String, String> {
    let out = crate::services::curl().args(["--max-time", "30", "--max-filesize", &MAX.to_string()]).arg(url).output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("calendrier injoignable : {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    if !looks_like_ics(&text) {
        return Err("cette adresse ne renvoie pas un calendrier ICS".into());
    }
    Ok(text)
}

fn new_id() -> String {
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("cal{:x}", n)
}

#[tauri::command(async)]
pub fn agenda_list(app: AppHandle) -> Result<Vec<Calendar>, String> {
    load(&app)
}

/// Abonnement par adresse : vérifié par un premier téléchargement.
#[tauri::command(async)]
pub fn agenda_add_url(app: AppHandle, name: String, url: String, kind: String, color: String) -> Result<Vec<Calendar>, String> {
    check_fields(&name, &kind, &color)?;
    let url = normalize_url(&url)?;
    let text = fetch(&url)?;
    let cal = Calendar { id: new_id(), name: name.trim().into(), kind, color, url: Some(url) };
    fs::create_dir_all(dir(&app)?).map_err(|e| e.to_string())?;
    fs::write(cache(&app, &cal.id)?, text).map_err(|e| e.to_string())?;
    let mut list = load(&app)?;
    list.push(cal);
    save(&app, &list)
}

/// Import d'un fichier .ics choisi dans le sélecteur (copié dans le dossier de Ruche). None = annulé.
#[tauri::command(async)]
pub fn agenda_add_file(app: AppHandle, name: String, kind: String, color: String) -> Result<Option<Vec<Calendar>>, String> {
    check_fields(&name, &kind, &color)?;
    let Some(picked) = app.dialog().file().add_filter("Calendrier", &["ics"]).blocking_pick_file() else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    add_file(&app, &path, name, kind, color).map(Some)
}

/// Importe un fichier .ics (copié dans le dossier de Ruche).
pub(crate) fn add_file(app: &AppHandle, path: &std::path::Path, name: String, kind: String, color: String) -> Result<Vec<Calendar>, String> {
    check_fields(&name, &kind, &color)?;
    let app = app.clone();
    if fs::metadata(path).map(|m| m.len() > MAX).unwrap_or(true) {
        return Err("fichier trop gros ou illisible".into());
    }
    let text = fs::read_to_string(path).map_err(|_| "fichier illisible (UTF-8 attendu)")?;
    if !looks_like_ics(&text) {
        return Err("ce fichier n'est pas un calendrier ICS".into());
    }
    let cal = Calendar { id: new_id(), name: name.trim().into(), kind, color, url: None };
    fs::create_dir_all(dir(&app)?).map_err(|e| e.to_string())?;
    fs::write(cache(&app, &cal.id)?, text).map_err(|e| e.to_string())?;
    let mut list = load(&app)?;
    list.push(cal);
    save(&app, &list)
}

#[tauri::command(async)]
pub fn agenda_update(app: AppHandle, id: String, name: String, kind: String, color: String) -> Result<Vec<Calendar>, String> {
    check_fields(&name, &kind, &color)?;
    let mut list = load(&app)?;
    let c = list.iter_mut().find(|c| c.id == id).ok_or("calendrier inconnu")?;
    c.name = name.trim().into();
    c.kind = kind;
    c.color = color;
    save(&app, &list)
}

#[tauri::command(async)]
pub fn agenda_remove(app: AppHandle, id: String) -> Result<Vec<Calendar>, String> {
    let mut list = load(&app)?;
    if let Some(c) = list.iter().find(|c| c.id == id) {
        let _ = fs::remove_file(cache(&app, &c.id)?);
    }
    list.retain(|c| c.id != id);
    save(&app, &list)
}

/// Texte ICS d'un calendrier. `refresh` : nouveau téléchargement (hors ligne : la dernière copie).
#[tauri::command(async)]
pub fn agenda_read(app: AppHandle, id: String, refresh: bool) -> Result<String, String> {
    let c = load(&app)?.into_iter().find(|c| c.id == id).ok_or("calendrier inconnu")?;
    let file = cache(&app, &c.id)?;
    // Calendrier venu d'un autre PC (synchronisation) : pas encore de copie ici
    if let (true, Some(url)) = (refresh || !file.is_file(), &c.url) {
        if let Ok(text) = fetch(url) {
            let _ = fs::create_dir_all(dir(&app)?);
            let _ = fs::write(&file, &text);
            return Ok(text);
        }
    }
    fs::read_to_string(&file).map_err(|_| match c.url {
        Some(_) => format!("{} : pas encore téléchargé", c.name),
        None => format!("{} : fichier .ics importé sur un autre PC, à importer aussi sur celui-ci", c.name),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_and_fields() {
        assert_eq!(normalize_url("webcal://outlook.office365.com/x/calendar.ics").unwrap(), "https://outlook.office365.com/x/calendar.ics");
        assert!(normalize_url("http://x.fr/a.ics").is_err() && normalize_url("file:///C:/a.ics").is_err() && normalize_url("https://a b").is_err());
        assert!(check_fields("Cours", "ecole", "#7c6cff").is_ok());
        assert!(check_fields("", "ecole", "#7c6cff").is_err() && check_fields("a", "x", "#7c6cff").is_err() && check_fields("a", "ecole", "red").is_err());
        assert!(looks_like_ics("\u{feff}BEGIN:VCALENDAR\r\n") && !looks_like_ics("<html>"));
    }
}
