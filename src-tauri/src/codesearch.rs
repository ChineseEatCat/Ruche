//! Recherche dans le code des projets reliés (Ctrl+K) : fichiers du rendu (suivis par Git ou non ignorés),
//! sans dépendances, fichiers de verrouillage, fichiers minifiés, `.env*` ni binaires.

use std::fs;
use std::path::Path;

use serde::Serialize;
use tauri::AppHandle;

use crate::projects;

const MAX_HITS: usize = 30;
const MAX_SIZE: u64 = 512 * 1024;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeHit {
    project_id: String,
    /// Chemin absolu.
    file: String,
    /// Chemin relatif au projet.
    rel: String,
    line: u32,
    text: String,
}

/// Fichier à ne pas fouiller : dépendances, verrous, minifiés, `.env*` (valeurs jamais affichées).
fn skip(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    rel.split('/').any(|d| d == "vendor" || d == "node_modules")
        || name.starts_with(".env")
        || name.ends_with(".lock")
        || matches!(name, "package-lock.json" | "pnpm-lock.yaml" | "yarn.lock")
        || name.contains(".min.")
}

/// Lignes qui contiennent `needle` (déjà en minuscules) : numéro et texte raccourci.
fn hits_in(content: &str, needle: &str) -> Vec<(u32, String)> {
    content
        .lines()
        .enumerate()
        .filter(|(_, l)| l.to_lowercase().contains(needle))
        .map(|(i, l)| (i as u32 + 1, l.trim().chars().take(160).collect()))
        .collect()
}

#[tauri::command(async)]
pub fn code_search(app: AppHandle, ids: Vec<String>, text: String) -> Result<Vec<CodeHit>, String> {
    let needle = text.trim().to_lowercase();
    if needle.chars().count() < 3 {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for id in ids {
        let Ok(p) = projects::find(&app, &id) else { continue };
        let dir = Path::new(&p.path);
        for rel in projects::deliverable_files(dir).into_iter().filter(|f| !skip(f)) {
            let path = dir.join(&rel);
            if fs::metadata(&path).map_or(true, |m| m.len() > MAX_SIZE) {
                continue;
            }
            let Ok(bytes) = fs::read(&path) else { continue };
            if bytes.iter().take(8000).any(|b| *b == 0) {
                continue;
            }
            let content = String::from_utf8_lossy(&bytes);
            for (line, text) in hits_in(&content, &needle) {
                out.push(CodeHit { project_id: id.clone(), file: path.to_string_lossy().into_owned(), rel: rel.clone(), line, text });
                if out.len() >= MAX_HITS {
                    return Ok(out);
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_rules() {
        assert!(skip("vendor/a/b.php") && skip("front/node_modules/x.js") && skip(".env.local") && skip("composer.lock") && skip("public/app.min.js"));
        assert!(!skip("src/Controller/HomeController.php") && !skip("src/vendors.ts"));
        assert_eq!(hits_in("a\n  Find ME here  \nfindme\n", "find me"), vec![(2, "Find ME here".to_string())]);
    }
}
