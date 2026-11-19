//! Applications installées (§6.4) : scan des raccourcis du menu Démarrer, ajout manuel d'un .exe,
//! icônes en cache PNG, lancement.
//!
//! Sécurité (§9) : la liste `apps.json` n'est écrite que par Rust (scan ou sélecteur de fichier natif).
//! Le frontend ne donne qu'un `id` ; `launch_app` ne lance que des chemins de cette liste.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::ipc::Response;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct InstalledApp {
    pub id: String,
    pub name: String,
    /// Ce qui est lancé : le raccourci .lnk (garde arguments et dossier de travail) ou l'exe ajouté à la main.
    pub path: String,
    /// Nom de l'exe cible, pour l'affichage (vide si non résolu : apps du Store, raccourcis MSI).
    pub exe: String,
    pub source: String,
}

// ---------- Liste blanche (apps.json) ----------

fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_data_dir().map_err(|e| e.to_string())
}

fn load(app: &AppHandle) -> Result<Option<Vec<InstalledApp>>, String> {
    let file = data_dir(app)?.join("apps.json");
    if !file.exists() {
        return Ok(None);
    }
    let text = fs::read_to_string(file).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map(Some).map_err(|e| e.to_string())
}

fn save(app: &AppHandle, apps: &[InstalledApp]) -> Result<(), String> {
    let dir = data_dir(app)?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(apps).map_err(|e| e.to_string())?;
    fs::write(dir.join("apps.json"), text).map_err(|e| e.to_string())
}

fn find(app: &AppHandle, id: &str) -> Result<InstalledApp, String> {
    load(app)?
        .unwrap_or_default()
        .into_iter()
        .find(|a| a.id == id)
        .ok_or_else(|| "application inconnue".into())
}

/// Identifiant stable (FNV-1a du chemin en minuscules) : les favoris survivent aux nouveaux scans.
fn app_id(path: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in path.to_lowercase().bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

// ---------- Commandes ----------

/// Liste connue ; premier lancement : scan du menu Démarrer.
#[tauri::command(async)]
pub fn apps_list(app: AppHandle) -> Result<Vec<InstalledApp>, String> {
    match load(&app)? {
        Some(apps) => Ok(apps),
        None => apps_scan(app),
    }
}

/// Analyse le menu Démarrer ; garde les apps ajoutées à la main.
#[tauri::command(async)]
pub fn apps_scan(app: AppHandle) -> Result<Vec<InstalledApp>, String> {
    let mut apps: Vec<InstalledApp> = load(&app)?
        .unwrap_or_default()
        .into_iter()
        .filter(|a| a.source == "manual")
        .collect();
    apps.extend(win::scan_start_menu()?);
    apps.sort_by_key(|a| a.name.to_lowercase());
    save(&app, &apps)?;
    Ok(apps)
}

/// Ouvre le sélecteur natif ; le chemin vient de l'utilisateur, jamais du frontend.
#[tauri::command(async)]
pub fn apps_add_exe(app: AppHandle) -> Result<Option<InstalledApp>, String> {
    let Some(picked) = app
        .dialog()
        .file()
        .set_title("Ajouter une application")
        .add_filter("Programmes", &["exe"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    add_exe(&app, &path).map(Some)
}

/// Ajoute un `.exe` choisi par l'utilisateur (sélecteur, ou fichier déposé sur la fenêtre).
pub(crate) fn add_exe(app: &AppHandle, path: &Path) -> Result<InstalledApp, String> {
    if !path.is_file() || !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
        return Err("seuls les fichiers .exe sont acceptés".into());
    }
    let app = app.clone();
    let path_str = path.to_string_lossy().to_string();
    let file_name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let entry = InstalledApp {
        id: app_id(&path_str),
        name: path.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
        path: path_str,
        exe: file_name,
        source: "manual".into(),
    };

    let mut apps = load(&app)?.unwrap_or_default();
    if !apps.iter().any(|a| a.id == entry.id) {
        apps.push(entry.clone());
        apps.sort_by_key(|a| a.name.to_lowercase());
        save(&app, &apps)?;
    }
    Ok(entry)
}

/// Icône PNG 48 px, mise en cache dans `<app_data>/icons/<id>.png`.
#[tauri::command(async)]
pub fn app_icon(app: AppHandle, id: String) -> Result<Response, String> {
    let entry = find(&app, &id)?; // id validé : il existe dans la liste
    let dir = data_dir(&app)?.join("icons");
    let file = dir.join(format!("{}.png", entry.id));
    if let Ok(data) = fs::read(&file) {
        return Ok(Response::new(data));
    }
    let png = win::icon_png(Path::new(&entry.path))?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let _ = fs::write(&file, &png);
    Ok(Response::new(png))
}

/// Lance une application de la liste (ShellExecute, hors du thread principal).
#[tauri::command(async)]
pub fn launch_app(app: AppHandle, id: String) -> Result<(), String> {
    let entry = find(&app, &id)?;
    app.opener().open_path(&entry.path, None::<&str>).map_err(|e| e.to_string())
}

// ---------- Filtrage (pur, testé) ----------

fn is_uninstaller(text: &str) -> bool {
    let t = text.to_lowercase();
    ["uninstall", "désinstall", "desinstall", "unins"].iter().any(|k| t.contains(k))
}

/// Garde les raccourcis vers un .exe, ou sans cible résolue (apps du Store, raccourcis MSI).
/// Écarte les désinstalleurs et les liens vers des documents (aide, readme, sites).
fn keep(name: &str, target: &str) -> bool {
    if is_uninstaller(name) {
        return false;
    }
    if target.is_empty() {
        return true;
    }
    let file = Path::new(target).file_name().map(|f| f.to_string_lossy().to_lowercase()).unwrap_or_default();
    file.ends_with(".exe") && !is_uninstaller(&file)
}

/// (nom, chemin du .lnk, cible) → apps, sans doublons (même cible ou même nom).
fn build(shortcuts: Vec<(String, String, String)>) -> Vec<InstalledApp> {
    let mut seen = HashSet::new();
    let mut apps = Vec::new();
    for (name, lnk, target) in shortcuts {
        if !keep(&name, &target) {
            continue;
        }
        let name_key = format!("n:{}", name.to_lowercase());
        let target_key = format!("t:{}", target.to_lowercase());
        if seen.contains(&name_key) || (!target.is_empty() && seen.contains(&target_key)) {
            continue;
        }
        seen.insert(name_key);
        if !target.is_empty() {
            seen.insert(target_key);
        }
        let exe = Path::new(&target).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
        apps.push(InstalledApp { id: app_id(&lnk), name, path: lnk, exe, source: "startmenu".into() });
    }
    apps
}

// ---------- Windows ----------

#[cfg(windows)]
mod win {
    use super::*;
    use windows::core::{Interface, PCWSTR};
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Controls::{IImageList, ILD_TRANSPARENT};
    use windows::Win32::UI::Shell::*;
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    /// Exécute `f` sur un thread dédié avec COM initialisé (STA, requis par les API Shell).
    fn with_com<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let result = f();
            CoUninitialize();
            result
        })
        .join()
        .map_err(|_| "le thread COM a planté".to_string())?
    }

    fn collect_lnk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                collect_lnk(&p, out);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
                out.push(p);
            }
        }
    }

    unsafe fn lnk_target(link: &IShellLinkW, lnk: &Path) -> String {
        let Ok(file) = link.cast::<IPersistFile>() else { return String::new() };
        if unsafe { file.Load(PCWSTR(wide(&lnk.to_string_lossy()).as_ptr()), STGM_READ) }.is_err() {
            return String::new();
        }
        let mut buf = [0u16; 1024];
        if unsafe { link.GetPath(&mut buf, std::ptr::null_mut(), 0) }.is_err() {
            return String::new();
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len])
    }

    /// Nom affiché par l'Explorateur (localisé : « Bloc-notes » et pas « Notepad »).
    unsafe fn display_name(p: &Path) -> String {
        let mut info = SHFILEINFOW::default();
        let path = wide(&p.to_string_lossy());
        let ok = unsafe {
            SHGetFileInfoW(
                PCWSTR(path.as_ptr()),
                FILE_FLAGS_AND_ATTRIBUTES(0),
                Some(&mut info),
                std::mem::size_of::<SHFILEINFOW>() as u32,
                SHGFI_DISPLAYNAME,
            )
        };
        let len = info.szDisplayName.iter().position(|&c| c == 0).unwrap_or(0);
        if ok != 0 && len > 0 {
            String::from_utf16_lossy(&info.szDisplayName[..len])
        } else {
            p.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
        }
    }

    pub fn scan_start_menu() -> Result<Vec<InstalledApp>, String> {
        let roots: Vec<PathBuf> = ["ProgramData", "APPDATA"]
            .iter()
            .filter_map(|v| std::env::var_os(v))
            .map(|base| PathBuf::from(base).join(r"Microsoft\Windows\Start Menu\Programs"))
            .collect();
        let mut lnks = Vec::new();
        for r in &roots {
            collect_lnk(r, &mut lnks);
        }

        with_com(move || unsafe {
            let link: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
            let shortcuts = lnks
                .iter()
                .map(|p| (display_name(p), p.to_string_lossy().to_string(), lnk_target(&link, p)))
                .collect();
            Ok(build(shortcuts))
        })
    }

    /// Icône 48 px (liste d'images « extra large » du Shell) encodée en PNG.
    pub fn icon_png(path: &Path) -> Result<Vec<u8>, String> {
        let path = wide(&path.to_string_lossy());
        with_com(move || unsafe {
            let mut info = SHFILEINFOW::default();
            let ok = SHGetFileInfoW(
                PCWSTR(path.as_ptr()),
                FILE_FLAGS_AND_ATTRIBUTES(0),
                Some(&mut info),
                std::mem::size_of::<SHFILEINFOW>() as u32,
                SHGFI_SYSICONINDEX,
            );
            if ok == 0 {
                return Err("icône introuvable".into());
            }
            let list: IImageList = SHGetImageList(SHIL_EXTRALARGE as i32).map_err(|e| e.to_string())?;
            let icon = list.GetIcon(info.iIcon, ILD_TRANSPARENT.0).map_err(|e| e.to_string())?;
            let result = hicon_to_png(icon);
            let _ = DestroyIcon(icon);
            result
        })
    }

    unsafe fn bitmap_bgra(dc: HDC, bmp: HBITMAP, w: i32, h: i32) -> Option<Vec<u8>> {
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = w;
        bi.bmiHeader.biHeight = -h; // de haut en bas
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let lines = unsafe { GetDIBits(dc, bmp, 0, h as u32, Some(buf.as_mut_ptr().cast()), &mut bi, DIB_RGB_COLORS) };
        (lines != 0).then_some(buf)
    }

    unsafe fn hicon_to_png(icon: HICON) -> Result<Vec<u8>, String> {
        let mut ii = ICONINFO::default();
        unsafe { GetIconInfo(icon, &mut ii) }.map_err(|e| e.to_string())?;
        let mut bm = BITMAP::default();
        unsafe { GetObjectW(ii.hbmColor.into(), std::mem::size_of::<BITMAP>() as i32, Some((&mut bm as *mut BITMAP).cast())) };
        let (w, h) = (bm.bmWidth, bm.bmHeight);

        let dc = unsafe { GetDC(None) };
        let color = unsafe { bitmap_bgra(dc, ii.hbmColor, w, h) };
        let mask = unsafe { bitmap_bgra(dc, ii.hbmMask, w, h) };
        unsafe {
            ReleaseDC(None, dc);
            let _ = DeleteObject(ii.hbmColor.into());
            let _ = DeleteObject(ii.hbmMask.into());
        }

        let mut px = color.ok_or("lecture de l'icône impossible")?;
        let has_alpha = px.chunks(4).any(|p| p[3] != 0);
        for (i, p) in px.chunks_mut(4).enumerate() {
            p.swap(0, 2); // BGRA → RGBA
            if !has_alpha {
                // Vieille icône sans canal alpha : le masque dit ce qui est transparent
                p[3] = match &mask {
                    Some(m) if m[i * 4] != 0 => 0,
                    _ => 255,
                };
            }
        }

        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, w as u32, h as u32);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut writer = enc.write_header().map_err(|e| e.to_string())?;
            writer.write_image_data(&px).map_err(|e| e.to_string())?;
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(n: &str, l: &str, t: &str) -> (String, String, String) {
        (n.into(), l.into(), t.into())
    }

    #[test]
    fn filters_uninstallers_documents_and_duplicates() {
        let apps = build(vec![
            s("Visual Studio Code", r"C:\a\Code.lnk", r"C:\VS\Code.exe"),
            s("Visual Studio Code", r"C:\b\Code.lnk", r"C:\VS\Code.exe"), // doublon (2 menus Démarrer)
            s("Code bis", r"C:\a\Code2.lnk", r"c:\vs\code.exe"),            // même cible
            s("Uninstall Foo", r"C:\a\u.lnk", r"C:\Foo\foo.exe"),
            s("Foo", r"C:\a\foo.lnk", r"C:\Foo\unins000.exe"),
            s("Désinstaller Bar", r"C:\a\d.lnk", r"C:\Bar\bar.exe"),
            s("Readme", r"C:\a\r.lnk", r"C:\Foo\readme.txt"),
            s("Calculatrice", r"C:\a\calc.lnk", ""), // app du Store : cible non résolue
        ]);
        let names: Vec<_> = apps.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["Visual Studio Code", "Calculatrice"]);
        assert_eq!(apps[0].exe, "Code.exe");
        assert_eq!(apps[0].id, app_id(r"c:\A\code.LNK"));
    }

    /// Scan réel du menu Démarrer de ce PC : `cargo test -- --ignored --nocapture`
    #[test]
    #[ignore]
    #[cfg(windows)]
    fn real_scan_and_icon() {
        let apps = win::scan_start_menu().unwrap();
        println!("{} applications", apps.len());
        for a in apps.iter().take(15) {
            println!("  {} | {}", a.name, a.exe);
        }
        let png = win::icon_png(Path::new(&apps[0].path)).unwrap();
        assert_eq!(&png[1..4], b"PNG");
    }
}
