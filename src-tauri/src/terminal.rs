//! Terminal intégré (§11.3) : pseudo-consoles Windows (ConPTY) via portable-pty, affichées par xterm.js.
//!
//! Sécurité : le frontend choisit seulement `powershell` ou `cmd` (exécutables de System32) et, au besoin,
//! l'id d'un projet enregistré pour le dossier de départ. Aucune commande ni chemin arbitraire.
//! La sortie ne part que vers la webview principale (`emit_to("main")`), jamais vers les sites intégrés.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::services::system32;
use crate::services::win::Job;

struct Session {
    master: Box<dyn MasterPty + Send>,
    /// À part du verrou commun : une écriture bloquée (entrée pleine) ne fige pas les autres terminaux.
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    /// Shell et tout ce qu'il lance (npm run dev…) : arrêtés ensemble, même si Ruche se ferme brutalement.
    job: Option<Job>,
}

impl Session {
    fn kill(&mut self) {
        match &self.job {
            Some(job) => job.terminate(),
            None => {
                let _ = self.killer.kill();
            }
        }
    }
}

#[derive(Default)]
pub struct Terminals {
    sessions: Mutex<HashMap<u32, Session>>,
    next: AtomicU32,
}

#[derive(Serialize, Clone)]
struct Output {
    id: u32,
    data: String,
}

#[derive(Serialize)]
pub struct TermInfo {
    id: u32,
    title: String,
    cwd: String,
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize { rows: rows.clamp(2, 500), cols: cols.clamp(10, 1000), pixel_width: 0, pixel_height: 0 }
}

/// Ouvre un terminal : `shell` = `powershell` (par défaut) ou `cmd` ; `project` = id d'un projet enregistré.
#[tauri::command(async)]
pub fn term_open(app: AppHandle, shell: String, project: Option<String>, cols: u16, rows: u16) -> Result<TermInfo, String> {
    let (exe, name) = match shell.as_str() {
        "cmd" => (system32("cmd.exe"), "Invite de commandes"),
        _ => (system32(r"WindowsPowerShell\v1.0\powershell.exe"), "PowerShell"),
    };
    let mut cmd = CommandBuilder::new(exe);
    if shell != "cmd" {
        cmd.arg("-NoLogo");
    }
    let (cwd, title) = match project {
        Some(id) => {
            let p = crate::projects::find(&app, &id)?;
            if let Some(path) = crate::projects::tools_path(&p) {
                cmd.env("PATH", path); // versions de PHP et de Node.js du projet en premier
            }
            if let Some(home) = crate::projects::java_home(&p) {
                cmd.env("JAVA_HOME", home);
            }
            (PathBuf::from(&p.path), p.name.clone())
        }
        None => (std::env::var("USERPROFILE").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(r"C:\")), name.to_string()),
    };
    cmd.cwd(&cwd);

    let pair = native_pty_system().openpty(size(cols, rows)).map_err(|e| e.to_string())?;
    let mut child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
    drop(pair.slave);
    let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
    let writer = pair.master.take_writer().map_err(|e| e.to_string())?;
    let killer = child.clone_killer();
    let job = child.process_id().and_then(|pid| Job::assign_pid(pid).ok());
    if let Some(j) = &job {
        j.set_kill_on_close(true);
    }

    let state = app.state::<Terminals>();
    let id = state.next.fetch_add(1, Ordering::Relaxed) + 1;
    state.sessions.lock().unwrap().insert(id, Session { master: pair.master, writer: Arc::new(Mutex::new(writer)), killer, job });

    // Lecture : texte UTF-8 (un caractère coupé entre deux lectures attend la suivante)
    let out = app.clone();
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        let mut pending: Vec<u8> = Vec::new();
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 {
                break;
            }
            pending.extend_from_slice(&buf[..n]);
            let cut = match std::str::from_utf8(&pending) {
                Ok(_) => pending.len(),
                Err(e) if e.error_len().is_none() => e.valid_up_to(),
                Err(_) => pending.len(),
            };
            let data = String::from_utf8_lossy(&pending[..cut]).into_owned();
            pending.drain(..cut);
            if !data.is_empty() {
                let _ = out.emit_to("main", "term-output", Output { id, data });
            }
        }
    });

    // Fin du shell : la pseudo-console est fermée (ce qui termine aussi la lecture), puis l'interface est prévenue
    let done = app.clone();
    std::thread::spawn(move || {
        let _ = child.wait();
        done.state::<Terminals>().sessions.lock().unwrap().remove(&id);
        let _ = done.emit_to("main", "term-exit", id);
    });

    Ok(TermInfo { id, title, cwd: cwd.to_string_lossy().to_string() })
}

#[tauri::command(async)]
pub fn term_write(app: AppHandle, id: u32, data: String) -> Result<(), String> {
    let writer = app.state::<Terminals>().sessions.lock().unwrap().get(&id).map(|s| s.writer.clone()).ok_or("terminal fermé")?;
    let mut w = writer.lock().unwrap();
    w.write_all(data.as_bytes()).and_then(|_| w.flush()).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn term_resize(app: AppHandle, id: u32, cols: u16, rows: u16) -> Result<(), String> {
    let state = app.state::<Terminals>();
    let sessions = state.sessions.lock().unwrap();
    let s = sessions.get(&id).ok_or("terminal fermé")?;
    s.master.resize(size(cols, rows)).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn term_close(app: AppHandle, id: u32) {
    if let Some(s) = app.state::<Terminals>().sessions.lock().unwrap().get_mut(&id) {
        s.kill();
    }
}

/// Fermeture de Ruche : arrêt de tous les shells et de ce qu'ils ont lancé.
pub fn close_all(app: &AppHandle) {
    for s in app.state::<Terminals>().sessions.lock().unwrap().values_mut() {
        s.kill();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ConPTY : une commande lancée dans une pseudo-console renvoie bien sa sortie.
    #[test]
    fn conpty_echo() {
        let pair = native_pty_system().openpty(size(80, 24)).unwrap();
        let mut cmd = CommandBuilder::new(system32("cmd.exe"));
        cmd.args(["/D", "/C", "echo ruche-ok"]);
        let mut child = pair.slave.spawn_command(cmd).unwrap();
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().unwrap();
        // Lecture en parallèle, comme dans term_open (la pseudo-console ne se vide que si on la lit)
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 || tx.send(String::from_utf8_lossy(&buf[..n]).into_owned()).is_err() {
                    break;
                }
            }
        });
        // ConPTY demande d'abord la position du curseur (ESC[6n) ; xterm.js y répond tout seul, ici on répond à la main
        let mut writer = pair.master.take_writer().unwrap();
        let mut out = String::new();
        while let Ok(part) = rx.recv_timeout(std::time::Duration::from_secs(5)) {
            if part.contains("[6n") {
                writer.write_all(b"[1;1R").unwrap();
            }
            out += &part;
            if out.contains("ruche-ok") {
                break;
            }
        }
        assert!(out.contains("ruche-ok"), "{out:?}");
        let _ = child.wait();
    }

    /// Le Job arrête aussi les programmes lancés par le shell (ici `ping`, fils de cmd).
    #[test]
    fn job_kills_children() {
        use crate::services::win::processes;
        let mut cmd = std::process::Command::new(system32("cmd.exe"));
        cmd.args(["/D", "/C", "ping -n 30 127.0.0.1 >nul"]);
        crate::services::win::no_window(&mut cmd);
        let mut shell = cmd.spawn().unwrap();
        let job = Job::assign_pid(shell.id()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(800));
        let ping = |pid: u32| processes().into_iter().find(|p| p.1 == pid && p.2.eq_ignore_ascii_case("PING.EXE")).map(|p| p.0);
        let child = ping(shell.id()).expect("ping lancé par cmd");
        job.terminate();
        shell.wait().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(!processes().iter().any(|p| p.0 == child && p.2.eq_ignore_ascii_case("PING.EXE")), "ping toujours en vie");
    }
}
