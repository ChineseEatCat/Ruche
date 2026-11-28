//! Consommation de Ruche (Paramètres > Système) : mémoire et processeur de Ruche et de tout ce qu'elle a lancé
//! (interface, sites intégrés par dossier de session, services, terminaux, scripts des projets).
//! Les lignes de commande des processus servent seulement à reconnaître la session d'un site ; jamais renvoyées.

use std::collections::{HashMap, HashSet};
use std::process::Command;

use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
struct Proc {
    pid: u32,
    parent: u32,
    name: Option<String>,
    mem: u64,
    cpu: f64,
    cmd: Option<String>,
}

#[derive(Deserialize)]
struct Snapshot {
    cores: f64,
    procs: Vec<Proc>,
}

/// `core` (Ruche), `ui` (interface), `site:<session>`, ou `proc` (service, terminal… : `pid` = processus lancé par Ruche).
#[derive(Serialize, Debug, PartialEq)]
pub struct Group {
    key: String,
    /// Programme du processus lancé par Ruche (`httpd.exe`…), vide pour les autres groupes.
    name: String,
    pid: u32,
    /// Octets en mémoire vive (somme des processus du groupe).
    memory: u64,
    /// Pourcentage du processeur entier.
    cpu: f64,
    processes: u32,
}

/// Dossier de session WebView2 d'un site : `…\webviews\<session>\…` dans `--user-data-dir`.
fn site_session(cmd: &str) -> Option<String> {
    let lower = cmd.to_ascii_lowercase();
    let at = lower.find("--user-data-dir=")?;
    let rest = &cmd[at..];
    let i = rest.to_ascii_lowercase().find(r"\webviews\")? + r"\webviews\".len();
    let name: String = rest[i..].chars().take_while(|c| !matches!(c, '\\' | '"' | ' ')).collect();
    (!name.is_empty()).then_some(name)
}

/// Processus de Ruche (`me`) et de ses descendants, regroupés ; le plus gourmand en mémoire d'abord.
fn groups(me: u32, snap: Snapshot) -> Vec<Group> {
    let by_pid: HashMap<u32, &Proc> = snap.procs.iter().map(|p| (p.pid, p)).collect();
    // Descendants : parcours depuis Ruche (garde contre les numéros de processus réutilisés)
    let mut keep: HashSet<u32> = HashSet::from([me]);
    let mut frontier = vec![me];
    while let Some(pid) = frontier.pop() {
        for p in snap.procs.iter().filter(|p| p.parent == pid && p.pid != pid && keep.insert(p.pid)) {
            frontier.push(p.pid);
        }
    }
    let mut out: Vec<Group> = Vec::new();
    for &pid in &keep {
        let Some(p) = by_pid.get(&pid) else { continue };
        let (key, top) = if pid == me {
            ("core".to_string(), 0)
        } else {
            // Remonte jusqu'au processus lancé directement par Ruche
            let mut cur = *p;
            let mut site = None;
            let mut webview = false;
            loop {
                if let Some(cmd) = &cur.cmd {
                    site = site.or_else(|| site_session(cmd));
                    webview |= cmd.to_ascii_lowercase().contains("--user-data-dir=");
                }
                if cur.parent == me || !keep.contains(&cur.parent) {
                    break;
                }
                match by_pid.get(&cur.parent) {
                    Some(parent) => cur = parent,
                    None => break,
                }
            }
            match site {
                Some(s) => (format!("site:{s}"), 0),
                None if webview => ("ui".to_string(), 0),
                None => ("proc".to_string(), cur.pid),
            }
        };
        let g = match out.iter_mut().position(|g| g.key == key && g.pid == top) {
            Some(i) => &mut out[i],
            None => {
                let name = if top != 0 { by_pid.get(&top).and_then(|t| t.name.clone()).unwrap_or_default() } else { String::new() };
                out.push(Group { key, name, pid: top, memory: 0, cpu: 0.0, processes: 0 });
                out.last_mut().unwrap()
            }
        };
        g.memory += p.mem;
        g.cpu += p.cpu / snap.cores.max(1.0);
        g.processes += 1;
    }
    out.sort_by(|a, b| b.memory.cmp(&a.memory));
    out
}

/// Processus Windows avec mémoire, processeur (deux relevés à 1 s d'intervalle, en % d'un cœur) et ligne de commande.
const SCRIPT: &str = r#"$ErrorActionPreference='SilentlyContinue'
[Console]::OutputEncoding=[Text.Encoding]::UTF8
$a=@{}; Get-Process | ForEach-Object { $a[$_.Id]=$_.TotalProcessorTime.TotalMilliseconds }
$t=[Diagnostics.Stopwatch]::StartNew(); Start-Sleep -Milliseconds 1000
$cpu=@{}; Get-Process | ForEach-Object { if ($a.ContainsKey($_.Id)) { $cpu[$_.Id]=($_.TotalProcessorTime.TotalMilliseconds-$a[$_.Id])/$t.Elapsed.TotalMilliseconds*100 } }
$procs=@(Get-CimInstance Win32_Process | ForEach-Object { [pscustomobject]@{pid=[int]$_.ProcessId;parent=[int]$_.ParentProcessId;name=$_.Name;mem=[int64]$_.WorkingSetSize;cpu=[double]$cpu[[int]$_.ProcessId];cmd=$_.CommandLine} })
[pscustomobject]@{cores=[Environment]::ProcessorCount;procs=$procs} | ConvertTo-Json -Compress -Depth 3"#;

/// Consommation de Ruche et de ce qu'elle a lancé (environ 2 s : deux relevés du processeur).
#[tauri::command(async)]
pub fn resource_usage() -> Result<Vec<Group>, String> {
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT]);
    crate::services::win::no_window(&mut cmd);
    let out = cmd.output().map_err(|e| e.to_string())?;
    let snap: Snapshot = serde_json::from_slice(&out.stdout).map_err(|_| "lecture des processus impossible".to_string())?;
    Ok(groups(std::process::id(), snap))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: u32, parent: u32, name: &str, mem: u64, cmd: &str) -> Proc {
        Proc { pid, parent, name: Some(name.into()), mem, cpu: 8.0, cmd: Some(cmd.into()) }
    }

    #[test]
    fn sessions() {
        assert_eq!(site_session(r#"msedgewebview2.exe --user-data-dir="C:\Users\a\AppData\Roaming\fr.noann.ruche\webviews\mail-outlook\EBWebView" --x"#).as_deref(), Some("mail-outlook"));
        assert_eq!(site_session(r#"msedgewebview2.exe --user-data-dir="C:\x\fr.noann.ruche\EBWebView""#), None);
        assert_eq!(site_session("httpd.exe -d C:/xampp"), None);
    }

    #[test]
    fn grouping() {
        let snap = Snapshot {
            cores: 4.0,
            procs: vec![
                p(1, 0, "explorer.exe", 100, ""),
                p(10, 1, "ruche.exe", 50, "ruche.exe"),
                p(11, 10, "msedgewebview2.exe", 200, r#"--user-data-dir="C:\d\EBWebView""#),
                p(12, 11, "msedgewebview2.exe", 300, "--type=renderer"),
                p(13, 10, "msedgewebview2.exe", 400, r#"--user-data-dir="C:\d\webviews\shared\EBWebView""#),
                p(14, 13, "msedgewebview2.exe", 500, "--type=renderer"),
                p(15, 10, "httpd.exe", 60, "httpd.exe"),
                p(16, 15, "httpd.exe", 40, "httpd.exe"),
                p(20, 1, "chrome.exe", 999, ""),
            ],
        };
        let g = groups(10, snap);
        let find = |k: &str| g.iter().find(|x| x.key == k).unwrap();
        assert_eq!(find("site:shared").memory, 900);
        assert_eq!(find("ui").memory, 500);
        assert_eq!(find("core").memory, 50);
        let proc = find("proc");
        assert_eq!((proc.pid, proc.name.as_str(), proc.memory, proc.processes), (15, "httpd.exe", 100, 2));
        assert_eq!(proc.cpu, 4.0);
        assert_eq!(g.len(), 4);
        assert_eq!(g[0].key, "site:shared");
    }
}
