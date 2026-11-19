//! Corbeille de Ruche : ce qui est supprimé (projet, connexion, espace web, catégorie, événement) reste
//! restaurable 30 jours. `trash.json` dans le dossier de données de l'app, jamais de secret dedans
//! (le mot de passe d'une connexion reste dans le Gestionnaire d'identification jusqu'à la purge).

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager};

const DAYS: u64 = 30;
/// Éléments gérés par l'interface (store.json) : elle les remet elle-même en place.
const UI_KINDS: [&str; 3] = ["webspace", "category", "event"];

#[derive(Serialize, Deserialize, Clone)]
pub struct Item {
    id: String,
    /// `project`, `db`, `webspace`, `category` ou `event`.
    kind: String,
    label: String,
    /// Secondes Unix.
    deleted: u64,
    data: Value,
}

fn file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("trash.json"))
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn load(app: &AppHandle) -> Vec<Item> {
    file(app).ok().and_then(|f| fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save(app: &AppHandle, items: &[Item]) -> Result<(), String> {
    let f = file(app)?;
    if let Some(dir) = f.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    fs::write(f, serde_json::to_string_pretty(items).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

/// Suppression définitive : ce que l'élément garde ailleurs part aussi (mot de passe d'une connexion).
fn forget(item: &Item) {
    if item.kind == "db" {
        crate::databases::forget_secret(&item.data);
    }
}

pub(crate) fn put(app: &AppHandle, kind: &str, label: &str, data: Value) -> Result<(), String> {
    let mut items = load(app);
    let id = format!("{kind}-{:x}{:x}", now(), items.len());
    items.insert(0, Item { id, kind: kind.into(), label: label.chars().take(120).collect(), deleted: now(), data });
    save(app, &items)
}

/// Contenu de la corbeille ; ce qui a plus de 30 jours est supprimé pour de bon.
#[tauri::command(async)]
pub fn trash_list(app: AppHandle) -> Result<Vec<Item>, String> {
    let limit = now().saturating_sub(DAYS * 86_400);
    let (keep, old): (Vec<Item>, Vec<Item>) = load(&app).into_iter().partition(|i| i.deleted >= limit);
    if !old.is_empty() {
        old.iter().for_each(forget);
        save(&app, &keep)?;
    }
    Ok(keep)
}

/// Élément supprimé dans l'interface (espace web, catégorie, événement).
#[tauri::command(async)]
pub fn trash_put(app: AppHandle, kind: String, label: String, data: Value) -> Result<(), String> {
    if !UI_KINDS.contains(&kind.as_str()) {
        return Err("type inconnu".into());
    }
    if data.to_string().len() > 200_000 {
        return Err("élément trop gros".into());
    }
    put(&app, &kind, &label, data)
}

/// Sort un élément de la corbeille. Projets et connexions sont remis en place ici ; pour les autres,
/// l'interface reçoit l'élément et le remet dans ses données.
#[tauri::command(async)]
pub fn trash_restore(app: AppHandle, id: String) -> Result<Item, String> {
    let mut items = load(&app);
    let i = items.iter().position(|x| x.id == id).ok_or("élément introuvable")?;
    let item = items[i].clone();
    match item.kind.as_str() {
        "project" => crate::projects::restore(&app, item.data.clone())?,
        "db" => crate::databases::restore(&app, item.data.clone())?,
        _ => {}
    }
    items.remove(i);
    save(&app, &items)?;
    Ok(item)
}

/// Supprime pour de bon un élément, ou tout (`id` absent).
#[tauri::command(async)]
pub fn trash_delete(app: AppHandle, id: Option<String>) -> Result<(), String> {
    let items = load(&app);
    let (gone, keep): (Vec<Item>, Vec<Item>) = items.into_iter().partition(|x| id.as_ref().is_none_or(|id| &x.id == id));
    gone.iter().for_each(forget);
    save(&app, &keep)
}
