//! Verrouillage de Ruche : mot de passe du compte Windows (vérifié par Windows), ou un code propre à Ruche
//! rangé dans le Gestionnaire d'identification Windows (jamais dans store.json).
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
    pin: bool,
}

#[tauri::command(async)]
pub fn lock_status() -> LockStatus {
    LockStatus { pin: secrets::get(PIN_KEY).is_some() }
}

/// Mot de passe du compte Windows ; true si l'utilisateur est vérifié. Les échecs comptent comme ceux du code.
#[tauri::command(async)]
pub fn lock_windows(app: AppHandle) -> Result<bool, String> {
    let window = app.get_webview_window("main").ok_or("fenêtre introuvable")?;
    let hwnd = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
    let attempts = app.state::<Attempts>();
    check_attempts(&attempts)?;
    let ok = win::password_verify(hwnd, "Mot de passe de ton compte Windows pour déverrouiller Ruche")?;
    record(&attempts, ok);
    Ok(ok)
}

fn check_attempts(attempts: &Attempts) -> Result<(), String> {
    let a = attempts.0.lock().unwrap();
    if a.0 >= 5 && a.1.is_some_and(|t| t.elapsed() < Duration::from_secs(30)) {
        return Err("trop d'essais : réessaie dans 30 secondes".into());
    }
    Ok(())
}

fn record(attempts: &Attempts, ok: bool) {
    let mut a = attempts.0.lock().unwrap();
    *a = if ok { (0, None) } else { (if a.0 >= 5 { 1 } else { a.0 + 1 }, Some(Instant::now())) };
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
    check_attempts(&attempts)?;
    let ok = secrets::get(PIN_KEY).is_some_and(|p| p == pin);
    record(&attempts, ok);
    Ok(ok)
}

mod win {
    use std::ffi::c_void;

    use windows::core::{HSTRING, PCWSTR, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, HANDLE, HWND};
    use windows::Win32::Security::Credentials::{
        CredUIPromptForWindowsCredentialsW, CredUnPackAuthenticationBufferW, CREDUIWIN_ENUMERATE_CURRENT_USER, CREDUI_INFOW, CRED_PACK_PROTECTED_CREDENTIALS,
    };
    use windows::Win32::Security::{EqualSid, GetTokenInformation, LogonUserW, TokenUser, LOGON32_LOGON_INTERACTIVE, LOGON32_PROVIDER_DEFAULT, TOKEN_QUERY, TOKEN_USER};
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    /// SID de l'utilisateur d'un jeton.
    fn token_sid(token: HANDLE) -> Option<Vec<u8>> {
        let mut len = 0;
        unsafe {
            let _ = GetTokenInformation(token, TokenUser, None, 0, &mut len);
            let mut buf = vec![0u8; len as usize];
            GetTokenInformation(token, TokenUser, Some(buf.as_mut_ptr().cast()), len, &mut len).ok()?;
            Some(buf)
        }
    }

    /// Le mot de passe ouvre-t-il une session pour l'utilisateur courant de Windows ?
    fn logon_is_current_user(user: &str, domain: Option<&str>, password: &[u16]) -> bool {
        let mut token = HANDLE::default();
        let user = HSTRING::from(user);
        let domain = domain.map(HSTRING::from);
        let domain_ptr = domain.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr()));
        unsafe {
            if LogonUserW(&user, domain_ptr, PCWSTR(password.as_ptr()), LOGON32_LOGON_INTERACTIVE, LOGON32_PROVIDER_DEFAULT, &mut token).is_err() {
                return false;
            }
            let mut own = HANDLE::default();
            let same = OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut own).is_ok()
                && match (token_sid(token), token_sid(own)) {
                    (Some(a), Some(b)) => EqualSid((*a.as_ptr().cast::<TOKEN_USER>()).User.Sid, (*b.as_ptr().cast::<TOKEN_USER>()).User.Sid).is_ok(),
                    _ => false,
                };
            let _ = CloseHandle(token);
            let _ = CloseHandle(own);
            same
        }
    }

    /// Fenêtre « Sécurité Windows » avec le compte courant ; true si son mot de passe est correct.
    /// Le mot de passe reste dans ce processus (effacé après usage) : jamais envoyé à l'interface ni enregistré.
    pub fn password_verify(hwnd: isize, message: &str) -> Result<bool, String> {
        let caption = HSTRING::from("Ruche");
        let text = HSTRING::from(message);
        let info = CREDUI_INFOW {
            cbSize: size_of::<CREDUI_INFOW>() as u32,
            hwndParent: HWND(hwnd as *mut _),
            pszMessageText: PCWSTR(text.as_ptr()),
            pszCaptionText: PCWSTR(caption.as_ptr()),
            ..Default::default()
        };
        let (mut package, mut out, mut out_len) = (0u32, std::ptr::null_mut::<c_void>(), 0u32);
        let err = unsafe { CredUIPromptForWindowsCredentialsW(Some(&info), 0, &mut package, None, 0, &mut out, &mut out_len, None, CREDUIWIN_ENUMERATE_CURRENT_USER) };
        if err == ERROR_CANCELLED.0 {
            return Ok(false);
        }
        if err != 0 {
            return Err(format!("fenêtre de connexion Windows indisponible (erreur {err})"));
        }
        let (mut user, mut domain, mut password) = (vec![0u16; 514], vec![0u16; 338], vec![0u16; 514]);
        let (mut user_len, mut domain_len, mut password_len) = (user.len() as u32, domain.len() as u32, password.len() as u32);
        let unpacked = unsafe {
            let r = CredUnPackAuthenticationBufferW(
                CRED_PACK_PROTECTED_CREDENTIALS,
                out,
                out_len,
                Some(PWSTR(user.as_mut_ptr())),
                &mut user_len,
                Some(PWSTR(domain.as_mut_ptr())),
                Some(&mut domain_len),
                Some(PWSTR(password.as_mut_ptr())),
                &mut password_len,
            );
            // Le tampon contient le mot de passe : effacé avant d'être libéré
            std::ptr::write_bytes(out.cast::<u8>(), 0, out_len as usize);
            CoTaskMemFree(Some(out));
            r
        };
        if unpacked.is_err() {
            password.fill(0);
            return Err("utilise le mot de passe de ton compte Windows (le code PIN n'est pas accepté ici)".into());
        }
        let text = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]);
        let (name, dom) = (text(&user), text(&domain));
        // « PC\noann », « MicrosoftAccount\toi@outlook.fr » ou une adresse seule
        let (dom, name) = match name.split_once('\\') {
            Some((d, n)) => (Some(d.to_string()), n.to_string()),
            None => ((!dom.is_empty()).then_some(dom), name),
        };
        let ok = logon_is_current_user(&name, dom.as_deref(), &password)
            || (dom.as_deref() == Some("MicrosoftAccount") && logon_is_current_user(&name, None, &password));
        password.fill(0);
        Ok(ok)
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
