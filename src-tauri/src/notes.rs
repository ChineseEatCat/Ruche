//! Notes (§6.10) : fichiers Markdown dans un dossier choisi par l'utilisateur, compatible Obsidian
//! (dossiers cachés ignorés, corbeille `.trash` comme Obsidian).
//!
//! Sécurité : le frontend ne donne que des chemins relatifs au dossier des notes, faits uniquement de
//! noms (pas de `..`, pas de lecteur) ; le dossier lui-même vient du sélecteur natif.

use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

#[derive(Serialize, Deserialize, Default)]
struct Config {
    folder: Option<String>,
}

fn config_file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("notes.json"))
}

pub(crate) fn folder(app: &AppHandle) -> Result<PathBuf, String> {
    let config: Config = fs::read_to_string(config_file(app)?).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    config.folder.map(PathBuf::from).filter(|p| p.is_dir()).ok_or_else(|| "choisis d'abord le dossier des notes".into())
}

/// `root` + chemin relatif fait uniquement de noms : impossible de sortir du dossier.
pub(crate) fn inside(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let rel = Path::new(rel);
    if rel.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err("chemin invalide".into());
    }
    Ok(root.join(rel))
}

/// Chemin relatif avec des `/`, tel que l'interface le manipule.
pub(crate) fn rel_of(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

/// Nom de fichier ou de dossier saisi : pas de caractère interdit par Windows, pas de nom caché.
fn valid_name(name: &str) -> Result<String, String> {
    let name = name.trim().trim_end_matches('.').to_string();
    if name.is_empty() || name.chars().count() > 120 || name.starts_with('.') || name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) {
        return Err("nom invalide (caractères interdits : \\ / : * ? \" < > |)".into());
    }
    Ok(name)
}

fn is_md(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("md"))
}

/// `nom.md`, ou `nom 2.md` s'il existe déjà.
fn unique(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    (1..)
        .map(|i| dir.join(if i == 1 { format!("{stem}{ext}") } else { format!("{stem} {i}{ext}") }))
        .find(|p| !p.exists())
        .unwrap()
}

#[derive(Serialize)]
pub struct Node {
    name: String,
    path: String,
    dir: bool,
    children: Vec<Node>,
}

fn walk(root: &Path, dir: &Path, depth: usize) -> Vec<Node> {
    let mut out: Vec<Node> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                return None; // .obsidian, .trash, .git
            }
            if path.is_dir() {
                let children = if depth < 12 { walk(root, &path, depth + 1) } else { Vec::new() };
                Some(Node { name, path: rel_of(root, &path), dir: true, children })
            } else if is_md(&path) {
                Some(Node { name: name[..name.len() - 3].to_string(), path: rel_of(root, &path), dir: false, children: Vec::new() })
            } else {
                None
            }
        })
        .collect();
    out.sort_by(|a, b| b.dir.cmp(&a.dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    out
}

#[derive(Serialize)]
pub struct Tree {
    folder: String,
    tree: Vec<Node>,
}

/// Dossier des notes et son arborescence ; None si le dossier n'est pas encore choisi.
#[tauri::command(async)]
pub fn notes_tree(app: AppHandle) -> Result<Option<Tree>, String> {
    let Ok(root) = folder(&app) else { return Ok(None) };
    Ok(Some(Tree { folder: root.to_string_lossy().to_string(), tree: walk(&root, &root, 0) }))
}

#[tauri::command(async)]
pub fn notes_pick_folder(app: AppHandle) -> Result<Option<Tree>, String> {
    let Some(picked) = app.dialog().file().set_title("Dossier des notes (un coffre Obsidian convient)").blocking_pick_folder() else {
        return notes_tree(app);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    let f = config_file(&app)?;
    fs::create_dir_all(f.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::write(f, serde_json::to_string_pretty(&Config { folder: Some(path.to_string_lossy().to_string()) }).unwrap()).map_err(|e| e.to_string())?;
    notes_tree(app)
}

fn note_path(app: &AppHandle, rel: &str) -> Result<PathBuf, String> {
    let p = inside(&folder(app)?, rel)?;
    if !is_md(&p) {
        return Err("seuls les fichiers .md sont des notes".into());
    }
    Ok(p)
}

#[tauri::command(async)]
pub fn note_read(app: AppHandle, path: String) -> Result<String, String> {
    fs::read_to_string(note_path(&app, &path)?).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn note_write(app: AppHandle, path: String, content: String) -> Result<(), String> {
    fs::write(note_path(&app, &path)?, content).map_err(|e| e.to_string())
}

/// Nouvelle note (`dir = true` : nouveau dossier) dans `parent`. Renvoie son chemin relatif.
#[tauri::command(async)]
pub fn note_create(app: AppHandle, parent: String, name: String, dir: bool) -> Result<String, String> {
    let root = folder(&app)?;
    let parent = inside(&root, &parent)?;
    let name = valid_name(&name)?;
    let target = if dir {
        let p = unique(&parent, &name, "");
        fs::create_dir_all(&p).map_err(|e| e.to_string())?;
        p
    } else {
        let p = unique(&parent, &name, ".md");
        fs::write(&p, format!("# {name}\n\n")).map_err(|e| e.to_string())?;
        p
    };
    Ok(rel_of(&root, &target))
}

/// Renomme une note ou un dossier (même emplacement). Renvoie le nouveau chemin relatif.
#[tauri::command(async)]
pub fn note_rename(app: AppHandle, path: String, name: String) -> Result<String, String> {
    let root = folder(&app)?;
    let from = inside(&root, &path)?;
    if path.is_empty() || !from.exists() {
        return Err("introuvable".into());
    }
    let name = valid_name(&name)?;
    let to = from.with_file_name(if from.is_dir() { name } else { format!("{name}.md") });
    if to.exists() {
        return Err("ce nom existe déjà".into());
    }
    fs::rename(&from, &to).map_err(|e| e.to_string())?;
    Ok(rel_of(&root, &to))
}

/// Met à la corbeille du coffre (`.trash`, comme Obsidian) : récupérable, rien n'est effacé.
#[tauri::command(async)]
pub fn note_trash(app: AppHandle, path: String) -> Result<(), String> {
    let root = folder(&app)?;
    let from = inside(&root, &path)?;
    if path.is_empty() || !from.exists() {
        return Err("introuvable".into());
    }
    let trash = root.join(".trash");
    fs::create_dir_all(&trash).map_err(|e| e.to_string())?;
    let stem = from.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let ext = from.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    fs::rename(&from, unique(&trash, &stem, &ext)).map_err(|e| e.to_string())
}

#[derive(Serialize)]
pub struct Hit {
    path: String,
    name: String,
    /// Ligne trouvée (0 = nom de la note).
    line: usize,
    text: String,
}

fn md_files(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if e.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if p.is_dir() && depth < 12 {
            md_files(&p, depth + 1, out);
        } else if is_md(&p) {
            out.push(p);
        }
    }
}

/// Recherche plein texte (sans accents ni casse) dans les noms et le contenu des notes.
#[tauri::command(async)]
pub fn notes_search(app: AppHandle, text: String) -> Result<Vec<Hit>, String> {
    let root = folder(&app)?;
    let needle = fold(text.trim());
    if needle.chars().count() < 2 {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    md_files(&root, 0, &mut files);
    let mut hits = Vec::new();
    for f in files {
        let name = f.file_stem().unwrap_or_default().to_string_lossy().to_string();
        let path = rel_of(&root, &f);
        if fold(&name).contains(&needle) {
            hits.push(Hit { path: path.clone(), name: name.clone(), line: 0, text: String::new() });
        }
        let Ok(content) = fs::read_to_string(&f) else { continue };
        for (i, line) in content.lines().enumerate().filter(|(_, l)| fold(l).contains(&needle)).take(5) {
            hits.push(Hit { path: path.clone(), name: name.clone(), line: i + 1, text: line.trim().chars().take(160).collect() });
        }
        if hits.len() >= 200 {
            break;
        }
    }
    Ok(hits)
}

/// Minuscules sans accents : « Été » trouve « ete ».
pub(crate) fn fold(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'á' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' | 'í' => 'i',
            'ô' | 'ö' | 'ó' => 'o',
            'ù' | 'û' | 'ü' | 'ú' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_inside() {
        let root = Path::new(r"C:\notes");
        assert!(inside(root, "cours/rust.md").is_ok());
        assert!(inside(root, "").is_ok());
        assert!(inside(root, "../secret.md").is_err());
        assert!(inside(root, r"C:\Windows\win.ini").is_err());
        assert!(inside(root, "/etc").is_err());
    }

    #[test]
    fn names() {
        assert_eq!(valid_name(" Cours  ").unwrap(), "Cours");
        assert!(valid_name("a/b").is_err() && valid_name(".cache").is_err() && valid_name("").is_err());
        assert_eq!(fold("Été Ça"), "ete ca");
    }
}
