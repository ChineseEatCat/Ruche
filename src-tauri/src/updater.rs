//! Mises à jour de Ruche depuis les releases GitHub du dépôt : tout passe par l'API, avec la connexion du
//! module GitHub si elle existe (seule voie tant que le dépôt est privé), sinon sans compte (dépôt public).
//! L'installeur n'est lancé qu'après vérification de sa signature avec la clé publique ci-dessous.
use std::fs;
use std::process::Command;

use base64::Engine;
use minisign_verify::{PublicKey, Signature};
use serde::Serialize;
use tauri::AppHandle;

use crate::github;

const REPO: &str = "ChineseEatCat/Ruche";
/// Clé publique de signature (`tauri signer`), la clé privée reste sur le PC de publication.
const PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDlBRENGRTUxODZGRDczRkQKUldUOWMvMkdVZjdjbW9wd2RBWVhXZmV2cUNFLzAxR0Y1cGpnNWZQTlRQY0RDMWMrbXpSTkNleDcK";

#[derive(Serialize)]
pub struct UpdateInfo {
    version: String,
    notes: Option<String>,
}

struct Release {
    version: String,
    notes: Option<String>,
    exe: String,
    sig: String,
}

fn get(app: &AppHandle, path: &str) -> Result<serde_json::Value, String> {
    if github::connected() { github::api(app, "GET", path) } else { github::public_get(path) }
}

/// Dernière release si elle est plus récente que la version installée.
fn latest(app: &AppHandle) -> Result<Option<Release>, String> {
    let v = get(app, &format!("/repos/{REPO}/releases/latest")).map_err(|e| {
        if e.contains("Not Found") { "dépôt de Ruche introuvable : privé, connecte-toi à GitHub (module GitHub) avec un compte qui y a accès".to_string() } else { e }
    })?;
    let version = v["tag_name"].as_str().unwrap_or_default().trim_start_matches('v').to_string();
    let remote = semver::Version::parse(&version).map_err(|_| format!("version de release invalide : {version}"))?;
    if remote <= app.package_info().version {
        return Ok(None);
    }
    // URL d'API de chaque fichier (les liens de téléchargement du site ne marchent pas sur un dépôt privé)
    let asset = |suffix: &str| {
        v["assets"].as_array().into_iter().flatten()
            .find(|a| a["name"].as_str().is_some_and(|n| n.ends_with(suffix)))
            .and_then(|a| a["url"].as_str())
            .filter(|u| u.starts_with(&format!("https://api.github.com/repos/{REPO}/releases/assets/")))
            .map(String::from)
    };
    Ok(Some(Release {
        version,
        notes: v["body"].as_str().map(String::from),
        exe: asset("-setup.exe").ok_or("installeur absent de la release")?,
        sig: asset("-setup.exe.sig").ok_or("signature (.sig) absente de la release")?,
    }))
}

/// Signature minisign de `tauri signer` : clé et signature sont des fichiers texte encodés en base64.
fn verify(data: &[u8], sig_b64: &str) -> Result<(), String> {
    let text = |b64: &str| {
        base64::engine::general_purpose::STANDARD.decode(b64.trim()).ok().and_then(|b| String::from_utf8(b).ok()).ok_or("signature illisible")
    };
    let key = PublicKey::decode(&text(PUBKEY)?).map_err(|e| e.to_string())?;
    let sig = Signature::decode(&text(sig_b64)?).map_err(|e| e.to_string())?;
    key.verify(data, &sig, true).map_err(|_| "signature invalide : installeur refusé".to_string())
}

/// Version plus récente publiée sur GitHub, ou None si Ruche est à jour.
#[tauri::command(async)]
pub fn update_check(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    Ok(latest(&app)?.map(|r| UpdateInfo { version: r.version, notes: r.notes }))
}

/// Notes de la release de la version installée (fenêtre « Nouveautés » après une mise à jour).
/// None sans release pour cette version (ou dépôt privé sans connexion GitHub).
#[tauri::command(async)]
pub fn release_notes(app: AppHandle) -> Option<String> {
    let v = get(&app, &format!("/repos/{REPO}/releases/tags/v{}", app.package_info().version)).ok()?;
    v["body"].as_str().filter(|b| !b.trim().is_empty()).map(String::from)
}

/// Télécharge l'installeur, vérifie sa signature, le lance en mode passif puis ferme Ruche (relancée après).
#[tauri::command(async)]
pub fn update_install(app: AppHandle) -> Result<(), String> {
    let r = latest(&app)?.ok_or("Ruche est déjà à jour")?;
    let dir = std::env::temp_dir().join("ruche-update");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let exe = dir.join(format!("Ruche_{}_x64-setup.exe", r.version));
    let sig = dir.join("setup.exe.sig");
    github::download(&r.exe, &exe)?;
    github::download(&r.sig, &sig)?;
    verify(&fs::read(&exe).map_err(|e| e.to_string())?, &fs::read_to_string(&sig).map_err(|e| e.to_string())?)?;
    // Arguments de l'installeur NSIS de Tauri : passif, mise à jour, relance de Ruche à la fin
    Command::new(&exe).args(["/P", "/UPDATE", "/R"]).spawn().map_err(|e| e.to_string())?;
    app.exit(0);
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn rejects_bad_signature() {
        assert!(super::verify(b"x", "pas du base64").is_err());
    }

    /// Installeur signé de `release/` (présent après une publication) : accepté, et refusé une fois modifié.
    #[test]
    fn accepts_signed_installer() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../release");
        for sig in std::fs::read_dir(&dir).ok().into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.to_string_lossy().ends_with("-setup.exe.sig")) {
            let mut exe = std::fs::read(sig.with_extension("")).unwrap();
            let sig = std::fs::read_to_string(sig).unwrap();
            super::verify(&exe, &sig).unwrap();
            exe[0] ^= 1;
            assert!(super::verify(&exe, &sig).is_err());
        }
    }
}
