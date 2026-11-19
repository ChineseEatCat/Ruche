//! Verrouillage de Ruche : Windows Hello (visage, empreinte, code PIN de Windows), ou à défaut un code
//! propre à Ruche, rangé dans le Gestionnaire d'identification Windows (jamais dans store.json).
//!
//! Limite : c'est un écran de confidentialité (quelqu'un devant le PC), pas un chiffrement des données.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::secrets;

const PIN_KEY: &str = "ruche/lock-pin";

/// Échecs du code : (nombre, instant du dernier) ; 5 échecs = 30 s d'attente.
#[derive(Default)]
pub struct Attempts(Mutex<(u32, Option<Instant>)>);

#[derive(Serialize)]
pub struct LockStatus {
    hello: bool,
    pin: bool,
}

#[tauri::command(async)]
pub fn lock_status() -> LockStatus {
    LockStatus { hello: win::hello_available(), pin: secrets::get(PIN_KEY).is_some() }
}

/// Fenêtre Windows Hello ; true si l'utilisateur est vérifié.
#[tauri::command(async)]
pub fn lock_hello(app: AppHandle) -> Result<bool, String> {
    let window = app.get_webview_window("main").ok_or("fenêtre introuvable")?;
    let hwnd = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
    win::hello_verify(hwnd, "Déverrouiller Ruche")
}

fn valid_pin(pin: &str) -> bool {
    (4..=12).contains(&pin.len()) && pin.chars().all(|c| c.is_ascii_digit())
}

/// Définit (ou retire avec `None`) le code de Ruche.
#[tauri::command(async)]
pub fn lock_set_pin(pin: Option<String>) -> Result<(), String> {
    match pin {
        Some(p) if valid_pin(&p) => secrets::set(PIN_KEY, &p),
        Some(_) => Err("le code doit faire de 4 à 12 chiffres".into()),
        None => {
            secrets::delete(PIN_KEY);
            Ok(())
        }
    }
}

#[tauri::command(async)]
pub fn lock_check_pin(app: AppHandle, pin: String) -> Result<bool, String> {
    let attempts = app.state::<Attempts>();
    let mut a = attempts.0.lock().unwrap();
    if a.0 >= 5 && a.1.is_some_and(|t| t.elapsed() < Duration::from_secs(30)) {
        return Err("trop d'essais : réessaie dans 30 secondes".into());
    }
    let ok = secrets::get(PIN_KEY).is_some_and(|p| p == pin);
    *a = if ok { (0, None) } else { (if a.0 >= 5 { 1 } else { a.0 + 1 }, Some(Instant::now())) };
    Ok(ok)
}

mod win {
    use windows::core::{factory, HSTRING};
    use windows::Security::Credentials::UI::{UserConsentVerificationResult, UserConsentVerifier, UserConsentVerifierAvailability};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::WinRT::IUserConsentVerifierInterop;
    use windows_future::IAsyncOperation;

    pub fn hello_available() -> bool {
        UserConsentVerifier::CheckAvailabilityAsync().and_then(|op| op.join()).is_ok_and(|a| a == UserConsentVerifierAvailability::Available)
    }

    pub fn hello_verify(hwnd: isize, message: &str) -> Result<bool, String> {
        let interop = factory::<UserConsentVerifier, IUserConsentVerifierInterop>().map_err(|e| e.to_string())?;
        let op: IAsyncOperation<UserConsentVerificationResult> =
            unsafe { interop.RequestVerificationForWindowAsync(HWND(hwnd as *mut _), &HSTRING::from(message)) }.map_err(|e| e.to_string())?;
        Ok(op.join().map_err(|e| e.to_string())? == UserConsentVerificationResult::Verified)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn pins() {
        assert!(super::valid_pin("1234") && super::valid_pin("123456789012"));
        assert!(!super::valid_pin("123") && !super::valid_pin("12a4") && !super::valid_pin("1234567890123"));
    }
}
