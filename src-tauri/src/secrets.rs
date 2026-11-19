//! Secrets (§9) : mots de passe des bases, dans le Gestionnaire d'identification Windows.
//! Jamais dans store.json, les fichiers JSON de Ruche ou les logs ; jamais renvoyés à l'interface.

use windows::Win32::Security::Credentials::{CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW, CredWriteW};
use windows::core::{HSTRING, PWSTR};

pub fn set(key: &str, secret: &str) -> Result<(), String> {
    let mut target: Vec<u16> = key.encode_utf16().chain([0]).collect();
    let mut blob = secret.as_bytes().to_vec();
    let cred = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_mut_ptr()),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    unsafe { CredWriteW(&cred, 0) }.map_err(|e| format!("Gestionnaire d'identification : {e}"))
}

pub fn get(key: &str) -> Option<String> {
    let mut cred: *mut CREDENTIALW = std::ptr::null_mut();
    unsafe { CredReadW(&HSTRING::from(key), CRED_TYPE_GENERIC, None, &mut cred) }.ok()?;
    let secret = unsafe {
        let c = &*cred;
        let bytes = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec();
        CredFree(cred as *const _);
        bytes
    };
    String::from_utf8(secret).ok()
}

pub fn delete(key: &str) {
    let _ = unsafe { CredDeleteW(&HSTRING::from(key), CRED_TYPE_GENERIC, None) };
}

#[cfg(test)]
mod tests {
    #[test]
    fn round_trip() {
        let key = format!("ruche/test/{}", std::process::id());
        super::set(&key, "mot de passe é").unwrap();
        assert_eq!(super::get(&key).as_deref(), Some("mot de passe é"));
        super::delete(&key);
        assert_eq!(super::get(&key), None);
    }
}
