//! Statistiques de l'app : mémoire de Ruche, regroupée par interface, pages web (une par dossier de données
//! WebView2 : chaque partition a son propre processus navigateur) et processus suivis (services, projets…).
//!
//! Mémoire = jeu de travail privé, comme la colonne « Mémoire » du Gestionnaire des tâches.

use std::collections::HashMap;
use std::sync::mpsc;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::services;

#[derive(Serialize)]
pub struct Group {
    /// `app`, `web` ou `process`.
    kind: &'static str,
    /// `web` : labels des webviews (`mail/gmail-perso`…) ; `process` : id du processus suivi ; `app` : vide.
    ids: Vec<String>,
    /// Noms des exécutables (processus non suivis).
    names: Vec<String>,
    memory: u64,
    processes: usize,
}

#[derive(Serialize)]
pub struct Stats {
    total: u64,
    /// Mémoire physique du PC.
    ram: u64,
    groups: Vec<Group>,
}

/// Pid du processus navigateur WebView2 d'une webview (attente du thread principal, 1 s au plus).
fn browser_pid(wv: &tauri::Webview) -> Option<u32> {
    let (tx, rx) = mpsc::channel();
    wv.with_webview(move |pw| unsafe {
        let mut pid = 0u32;
        if let Ok(core) = pw.controller().CoreWebView2() {
            let _ = core.BrowserProcessId(&mut pid);
        }
        let _ = tx.send(pid);
    })
    .ok()?;
    rx.recv_timeout(Duration::from_secs(1)).ok().filter(|p| *p != 0)
}

/// Descendants de `root` (lui compris) parmi les processus restants, retirés de `left`.
fn take_tree(left: &mut HashMap<u32, (u32, String)>, root: u32) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    let mut todo = vec![root];
    while let Some(p) = todo.pop() {
        if let Some((_, name)) = left.remove(&p) {
            out.push((p, name));
        }
        todo.extend(left.iter().filter(|(_, (parent, _))| *parent == p).map(|(pid, _)| *pid));
    }
    out
}

#[tauri::command(async)]
pub fn app_stats(app: AppHandle) -> Stats {
    let me = std::process::id();
    let all = services::win::processes();
    // Processus de Ruche : descendants de ruche.exe
    let mut left: HashMap<u32, (u32, String)> = HashMap::new();
    {
        let by_pid: HashMap<u32, (u32, String)> = all.into_iter().map(|(p, parent, n)| (p, (parent, n))).collect();
        let mut tree = by_pid.clone();
        for (p, n) in take_tree(&mut tree, me) {
            left.insert(p, (by_pid[&p].0, n));
        }
    }
    let mem = |procs: &[(u32, String)]| procs.iter().map(|(p, _)| win::memory(*p)).sum::<u64>();
    let mut groups = Vec::new();

    // Pages web, groupées par processus navigateur ; l'interface (`main`) à part
    let mut browsers: HashMap<u32, Vec<String>> = HashMap::new();
    for (label, wv) in app.webviews() {
        if let Some(pid) = browser_pid(&wv) {
            browsers.entry(pid).or_default().push(label);
        }
    }
    let mut ui = vec![(me, String::new())];
    left.remove(&me);
    for (pid, mut labels) in browsers {
        let procs = take_tree(&mut left, pid);
        if labels.iter().any(|l| l == "main") {
            ui.extend(procs);
            continue;
        }
        labels.sort();
        let ids = labels.iter().filter_map(|l| l.strip_prefix("web/").map(String::from)).collect();
        groups.push(Group { kind: "web", ids, names: Vec::new(), memory: mem(&procs), processes: procs.len() });
    }
    groups.insert(0, Group { kind: "app", ids: Vec::new(), names: Vec::new(), memory: mem(&ui), processes: ui.len() });

    // Processus suivis : services, scripts des projets, Merise Studio…
    for (id, pid) in services::running_pids(&app) {
        let procs = take_tree(&mut left, pid);
        if !procs.is_empty() {
            groups.push(Group { kind: "process", ids: vec![id], names: Vec::new(), memory: mem(&procs), processes: procs.len() });
        }
    }

    // Le reste (terminaux, git, curl…), par exécutable
    let mut rest: HashMap<String, Vec<(u32, String)>> = HashMap::new();
    for (pid, (_, name)) in left {
        rest.entry(name.clone()).or_default().push((pid, name));
    }
    for (name, procs) in rest {
        groups.push(Group { kind: "other", ids: Vec::new(), names: vec![name], memory: mem(&procs), processes: procs.len() });
    }

    groups.sort_by(|a, b| b.memory.cmp(&a.memory));
    Stats { total: groups.iter().map(|g| g.memory).sum(), ram: win::ram(), groups }
}

/// Arrête un processus suivi par Ruche (service, script de projet…) ; aucun autre.
#[tauri::command(async)]
pub fn stats_stop(app: AppHandle, id: String) -> Result<(), String> {
    if !services::is_running(&app, &id) {
        return Err("processus inconnu".into());
    }
    services::stop(&app, &id);
    Ok(())
}

mod win {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2};
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

    /// Jeu de travail privé (0 si le processus est inaccessible).
    pub fn memory(pid: u32) -> u64 {
        unsafe {
            let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return 0 };
            let mut c = PROCESS_MEMORY_COUNTERS_EX2 { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
            let ok = K32GetProcessMemoryInfo(h, &mut c as *mut _ as *mut PROCESS_MEMORY_COUNTERS, c.cb).as_bool();
            let _ = CloseHandle(h);
            if ok { c.PrivateWorkingSetSize as u64 } else { 0 }
        }
    }

    pub fn ram() -> u64 {
        unsafe {
            let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
            if GlobalMemoryStatusEx(&mut m).is_ok() { m.ullTotalPhys } else { 0 }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trees_and_memory() {
        let mut left: HashMap<u32, (u32, String)> =
            [(10, (1, "a".into())), (11, (10, "b".into())), (12, (11, "c".into())), (20, (1, "d".into()))].into_iter().collect();
        let mut t: Vec<u32> = take_tree(&mut left, 10).into_iter().map(|x| x.0).collect();
        t.sort();
        assert_eq!(t, [10, 11, 12]);
        assert_eq!(left.len(), 1);
        assert!(win::memory(std::process::id()) > 0);
        assert!(win::ram() > 0);
    }
}
