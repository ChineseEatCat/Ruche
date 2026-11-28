//! Webviews enfants natives (§6.2) : espaces web, Mail, Chat, Drive.
//!
//! Sécurité (§9) : ce sont des sites externes. Leur label (`web/...`) n'est dans aucune capability,
//! elles n'ont donc accès à aucune commande Tauri. Seule la webview `main` reçoit leurs événements.
//!
//! Les webviews sont masquées / affichées, pour garder sessions et réactivité. Celles d'une autre catégorie
//! d'espaces sont fermées (`close_web_space`) pour libérer la mémoire ; la session reste dans leur dossier de données.

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use tauri::async_runtime::Mutex;
use tauri::webview::{PageLoadEvent, WebviewBuilder};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Rect, Url, Webview, WebviewUrl};

#[derive(Deserialize, Clone, Copy)]
pub struct Bounds {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl From<Bounds> for Rect {
    fn from(b: Bounds) -> Self {
        Rect {
            position: LogicalPosition::new(b.x, b.y).into(),
            size: LogicalSize::new(b.width.max(1.0), b.height.max(1.0)).into(),
        }
    }
}

/// État envoyé à la webview principale : adresse (barre d'outils) et titre (badges de non-lus).
/// `title` absent : simple changement de page, le titre arrive par son propre événement.
#[derive(Serialize, Clone)]
struct WebState {
    id: String,
    url: String,
    title: Option<String>,
}

/// `mail/outlook-ecole` : lettres, chiffres, `-`, `_`, `/`. Sert aussi de label de webview.
fn valid_id(id: &str) -> Result<(), String> {
    let ok = !id.is_empty() && id.len() <= 80 && id.chars().all(|c| c.is_ascii_alphanumeric() || "-_/".contains(c));
    if ok { Ok(()) } else { Err("identifiant de webview invalide".into()) }
}

/// Commandes de webview l'une après l'autre : créer une webview prend jusqu'à 2 s ; un « masquer » ou « fermer »
/// envoyé pendant ce temps ne la trouverait pas, et le site resterait affiché par-dessus une autre vue.
static ORDER: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

fn label(id: &str) -> String {
    format!("web/{id}")
}

fn webview(app: &AppHandle, id: &str) -> Result<Webview, String> {
    valid_id(id)?;
    app.get_webview(&label(id)).ok_or_else(|| "webview inexistante".into())
}

fn emit_state(app: &AppHandle, id: &str, url: String, title: Option<String>) {
    let _ = app.emit_to("main", "webspace-state", WebState { id: id.to_string(), url, title });
}

/// Affiche la webview `id` (créée au premier appel) à la position donnée, en pixels logiques.
/// `partition` : dossier de données WebView2 (sessions séparées, ex. un dossier par compte mail).
/// Async : `add_child` attend le thread principal, une commande synchrone y bloquerait.
#[tauri::command]
pub async fn show_web_space(app: AppHandle, id: String, url: String, partition: String, bounds: Bounds) -> Result<(), String> {
    valid_id(&id)?;
    let _order = ORDER.lock().await;
    if let Some(wv) = app.get_webview(&label(&id)) {
        wv.set_bounds(bounds.into()).map_err(|e| e.to_string())?;
        return wv.show().map_err(|e| e.to_string());
    }

    valid_id(&partition)?;
    if partition.contains('/') {
        return Err("partition invalide".into());
    }
    let url: Url = url.parse().map_err(|_| "adresse invalide")?;
    // http seulement pour un serveur local (Merise Studio)
    let local = url.scheme() == "http" && matches!(url.host_str(), Some("localhost" | "127.0.0.1"));
    if url.scheme() != "https" && !local {
        return Err("seules les adresses https sont acceptées".into());
    }

    let window = app.get_window("main").ok_or("fenêtre principale introuvable")?;
    let data_dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("webviews").join(&partition);

    let title_app = app.clone();
    let title_id = id.clone();
    let load_app = app.clone();
    let load_id = id.clone();
    let builder = WebviewBuilder::new(label(&id), WebviewUrl::External(url))
        .data_directory(data_dir)
        // Fichiers déposés : au site (pièce jointe, envoi sur Drive…), pas à Ruche
        .disable_drag_drop_handler()
        .on_document_title_changed(move |wv, title| {
            let url = wv.url().map(|u| u.to_string()).unwrap_or_default();
            emit_state(&title_app, &title_id, url, Some(title));
        })
        .on_page_load(move |_, payload| {
            if payload.event() == PageLoadEvent::Finished {
                emit_state(&load_app, &load_id, payload.url().to_string(), None);
            }
        });

    window
        .add_child(builder, LogicalPosition::new(bounds.x, bounds.y), LogicalSize::new(bounds.width, bounds.height))
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn hide_web_space(app: AppHandle, id: String) -> Result<(), String> {
    let _order = ORDER.lock().await;
    match webview(&app, &id) {
        Ok(wv) => wv.hide().map_err(|e| e.to_string()),
        Err(_) => Ok(()), // pas encore créée : rien à masquer
    }
}

#[tauri::command]
pub async fn set_web_space_bounds(app: AppHandle, id: String, bounds: Bounds) -> Result<(), String> {
    let _order = ORDER.lock().await;
    webview(&app, &id)?.set_bounds(bounds.into()).map_err(|e| e.to_string())
}

/// Ferme la webview (mémoire libérée) ; recréée au prochain affichage.
#[tauri::command]
pub async fn close_web_space(app: AppHandle, id: String) -> Result<(), String> {
    let _order = ORDER.lock().await;
    match webview(&app, &id) {
        Ok(wv) => wv.close().map_err(|e| e.to_string()),
        Err(_) => Ok(()),
    }
}

/// Met en pause une page masquée (WebView2 `TrySuspend`) : plus de processeur et moins de mémoire, sans perdre
/// la page ni la connexion. Elle reprend seule quand elle est réaffichée (`show`).
#[tauri::command]
pub async fn suspend_web_space(app: AppHandle, id: String) -> Result<(), String> {
    let _order = ORDER.lock().await;
    let Ok(wv) = webview(&app, &id) else { return Ok(()) };
    wv.with_webview(|pw| unsafe {
        use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_3;
        use windows::core::Interface;
        let controller = pw.controller();
        let mut visible = windows::core::BOOL::default();
        // Refusé par WebView2 sur une page visible
        if controller.IsVisible(&mut visible).is_err() || visible.as_bool() {
            return;
        }
        if let Ok(core) = controller.CoreWebView2().and_then(|c| c.cast::<ICoreWebView2_3>()) {
            let _ = core.TrySuspend(&webview2_com::TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(()))));
        }
    })
    .map_err(|e| e.to_string())
}

/// Ferme toutes les webviews externes : au chargement de l'interface (après un rechargement, celles d'avant
/// restaient affichées sans que l'interface le sache).
#[tauri::command]
pub async fn close_web_spaces(app: AppHandle) {
    let _order = ORDER.lock().await;
    for (label, wv) in app.webviews() {
        if label.starts_with("web/") {
            let _ = wv.close();
        }
    }
}

/// `back`, `forward` ou `reload`.
#[tauri::command]
pub async fn web_space_navigate(app: AppHandle, id: String, action: String) -> Result<(), String> {
    let wv = webview(&app, &id)?;
    match action.as_str() {
        "back" => wv.eval("history.back()"),
        "forward" => wv.eval("history.forward()"),
        "reload" => wv.reload(),
        _ => return Err("action inconnue".into()),
    }
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_safe_labels() {
        assert!(valid_id("mail/outlook-ecole").is_ok());
        assert!(valid_id("webspaces/ynov").is_ok());
        assert!(valid_id("").is_err());
        assert!(valid_id("../x").is_err());
        assert!(valid_id("a b").is_err());
        assert!(valid_id("main\\x").is_err());
    }
}

/// Icône d'un site, téléchargée côté Rust puis mise en cache (`favicons/`). Depuis la webview principale, certains
/// sites la refusent : Discord (Cloudflare, 403 avec un référent localhost), Gmail (Cross-Origin-Resource-Policy).
/// HTTPS uniquement, image uniquement, 1 Mo au plus.
#[tauri::command(async)]
pub fn site_icon(app: AppHandle, url: String) -> Result<tauri::ipc::Response, String> {
    if !url.starts_with("https://") || url.len() > 300 {
        return Err("adresse invalide".into());
    }
    let name: String = url[8..].chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' { c } else { '_' }).collect();
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("favicons");
    let file = dir.join(&name);
    if let Ok(data) = std::fs::read(&file) {
        return Ok(tauri::ipc::Response::new(data));
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!("{name}.part"));
    let mut cmd = crate::services::curl();
    cmd.args(["--max-time", "10", "--max-filesize", "1000000", "-w", "%{content_type}", "-o"]).arg(&tmp).arg(&url);
    crate::services::win::no_window(&mut cmd);
    let out = cmd.output().map_err(|e| e.to_string())?;
    let kind = String::from_utf8_lossy(&out.stdout).to_lowercase();
    if !out.status.success() || !kind.starts_with("image/") {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("pas d'icône ({})", kind.trim()));
    }
    std::fs::rename(&tmp, &file).map_err(|e| e.to_string())?;
    std::fs::read(&file).map(tauri::ipc::Response::new).map_err(|e| e.to_string())
}
