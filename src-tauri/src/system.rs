//! Paramètres > Système (§6.14, §11.1) : démarrage avec Windows, zone de notification, raccourci global.
//!
//! - Démarrage : valeur `Ruche` dans `HKCU\…\Run` (aucun droit admin), lancée avec `--autostart`.
//! - Zone de notification : icône près de l'horloge, avec un menu rapide (applications favorites, services,
//!   ouverture). Avec l'option, le bouton ✕ cache la fenêtre au lieu de quitter. « Quitter » ferme vraiment.
//! - Raccourci global (ex. Alt+Espace) : affiche Ruche et ouvre la recherche, même en arrière-plan.

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Window, WindowEvent, Wry};
use tauri_plugin_global_shortcut::GlobalShortcutExt;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ};

use crate::services;

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VALUE: PCWSTR = w!("Ruche");
const TRAY: &str = "main";
/// Raccourcis proposés (chaîne vide = aucun).
pub const SHORTCUTS: [&str; 4] = ["Alt+Space", "Ctrl+Alt+Space", "Ctrl+Shift+Space", ""];

static CLOSE_TO_TRAY: AtomicBool = AtomicBool::new(false);
/// Applications favorites du profil actif : (id, nom), envoyées par l'interface.
static FAVORITES: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

fn default_shortcut() -> String {
    SHORTCUTS[0].into()
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct System {
    /// Lu dans le registre (source de vérité), pas dans le fichier.
    #[serde(default, skip_deserializing)]
    autostart: bool,
    #[serde(default)]
    close_to_tray: bool,
    #[serde(default = "default_shortcut")]
    shortcut: String,
}

impl Default for System {
    fn default() -> Self {
        System { autostart: false, close_to_tray: false, shortcut: default_shortcut() }
    }
}

fn file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("system.json"))
}

fn load(app: &AppHandle) -> System {
    let mut s: System = file(app).ok().and_then(|f| fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    s.autostart = autostart_enabled();
    s
}

fn autostart_enabled() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE, RRF_RT_REG_SZ, None, None, None) == ERROR_SUCCESS }
}

fn set_autostart(on: bool) -> Result<(), String> {
    let status = if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        // Chemin de l'exe entre guillemets, puis l'argument : pas de commande construite depuis le frontend
        let cmd: Vec<u16> = format!("\"{}\" --autostart", exe.display()).encode_utf16().chain([0]).collect();
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE, REG_SZ.0, Some(cmd.as_ptr().cast()), (cmd.len() * 2) as u32) }
    } else {
        let s = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE) };
        if s.0 == 2 { ERROR_SUCCESS } else { s } // déjà absente
    };
    if status == ERROR_SUCCESS { Ok(()) } else { Err(format!("registre : {}", windows::core::Error::from(status.to_hresult()).message())) }
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

// ---------- Raccourci global ----------

/// Appelé par le plugin global-shortcut : Ruche au premier plan, recherche ouverte.
pub fn on_shortcut(app: &AppHandle) {
    show_main(app);
    let _ = app.emit_to("main", "global-search", ());
}

fn apply_shortcut(app: &AppHandle, shortcut: &str) -> Result<(), String> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    if shortcut.is_empty() {
        return Ok(());
    }
    gs.register(shortcut).map_err(|_| format!("{} est déjà utilisé par une autre application", shortcut.replace("Space", "Espace")))
}

// ---------- Zone de notification ----------

fn build_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let menu = Menu::new(app)?;
    menu.append(&MenuItem::with_id(app, "open", "Ouvrir Ruche", true, None::<&str>)?)?;
    let favorites = FAVORITES.lock().unwrap().clone();
    if !favorites.is_empty() {
        let sub = Submenu::with_id(app, "apps", "Applications favorites", true)?;
        for (id, name) in favorites {
            sub.append(&MenuItem::with_id(app, format!("app:{id}"), name, true, None::<&str>)?)?;
        }
        menu.append(&sub)?;
    }
    if let Ok(config) = services::load_config(app) {
        if !config.services.is_empty() {
            let sub = Submenu::with_id(app, "services", "Services", true)?;
            for s in config.services {
                let on = services::is_running(app, &s.id);
                let label = format!("{} {} : {}", if on { "●" } else { "○" }, s.name, if on { "arrêter" } else { "démarrer" });
                sub.append(&MenuItem::with_id(app, format!("svc:{}", s.id), label, true, None::<&str>)?)?;
            }
            menu.append(&sub)?;
        }
    }
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(app, "quit", "Quitter", true, None::<&str>)?)?;
    Ok(menu)
}

/// Reconstruit le menu (favoris changés, service démarré ou arrêté).
pub fn refresh_tray(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let (Some(tray), Ok(menu)) = (handle.tray_by_id(TRAY), build_menu(&handle)) {
            let _ = tray.set_menu(Some(menu));
        }
    });
}

fn on_menu(app: &AppHandle, id: &str) {
    let app = app.clone();
    match id {
        "open" => show_main(&app),
        "quit" => ask_quit(&app),
        // Lancement et services hors du fil principal : rien ne bloque le menu
        _ if id.starts_with("app:") => {
            let id = id[4..].to_string();
            std::thread::spawn(move || {
                // Id vérifié dans apps.json par launch_app : seuls les programmes enregistrés se lancent
                let _ = crate::apps::launch_app(app, id);
            });
        }
        _ if id.starts_with("svc:") => {
            let id = id[4..].to_string();
            std::thread::spawn(move || {
                if services::is_running(&app, &id) {
                    services::service_stop(app, id);
                } else {
                    let _ = services::service_start(app, id);
                }
            });
        }
        _ => {}
    }
}

/// Icône de la zone de notification, raccourci global ; au lancement par Windows (`--autostart`), fenêtre cachée ou réduite.
pub fn init(app: &AppHandle) -> tauri::Result<()> {
    let s = load(app);
    CLOSE_TO_TRAY.store(s.close_to_tray, Ordering::Relaxed);

    TrayIconBuilder::with_id(TRAY)
        .icon(app.default_window_icon().cloned().expect("icône de l'application"))
        .tooltip("Ruche")
        .menu(&build_menu(app)?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| on_menu(app, e.id.as_ref()))
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;

    // Raccourci déjà pris par une autre application : Ruche démarre quand même (choix possible dans les paramètres)
    let _ = apply_shortcut(app, &s.shortcut);

    if std::env::args().any(|a| a == "--autostart") {
        if let Some(w) = app.get_webview_window("main") {
            let _ = if s.close_to_tray { w.hide() } else { w.minimize() };
        }
    }
    Ok(())
}

/// Fermeture demandée : l'interface vérifie d'abord le travail non poussé (« Avant de fermer »).
/// Deuxième demande pendant la vérification (interface bloquée, ou insistance) : Ruche ferme.
static ASKED: AtomicBool = AtomicBool::new(false);

fn ask_quit(app: &AppHandle) {
    if ASKED.swap(true, Ordering::Relaxed) {
        return app.exit(0);
    }
    show_main(app);
    let _ = app.emit_to("main", "quit-requested", ());
}

/// ✕ de la fenêtre principale : cachée dans la zone de notification si l'option est active, sinon vérification avant de fermer.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event {
        if window.label() != "main" {
            return;
        }
        if CLOSE_TO_TRAY.load(Ordering::Relaxed) {
            api.prevent_close();
            let _ = window.hide();
        } else if !ASKED.load(Ordering::Relaxed) {
            api.prevent_close();
            ask_quit(window.app_handle());
        }
    }
}

/// Accès à Internet, d'après Windows (comme l'icône réseau : Ethernet, Wi-Fi, portail captif).
/// Si Windows dit non (proxy d'école qui bloque sa sonde), essai direct vers github.com:443 (2 s).
#[tauri::command(async)]
pub fn network_online() -> bool {
    use windows::Win32::Networking::NetworkListManager::{INetworkListManager, NetworkListManager, NLM_CONNECTIVITY_IPV4_INTERNET, NLM_CONNECTIVITY_IPV6_INTERNET};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};
    let windows_says = unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance::<_, INetworkListManager>(&NetworkListManager, None, CLSCTX_ALL)
            .and_then(|nlm| nlm.GetConnectivity())
            .map(|c| c.0 & (NLM_CONNECTIVITY_IPV4_INTERNET.0 | NLM_CONNECTIVITY_IPV6_INTERNET.0) != 0)
    };
    if windows_says.unwrap_or(false) {
        return true;
    }
    use std::net::ToSocketAddrs;
    ("github.com", 443)
        .to_socket_addrs()
        .ok()
        .and_then(|mut a| a.next())
        .is_some_and(|addr| std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_secs(2)).is_ok())
}

/// Fermeture annulée dans la fenêtre de vérification.
#[tauri::command]
pub fn quit_cancel() {
    ASKED.store(false, Ordering::Relaxed);
}

#[tauri::command(async)]
pub fn system_get(app: AppHandle) -> System {
    load(&app)
}

#[tauri::command(async)]
pub fn system_set(app: AppHandle, autostart: bool, close_to_tray: bool, shortcut: String) -> Result<System, String> {
    if !SHORTCUTS.contains(&shortcut.as_str()) {
        return Err("raccourci inconnu".into());
    }
    if autostart != autostart_enabled() {
        if autostart && cfg!(debug_assertions) {
            // La version de dev a besoin du serveur Vite : au démarrage de Windows, elle afficherait une page vide
            return Err("Disponible dans la version installée (npm run tauri build), pas en mode dev".into());
        }
        set_autostart(autostart)?;
    }
    if shortcut != load(&app).shortcut {
        apply_shortcut(&app, &shortcut)?;
    }
    crate::write_json(&file(&app)?, &System { autostart: false, close_to_tray, shortcut })?;
    CLOSE_TO_TRAY.store(close_to_tray, Ordering::Relaxed);
    Ok(load(&app))
}

/// Applications favorites du profil actif, pour le menu de la zone de notification (15 au plus).
#[tauri::command]
pub fn tray_set_favorites(app: AppHandle, items: Vec<(String, String)>) {
    let items = items
        .into_iter()
        .take(15)
        .map(|(id, name)| (id, name.chars().filter(|c| !c.is_control()).take(60).collect()))
        .collect();
    *FAVORITES.lock().unwrap() = items;
    refresh_tray(&app);
}

/// « Quitter » : ferme vraiment, même avec la zone de notification (arrêt des services dans RunEvent::Exit).
#[tauri::command]
pub fn app_quit(app: AppHandle) {
    app.exit(0);
}

/// Fin du journal des erreurs de l'interface (200 000 caractères au plus), vide s'il n'existe pas.
#[tauri::command]
pub fn ui_error_read(app: AppHandle) -> Result<String, String> {
    let log = app.path().app_data_dir().map_err(|e| e.to_string())?.join("logs").join("interface.log");
    let text = fs::read_to_string(log).unwrap_or_default();
    let skip = text.chars().count().saturating_sub(200_000);
    Ok(text.chars().skip(skip).collect())
}

/// Vide le journal des erreurs de l'interface (et l'ancien).
#[tauri::command]
pub fn ui_error_clear(app: AppHandle) -> Result<(), String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("logs");
    for name in ["interface.log", "interface.old.log"] {
        let _ = fs::remove_file(dir.join(name));
    }
    Ok(())
}

/// Erreur de l'interface (page qui plante, promesse rejetée sans traitement) : ajoutée à `logs/interface.log`.
/// Au-delà de 1 Mo, l'ancien journal devient `interface.old.log`.
#[tauri::command]
pub fn ui_error_log(app: AppHandle, text: String) -> Result<(), String> {
    use std::io::Write;
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("logs");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let log = dir.join("interface.log");
    if fs::metadata(&log).is_ok_and(|m| m.len() > 1_000_000) {
        let _ = fs::rename(&log, dir.join("interface.old.log"));
    }
    let mut f = fs::OpenOptions::new().create(true).append(true).open(&log).map_err(|e| e.to_string())?;
    // Taille bornée : une boucle d'erreurs ne remplit pas le disque
    writeln!(f, "{}
", text.chars().take(20_000).collect::<String>()).map_err(|e| e.to_string())
}
