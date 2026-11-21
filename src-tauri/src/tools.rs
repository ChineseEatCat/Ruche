//! Boîte à outils : installation des logiciels du catalogue avec winget, QR codes.

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde::Serialize;

use crate::services;

/// Paquets winget du catalogue (src/data/tools.ts). Seuls ceux-là peuvent être installés depuis l'interface.
const PACKAGES: &[&str] = &[
    "Notion.Notion",
    "Obsidian.Obsidian",
    "Doist.Todoist",
    "Microsoft.VisualStudioCode",
    "JetBrains.Toolbox",
    "Git.Git",
    "Docker.DockerDesktop",
    "Postman.Postman",
    "DBeaver.DBeaver.Community",
    "Figma.Figma",
    "JGraph.Draw",
    "Anki.Anki",
    "Bitwarden.Bitwarden",
];

const AGREE: &[&str] = &["--source", "winget", "--accept-source-agreements", "--disable-interactivity"];

fn winget() -> Command {
    // Alias d'exécution installé avec App Installer ; repli sur le PATH
    let alias = std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join(r"Microsoft\WindowsApps\winget.exe"));
    let mut cmd = Command::new(alias.filter(|p| p.exists()).unwrap_or_else(|| "winget".into()));
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    services::win::no_window(&mut cmd);
    cmd
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageState {
    /// Version installée, absente si le logiciel n'est pas installé (ou installé hors winget).
    version: Option<String>,
    /// Version plus récente disponible.
    available: Option<String>,
}

/// État des logiciels du catalogue : installés (export JSON de winget) et mises à jour disponibles.
#[tauri::command(async)]
pub fn winget_status() -> Result<HashMap<String, PackageState>, String> {
    let file = std::env::temp_dir().join(format!("ruche-winget-{}.json", std::process::id()));
    let out = winget().arg("export").arg("-o").arg(&file).arg("--include-versions").args(AGREE).output();
    let out = out.map_err(|_| "winget introuvable : installe « App Installer » depuis le Microsoft Store".to_string())?;
    let json = std::fs::read_to_string(&file);
    let _ = std::fs::remove_file(&file);
    let json = json.map_err(|_| format!("winget export a échoué : {}", last_line(&out.stdout)))?;
    let installed = parse_export(&json);

    let upgrade = winget().arg("upgrade").args(AGREE).output().map_err(|e| e.to_string())?;
    let available = parse_upgrade(&String::from_utf8_lossy(&upgrade.stdout));

    Ok(PACKAGES
        .iter()
        .map(|id| {
            let key = id.to_lowercase();
            let state = PackageState { version: installed.get(&key).cloned(), available: available.get(&key).cloned() };
            (id.to_string(), state)
        })
        .collect())
}

/// Installe ou met à jour un logiciel du catalogue (`install` ou `upgrade`). Bloque jusqu'à la fin.
#[tauri::command(async)]
pub fn winget_install(id: String, upgrade: bool) -> Result<(), String> {
    let id = PACKAGES.iter().find(|p| **p == id).ok_or("logiciel inconnu")?;
    let out = winget()
        .arg(if upgrade { "upgrade" } else { "install" })
        .args(["--id", id, "--exact", "--silent", "--accept-package-agreements"])
        .args(AGREE)
        .output()
        .map_err(|_| "winget introuvable : installe « App Installer » depuis le Microsoft Store".to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(last_line(&out.stdout))
    }
}

/// `{"Sources":[{"Packages":[{"PackageIdentifier":…, "Version":…}]}]}` → id en minuscules → version.
fn parse_export(json: &str) -> HashMap<String, String> {
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    let mut map = HashMap::new();
    for source in v["Sources"].as_array().into_iter().flatten() {
        for p in source["Packages"].as_array().into_iter().flatten() {
            if let Some(id) = p["PackageIdentifier"].as_str() {
                map.insert(id.to_lowercase(), p["Version"].as_str().unwrap_or("?").to_string());
            }
        }
    }
    map
}

/// Tableau de `winget upgrade` (colonnes Nom, ID, Version, Disponible) : la version disponible est
/// le dernier mot de la ligne qui contient l'ID. Les noms et versions peuvent contenir des espaces.
fn parse_upgrade(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in text.split(['\r', '\n']) {
        let words: Vec<&str> = line.split_whitespace().collect();
        let Some(last) = words.last() else { continue };
        for id in PACKAGES {
            if words.iter().any(|w| w.eq_ignore_ascii_case(id)) && !last.eq_ignore_ascii_case(id) {
                map.insert(id.to_lowercase(), last.to_string());
            }
        }
    }
    map
}

/// Dernière ligne utile de la sortie de winget (le message d'erreur), sans les animations de progression.
fn last_line(out: &[u8]) -> String {
    let text = String::from_utf8_lossy(out);
    let line = text.split(['\r', '\n']).map(str::trim).rfind(|l| l.chars().any(char::is_alphabetic));
    line.unwrap_or("échec de winget").to_string()
}

#[derive(Serialize)]
pub struct Qr {
    size: usize,
    /// Modules sombres, ligne par ligne (`size` × `size`).
    dark: Vec<bool>,
}

/// QR code d'un texte (lien, Wi-Fi…), calculé sur le PC.
#[tauri::command]
pub fn qr_code(text: String) -> Result<Qr, String> {
    let code = qrcode::QrCode::new(text.as_bytes()).map_err(|_| "texte trop long pour un QR code".to_string())?;
    let dark = code.to_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect();
    Ok(Qr { size: code.width(), dark })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrade_table() {
        let text = "Nom   ID   Version   Disponible\r\n-----\r\n\
                    Microsoft Visual Studio Code (User)   Microsoft.VisualStudioCode   1.95.0   1.96.2\r\n\
                    AnyDesk   AnyDesk.AnyDesk   ad 9.0.10   9.8.4\r\n\
                    Git   Git.Git   2.51.2   2.56.1\r\n";
        let m = parse_upgrade(text);
        assert_eq!(m.get("microsoft.visualstudiocode").map(String::as_str), Some("1.96.2"));
        assert_eq!(m.get("git.git").map(String::as_str), Some("2.56.1"));
        assert_eq!(m.len(), 2);
    }

    #[test]
    fn export_json() {
        let json = r#"{"Sources":[{"Packages":[{"PackageIdentifier":"Git.Git","Version":"2.51.2"}]}]}"#;
        assert_eq!(parse_export(json).get("git.git").map(String::as_str), Some("2.51.2"));
        assert!(parse_export("pas du json").is_empty());
    }

    /// Lance le vrai winget : `cargo test --lib tools::tests::live -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live() {
        let s = winget_status().unwrap();
        for (id, p) in &s {
            println!("{id}: {:?} -> {:?}", p.version, p.available);
        }
        assert_eq!(s.len(), PACKAGES.len());
    }

    #[test]
    fn qr() {
        let q = qr_code("https://exemple.pinggy.link".into()).unwrap();
        assert_eq!(q.dark.len(), q.size * q.size);
        assert!(winget_install("cmd.exe".into(), false).is_err());
    }
}
