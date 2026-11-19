//! Écran courant (résolution, zoom Windows, diagonale) et taille de la fenêtre (Apparence, §6.14).

use serde::Serialize;
use tauri::{LogicalSize, Window};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenInfo {
    /// Résolution en pixels physiques.
    width: u32,
    height: u32,
    /// Zoom Windows : 1.25 pour 125 %.
    scale: f64,
    /// Zone utilisable (sans la barre des tâches), en pixels logiques.
    work_width: f64,
    work_height: f64,
    /// Diagonale en pouces, lue dans l'EDID de l'écran ; None si Windows ne la connaît pas.
    inches: Option<f64>,
}

#[tauri::command]
pub fn screen_info(window: Window) -> Result<ScreenInfo, String> {
    let m = window.current_monitor().map_err(|e| e.to_string())?.ok_or("écran introuvable")?;
    let scale = m.scale_factor();
    let work = m.work_area();
    let pos = m.position();
    Ok(ScreenInfo {
        width: m.size().width,
        height: m.size().height,
        scale,
        work_width: work.size.width as f64 / scale,
        work_height: work.size.height as f64 / scale,
        inches: win::diagonal_inches(pos.x + 1, pos.y + 1),
    })
}

/// Taille en pixels logiques, ramenée à la zone utilisable de l'écran, puis centrée.
#[tauri::command]
pub fn set_window_size(window: Window, width: f64, height: f64, maximized: bool) -> Result<(), String> {
    if maximized {
        return window.maximize().map_err(|e| e.to_string());
    }
    let m = window.current_monitor().map_err(|e| e.to_string())?.ok_or("écran introuvable")?;
    let scale = m.scale_factor();
    let work = m.work_area();
    // Taille mini de tauri.conf.json : 960 × 600
    let w = width.min(work.size.width as f64 / scale).max(960.0);
    let h = height.min(work.size.height as f64 / scale).max(600.0);
    window.unmaximize().map_err(|e| e.to_string())?;
    window.set_size(LogicalSize::new(w, h)).map_err(|e| e.to_string())?;
    window.center().map_err(|e| e.to_string())
}

mod win {
    use windows::core::w;
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::*;

    /// Taille physique (mm) de l'écran qui contient ce point, convertie en diagonale (pouces).
    pub fn diagonal_inches(x: i32, y: i32) -> Option<f64> {
        unsafe {
            let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if !GetMonitorInfoW(monitor, &mut info.monitorInfo).as_bool() {
                return None;
            }
            let dc = CreateDCW(w!("DISPLAY"), windows::core::PCWSTR(info.szDevice.as_ptr()), None, None);
            if dc.is_invalid() {
                return None;
            }
            let (mm_w, mm_h) = (GetDeviceCaps(Some(dc), HORZSIZE), GetDeviceCaps(Some(dc), VERTSIZE));
            let _ = DeleteDC(dc);
            // Valeurs absentes ou fantaisistes (projecteur, écran virtuel) : on laisse l'utilisateur choisir
            let inches = ((mm_w * mm_w + mm_h * mm_h) as f64).sqrt() / 25.4;
            (mm_w > 0 && mm_h > 0 && (7.0..=100.0).contains(&inches)).then_some((inches * 10.0).round() / 10.0)
        }
    }

    #[cfg(test)]
    mod tests {
        /// Écran réel : `cargo test -- --ignored --nocapture real_screen`
        #[test]
        #[ignore]
        fn real_screen() {
            println!("diagonale : {:?}", super::diagonal_inches(1, 1));
        }
    }
}
