//! PATH de Windows : entrées de l'utilisateur et du système, dossiers morts, doublons, programmes présents
//! dans plusieurs dossiers (le premier gagne). Seul le PATH utilisateur se modifie (réordonner, retirer ; jamais
//! ajouter), après une sauvegarde dans `path-backups` du dossier de données (10 gardées, « Annuler » remet la dernière).

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Manager};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{ERROR_SUCCESS, LPARAM, WPARAM};
use windows::Win32::System::Registry::{RegGetValueW, RegSetKeyValueW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_EXPAND_SZ, RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ};
use windows::Win32::UI::WindowsAndMessaging::{SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE};

const USER_KEY: PCWSTR = w!("Environment");
const SYSTEM_KEY: PCWSTR = w!("SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment");
const KEEP: usize = 10;
/// Programmes souvent installés plusieurs fois (XAMPP, WAMP, Laragon, Microsoft Store…).
const TOOLS: [&str; 8] = ["php", "node", "npm", "python", "composer", "git", "mysql", "java"];

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    raw: String,
    expanded: String,
    exists: bool,
    /// Déjà présent plus tôt dans le PATH (système d'abord, puis utilisateur) : sans effet.
    duplicate: bool,
}

#[derive(Serialize)]
pub struct Tool {
    name: String,
    /// Fichiers trouvés, dans l'ordre du PATH : le premier est celui qui se lance.
    found: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathReport {
    system: Vec<Entry>,
    user: Vec<Entry>,
    tools: Vec<Tool>,
    backups: usize,
}

/// Valeur `Path` brute (variables `%…%` non remplacées).
fn read(root: HKEY, key: PCWSTR) -> String {
    read_value(root, key, w!("Path"))
}

/// Variable d'environnement de l'utilisateur dans le registre (créée après le démarrage de Ruche), `%…%` remplacés.
pub(crate) fn user_env(name: &str) -> Option<String> {
    let name = windows::core::HSTRING::from(name);
    let v = read_value(HKEY_CURRENT_USER, USER_KEY, PCWSTR(name.as_ptr()));
    (!v.is_empty()).then(|| expand(&v))
}

fn read_value(root: HKEY, key: PCWSTR, value: PCWSTR) -> String {
    let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
    let mut size = 0u32;
    unsafe {
        if RegGetValueW(root, key, value, flags, None, None, Some(&mut size)) != ERROR_SUCCESS {
            return String::new();
        }
        let mut buf = vec![0u16; size as usize / 2 + 1];
        if RegGetValueW(root, key, value, flags, None, Some(buf.as_mut_ptr().cast()), Some(&mut size)) != ERROR_SUCCESS {
            return String::new();
        }
        let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..n])
    }
}

/// PATH utilisateur écrit (REG_EXPAND_SZ, `%…%` gardés), puis prévient Windows : les programmes lancés ensuite le voient.
fn write_user(value: &str) -> Result<(), String> {
    let data: Vec<u16> = value.encode_utf16().chain([0]).collect();
    let status = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, USER_KEY, w!("Path"), REG_EXPAND_SZ.0, Some(data.as_ptr().cast()), (data.len() * 2) as u32) };
    if status != ERROR_SUCCESS {
        return Err(format!("registre : {}", windows::core::Error::from(status.to_hresult()).message()));
    }
    unsafe {
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(USER_KEY.as_ptr() as isize), SMTO_ABORTIFHUNG, 2000, None);
    }
    Ok(())
}

fn split(raw: &str) -> Vec<String> {
    raw.split(';').map(str::trim).filter(|e| !e.is_empty()).map(String::from).collect()
}

/// `%NOM%` remplacé par la variable d'environnement, laissé tel quel si elle n'existe pas.
fn expand(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find('%').map(|j| (&after[..j], &after[j + 1..])) {
            Some((name, tail)) if !name.is_empty() => {
                out.push_str(&std::env::var(name).unwrap_or_else(|_| format!("%{name}%")));
                rest = tail;
            }
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out + rest
}

fn norm(p: &str) -> String {
    p.replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

/// Entrées système puis utilisateur (ordre de Windows), avec doublons et dossiers morts.
fn entries(system: &[String], user: &[String], exists: impl Fn(&str) -> bool) -> (Vec<Entry>, Vec<Entry>) {
    let mut seen = HashSet::new();
    let mut mark = |list: &[String]| -> Vec<Entry> {
        list.iter()
            .map(|raw| {
                let expanded = expand(raw);
                Entry { exists: exists(&expanded), duplicate: !seen.insert(norm(&expanded)), raw: raw.clone(), expanded }
            })
            .collect()
    };
    let s = mark(system);
    (s, mark(user))
}

fn backup_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("path-backups"))
}

/// Sauvegardes, la plus récente en dernier (noms : secondes depuis 1970).
fn backups(app: &AppHandle) -> Vec<PathBuf> {
    let mut list: Vec<PathBuf> = backup_dir(app).ok().and_then(|d| fs::read_dir(d).ok()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "txt")).collect();
    list.sort();
    list
}

#[tauri::command(async)]
pub fn path_report(app: AppHandle) -> PathReport {
    let (system, user) = entries(&split(&read(HKEY_LOCAL_MACHINE, SYSTEM_KEY)), &split(&read(HKEY_CURRENT_USER, USER_KEY)), |p| Path::new(p).is_dir());
    let dirs: Vec<&str> = system.iter().chain(&user).filter(|e| e.exists && !e.duplicate).map(|e| e.expanded.as_str()).collect();
    let tools = TOOLS
        .iter()
        .map(|name| Tool {
            name: name.to_string(),
            found: dirs.iter().flat_map(|d| [".exe", ".cmd", ".bat"].map(|x| Path::new(d).join(format!("{name}{x}")))).filter(|f| f.is_file()).map(|f| f.to_string_lossy().into_owned()).collect(),
        })
        .filter(|t| t.found.len() > 1)
        .collect();
    PathReport { system, user, tools, backups: backups(&app).len() }
}

/// Nouveau PATH utilisateur : les entrées actuelles, réordonnées ou en partie retirées (rien d'autre accepté).
#[tauri::command(async)]
pub fn path_user_set(app: AppHandle, entries: Vec<String>) -> Result<(), String> {
    let current = read(HKEY_CURRENT_USER, USER_KEY);
    let known = split(&current);
    if entries.iter().any(|e| !known.contains(e)) {
        return Err("seules les entrées actuelles peuvent être gardées ou réordonnées".into());
    }
    let dir = backup_dir(&app)?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    fs::write(dir.join(format!("{stamp}.txt")), &current).map_err(|e| e.to_string())?;
    let list = backups(&app);
    for old in &list[..list.len().saturating_sub(KEEP)] {
        let _ = fs::remove_file(old);
    }
    write_user(&entries.join(";"))
}

/// Remet le PATH utilisateur d'avant la dernière modification (et retire cette sauvegarde).
#[tauri::command(async)]
pub fn path_user_undo(app: AppHandle) -> Result<(), String> {
    let last = backups(&app).pop().ok_or("aucune sauvegarde")?;
    write_user(&fs::read_to_string(&last).map_err(|e| e.to_string())?)?;
    fs::remove_file(last).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_entries() {
        let windir = std::env::var("WINDIR").unwrap();
        assert_eq!(expand("%WINDIR%\\System32;%NOPE_RUCHE%\\x;50%"), format!("{windir}\\System32;%NOPE_RUCHE%\\x;50%"));
        assert_eq!(split(" C:\\a ;;C:\\b\\;"), ["C:\\a", "C:\\b\\"]);
        let (s, u) = entries(&split("C:\\php;C:\\Windows"), &split("c:\\PHP\\;C:\\dead;C:\\node"), |p| p != "C:\\dead");
        assert!(!s[0].duplicate && u[0].duplicate && !u[2].duplicate);
        assert!(!u[1].exists && u[2].exists);
    }
}
