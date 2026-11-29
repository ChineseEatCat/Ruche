//! Fenêtre des dumps : les `dump()` / `dd()` de Symfony et Laravel arrivent dans Ruche au lieu de casser la page.
//! Serveur de dumps de VarDumper (`DumpServer`, 127.0.0.1:9912) lancé avec l'autoload du projet par un petit
//! script PHP de Ruche, qui écrit chaque dump en une ligne JSON (texte sans couleurs, fichier et ligne d'origine).
//! Gardés en mémoire (200) et dans `dumps/<projet>.jsonl` du dossier de données (lu par la compétence IA).

use std::collections::VecDeque;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{LazyLock, Mutex};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::{projects, services, setup};

pub const ADDR: &str = "127.0.0.1:9912";
const MAX: usize = 200;

const SCRIPT: &str = r#"<?php
// Serveur de dumps de Ruche : une ligne JSON par dump reçu.
require $argv[1];
use Symfony\Component\VarDumper\Cloner\Data;
use Symfony\Component\VarDumper\Dumper\CliDumper;
use Symfony\Component\VarDumper\Server\DumpServer;
$server = new DumpServer($argv[2]);
$dumper = new CliDumper();
$dumper->setColors(false);
$server->start();
$server->listen(function (Data $data, array $context) use ($dumper) {
    $source = $context['source'] ?? [];
    $request = $context['request'] ?? [];
    echo json_encode([
        'time' => (int) ($context['timestamp'] ?? time()),
        'file' => $source['file'] ?? null,
        'line' => $source['line'] ?? null,
        'name' => $source['name'] ?? null,
        'origin' => $request ? trim(($request['method'] ?? '') . ' ' . ($request['uri'] ?? '')) : ($context['cli']['command_line'] ?? null),
        'text' => $dumper->dump($data, true),
    ], JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES | JSON_INVALID_UTF8_SUBSTITUTE), "\n";
    flush();
});
"#;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Dump {
    time: i64,
    file: Option<String>,
    line: Option<u32>,
    name: Option<String>,
    /// `GET /produits` ou ligne de commande.
    origin: Option<String>,
    text: String,
}

struct Running {
    project: String,
    child: Child,
    _job: services::win::Job,
}

static RUNNING: LazyLock<Mutex<Option<Running>>> = LazyLock::new(Default::default);
static DUMPS: LazyLock<Mutex<VecDeque<Dump>>> = LazyLock::new(Default::default);

fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("dumps"))
}

/// Réglage du projet pour envoyer ses dumps au serveur : Laravel (`.env`) ou Symfony (`config/packages/debug.yaml`).
/// Renvoie le fichier modifié, ou None s'il n'y avait rien à changer.
fn configure(dir: &Path, kind: &str) -> Result<Option<String>, String> {
    match kind {
        "laravel" => {
            let env = fs::read_to_string(dir.join(".env")).map_err(|_| "pas de .env dans le projet")?;
            let sets = [("VAR_DUMPER_FORMAT", "server"), ("VAR_DUMPER_SERVER", ADDR)].map(|(k, v)| (k.to_string(), v.to_string()));
            let next = setup::set_vars(&env, &sets);
            if next == env {
                return Ok(None);
            }
            fs::write(dir.join(".env"), next).map_err(|e| e.to_string())?;
            Ok(Some(".env".into()))
        }
        "symfony" => {
            let file = dir.join(r"config\packages\debug.yaml");
            let yaml = fs::read_to_string(&file).map_err(|_| "symfony/debug-bundle absent (config/packages/debug.yaml introuvable)")?;
            match debug_yaml(&yaml) {
                Ok(None) => Ok(None),
                Ok(Some(next)) => {
                    fs::write(&file, next).map_err(|e| e.to_string())?;
                    Ok(Some("config/packages/debug.yaml".into()))
                }
                Err(e) => Err(e),
            }
        }
        _ => Err("fenêtre des dumps : projets Symfony et Laravel seulement".into()),
    }
}

/// `dump_destination` actif dans debug.yaml : déjà là (None), ligne commentée réactivée, ou erreur.
fn debug_yaml(yaml: &str) -> Result<Option<String>, String> {
    let lines: Vec<&str> = yaml.lines().collect();
    if lines.iter().any(|l| l.trim_start().starts_with("dump_destination:")) {
        return Ok(None);
    }
    let i = lines
        .iter()
        .position(|l| l.trim_start().trim_start_matches('#').trim_start().starts_with("dump_destination:"))
        .ok_or("ajoute `dump_destination: \"tcp://%env(VAR_DUMPER_SERVER)%\"` sous `debug:` dans config/packages/debug.yaml")?;
    let indent: String = lines[i].chars().take_while(|c| c.is_whitespace()).collect();
    let rest = lines[i].trim_start().trim_start_matches('#').trim_start();
    let nl = if yaml.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    out[i] = format!("{indent}{rest}");
    let mut text = out.join(nl);
    if yaml.ends_with('\n') {
        text.push_str(nl);
    }
    Ok(Some(text))
}

/// Démarre l'écoute des dumps pour le projet (un seul à la fois) ; renvoie le fichier du projet modifié s'il y en a un.
#[tauri::command(async)]
pub fn dumps_start(app: AppHandle, id: String) -> Result<Option<String>, String> {
    let p = projects::find(&app, &id)?;
    let dir = PathBuf::from(&p.path);
    if !dir.join(r"vendor\symfony\var-dumper\Server\DumpServer.php").is_file() {
        return Err("symfony/var-dumper absent de vendor (composer install ?)".into());
    }
    let changed = configure(&dir, &p.kind)?;
    dumps_stop();
    let php = setup::php_exe(&app, Some(&p)).ok_or("php.exe introuvable")?;
    let folder = data_dir(&app)?;
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let script = folder.join("dump-server.php");
    fs::write(&script, SCRIPT).map_err(|e| e.to_string())?;
    let mut cmd = Command::new(php);
    cmd.arg(&script).arg(dir.join(r"vendor\autoload.php")).arg(ADDR).current_dir(&dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    services::win::no_window(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let job = services::win::Job::assign(&child)?;
    job.set_kill_on_close(true);
    let stdout = child.stdout.take().ok_or("sortie indisponible")?;
    let stderr = child.stderr.take();
    // Port déjà pris ou autoload cassé : le script s'arrête tout de suite
    std::thread::sleep(std::time::Duration::from_millis(600));
    if let Ok(Some(_)) = child.try_wait() {
        let mut err = String::new();
        if let Some(mut s) = stderr {
            let _ = std::io::Read::read_to_string(&mut s, &mut err);
        }
        let first = err.lines().find(|l| !l.trim().is_empty()).unwrap_or("le serveur de dumps s'est arrêté (port 9912 déjà pris ?)");
        return Err(first.chars().take(300).collect());
    }
    if let Some(mut s) = stderr {
        std::thread::spawn(move || std::io::copy(&mut s, &mut std::io::sink()));
    }
    DUMPS.lock().unwrap().clear();
    let log = folder.join(format!("{}.jsonl", safe(&id)));
    let _ = fs::write(&log, "");
    let project = id.clone();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            let Ok(d) = serde_json::from_str::<Dump>(&line) else { continue };
            let mut all = DUMPS.lock().unwrap();
            all.push_back(d.clone());
            while all.len() > MAX {
                all.pop_front();
            }
            if all.len() == MAX {
                let text: String = all.iter().filter_map(|d| serde_json::to_string(d).ok()).map(|l| l + "\n").collect();
                let _ = fs::write(&log, text);
            } else if let Ok(mut f) = fs::OpenOptions::new().append(true).open(&log) {
                let _ = writeln!(f, "{line}");
            }
            drop(all);
            let _ = app.emit_to("main", "dump", serde_json::json!({ "project": project, "dump": d }));
        }
    });
    *RUNNING.lock().unwrap() = Some(Running { project: id, child, _job: job });
    Ok(changed)
}

pub(crate) fn safe(id: &str) -> String {
    id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect()
}

#[tauri::command]
pub fn dumps_stop() {
    if let Some(mut r) = RUNNING.lock().unwrap().take() {
        let _ = r.child.kill();
        let _ = r.child.wait();
    }
}

#[derive(Serialize)]
pub struct DumpsState {
    /// Projet écouté.
    project: Option<String>,
    dumps: Vec<Dump>,
}

#[tauri::command]
pub fn dumps_state() -> DumpsState {
    let mut running = RUNNING.lock().unwrap();
    if running.as_mut().is_some_and(|r| !matches!(r.child.try_wait(), Ok(None))) {
        *running = None;
    }
    DumpsState { project: running.as_ref().map(|r| r.project.clone()), dumps: DUMPS.lock().unwrap().iter().cloned().collect() }
}

#[tauri::command]
pub fn dumps_clear() {
    DUMPS.lock().unwrap().clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_bundle() {
        let on = "when@dev:\n    debug:\n        dump_destination: \"tcp://%env(VAR_DUMPER_SERVER)%\"\n";
        assert_eq!(debug_yaml(on), Ok(None));
        let off = "when@dev:\r\n    debug:\r\n        # dump_destination: \"tcp://%env(VAR_DUMPER_SERVER)%\"\r\n";
        assert_eq!(debug_yaml(off).unwrap().as_deref(), Some("when@dev:\r\n    debug:\r\n        dump_destination: \"tcp://%env(VAR_DUMPER_SERVER)%\"\r\n"));
        assert!(debug_yaml("when@dev:\n    debug: ~\n").is_err());
    }

    #[test]
    fn dump_line() {
        let d: Dump = serde_json::from_str(r#"{"time":1,"file":"C:/p/src/A.php","line":12,"name":"A.php","origin":"GET /x","text":"array:1 [\n  0 => 1\n]\n"}"#).unwrap();
        assert_eq!((d.line, d.origin.as_deref()), (Some(12), Some("GET /x")));
    }
}
