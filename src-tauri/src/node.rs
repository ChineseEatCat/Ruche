//! Versions de Node.js pour les projets : celles téléchargées par Ruche (nodejs.org), celles de NVM s'il est
//! installé, et celle du système. Chaque projet utilise la version demandée par `.nvmrc`, `.node-version`
//! ou `engines.node` de package.json, placée en tête du PATH de ses commandes : pas d'admin, pas de
//! version globale à changer, deux projets peuvent tourner avec deux versions différentes.

use std::cmp::Ordering;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Serialize;
use tauri::AppHandle;

use crate::services::{self, glob, version_key};

use crate::services::win::CREATE_NO_WINDOW;

#[derive(Serialize, Clone, Debug)]
pub struct NodeInstall {
    pub version: String,
    /// Dossier qui contient node.exe et npm.cmd.
    pub dir: PathBuf,
    /// `ruche`, `nvm` ou `system`.
    pub source: &'static str,
}

fn version_of(exe: &Path) -> Option<String> {
    let out = Command::new(exe).arg("-v").creation_flags(CREATE_NO_WINDOW).stdin(Stdio::null()).output().ok()?;
    let v = String::from_utf8_lossy(&out.stdout).trim().trim_start_matches('v').to_string();
    (out.status.success() && !v.is_empty()).then_some(v)
}

fn ruche_dir() -> PathBuf {
    services::ruche_services().join("node")
}

/// Variable d'environnement de l'utilisateur, lue aussi dans le registre : nvm installé après le démarrage de Ruche.
fn env_var(name: &str) -> Option<PathBuf> {
    let v = std::env::var(name).ok().or_else(|| crate::winpath::user_env(name))?;
    (!v.trim().is_empty()).then(|| PathBuf::from(v.trim()))
}

/// Dossiers des versions de nvm-windows : `root:` de son settings.txt (choisi à l'installation), NVM_HOME,
/// puis les dossiers par défaut.
fn nvm_roots() -> Vec<PathBuf> {
    let home = env_var("NVM_HOME");
    let root = home.as_ref().and_then(|h| fs::read_to_string(h.join("settings.txt")).ok()).and_then(|t| {
        t.lines().find_map(|l| l.trim().strip_prefix("root:").map(|r| PathBuf::from(r.trim())))
    });
    let defaults = ["APPDATA", "LOCALAPPDATA"].map(|k| env_var(k).map(|d| d.join("nvm")));
    // Mêmes versions vues deux fois : dédoublonnées par installs()
    [root, home].into_iter().chain(defaults).flatten().collect()
}

/// Versions installées, les plus récentes d'abord (une seule entrée par version, Ruche en priorité).
pub fn installs() -> Vec<NodeInstall> {
    let mut out = Vec::new();
    let mut add = |exe: PathBuf, version: String, source| {
        if let Some(dir) = exe.parent() {
            out.push(NodeInstall { version, dir: dir.to_path_buf(), source });
        }
    };
    for (exe, name) in glob(&ruche_dir(), r"node*\node.exe") {
        add(exe, name.trim_start_matches("node").to_string(), "ruche");
    }
    for root in nvm_roots() {
        for (exe, name) in glob(&root, r"v*\node.exe") {
            add(exe, name.trim_start_matches('v').to_string(), "nvm");
        }
    }
    // Node.js installé, ou version active de nvm (lien NVM_SYMLINK, C:\Program Files\nodejs par défaut)
    let system = [env_var("NVM_SYMLINK"), env_var("ProgramFiles").map(|pf| pf.join("nodejs"))];
    for exe in system.into_iter().flatten().map(|d| d.join("node.exe")) {
        if let Some(v) = exe.is_file().then(|| version_of(&exe)).flatten() {
            add(exe, v, "system");
        }
    }
    out.sort_by(|a, b| version_key(&b.version).cmp(&version_key(&a.version)));
    out.dedup_by(|a, b| a.version == b.version);
    out
}

/// Version demandée par le projet : (spécification, fichier qui la donne).
pub fn project_spec(dir: &Path) -> Option<(String, &'static str)> {
    for file in [".nvmrc", ".node-version"] {
        if let Ok(text) = fs::read_to_string(dir.join(file)) {
            if let Some(line) = text.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#')) {
                return Some((line.to_string(), file));
            }
        }
    }
    let pkg: serde_json::Value = serde_json::from_str(&fs::read_to_string(dir.join("package.json")).ok()?).ok()?;
    pkg["engines"]["node"].as_str().map(|s| (s.trim().to_string(), "package.json"))
}

const LTS: &[(&str, u32)] = &[
    ("argon", 4), ("boron", 6), ("carbon", 8), ("dubnium", 10), ("erbium", 12), ("fermium", 14), ("gallium", 16),
    ("hydrogen", 18), ("iron", 20), ("jod", 22), ("krypton", 24), ("lithium", 26),
];

/// Parties numériques d'une version partielle : `18.x` → [18], `v20.11` → [20, 11].
fn partial(s: &str) -> Vec<u32> {
    s.trim().trim_start_matches('v').split('.').map_while(|p| p.parse().ok()).collect()
}

/// Compare la version sur les seules parties données : 20.11.1 vs `20` → égal.
fn cmp_part(v: &[u32], p: &[u32]) -> Ordering {
    (0..p.len()).map(|i| v.get(i).copied().unwrap_or(0)).cmp(p.iter().copied())
}

fn comparator(v: &[u32], c: &str) -> bool {
    let op = [">=", "<=", ">", "<", "=", "^", "~"].into_iter().find(|op| c.starts_with(op)).unwrap_or("");
    let p = partial(&c[op.len()..]);
    let ord = cmp_part(v, &p);
    match op {
        ">=" => ord.is_ge(),
        ">" => ord.is_gt(),
        "<=" => ord.is_le(),
        "<" => ord.is_lt(),
        "^" => v.first() == p.first() && ord.is_ge(),
        "~" => cmp_part(v, &p[..p.len().min(2)]).is_eq() && ord.is_ge(),
        _ => ord.is_eq(),
    }
}

/// La version répond-elle à la spécification ? Formes npm courantes : `20`, `v18.17.0`, `18.x`, `^18.0.0`,
/// `~20.11`, `>=18 <21`, `18 || 20`, `16 - 18`, `lts/*`, `lts/iron`, `node`.
// ponytail: sous-ensemble des plages npm (pas de préversions), suffisant pour .nvmrc et engines.node
pub fn satisfies(version: &str, spec: &str) -> bool {
    let v = version_key(version);
    let spec = spec.trim().to_lowercase();
    if let Some(name) = spec.strip_prefix("lts/") {
        return match LTS.iter().find(|(n, _)| *n == name) {
            Some((_, major)) => v.first() == Some(major),
            None => v.first().is_some_and(|m| m % 2 == 0), // lts/* : les versions paires deviennent LTS
        };
    }
    if matches!(spec.as_str(), "" | "*" | "x" | "node" | "latest" | "current") {
        return true;
    }
    spec.split("||").any(|alt| {
        if let Some((lo, hi)) = alt.split_once(" - ") {
            return cmp_part(&v, &partial(lo)).is_ge() && cmp_part(&v, &partial(hi)).is_le();
        }
        // `>= 18` → `>=18`
        let mut alt = alt.trim().to_string();
        for op in [">=", "<=", ">", "<", "=", "^", "~"] {
            alt = alt.replace(&format!("{op} "), op);
        }
        alt.split_whitespace().all(|c| comparator(&v, c))
    })
}

/// Version utilisée par un projet : celle choisie, sinon la plus récente qui répond à la demande du projet,
/// sinon (pas de demande) celle du système ou la plus récente.
pub fn resolve(installs: &[NodeInstall], spec: Option<&str>, chosen: Option<&str>) -> Option<NodeInstall> {
    if let Some(found) = chosen.and_then(|c| installs.iter().find(|i| i.version == c)) {
        return Some(found.clone());
    }
    match spec {
        Some(spec) => installs.iter().find(|i| satisfies(&i.version, spec)).cloned(),
        None => installs.iter().find(|i| i.source == "system").or(installs.first()).cloned(),
    }
}

/// Version à télécharger : la plus récente qui répond à la demande, ou la dernière LTS.
pub fn candidate(spec: Option<&str>) -> Option<String> {
    let index = services::node_index().ok()?;
    match spec {
        Some(spec) => index.into_iter().find(|(v, _)| satisfies(v, spec)).map(|(v, _)| v),
        None => index.into_iter().find(|(_, lts)| lts.is_some()).map(|(v, _)| v),
    }
}

// ---------- Commandes ----------

#[tauri::command(async)]
pub fn node_installs() -> Vec<NodeInstall> {
    installs()
}

/// Télécharge une version officielle (vérifiée dans la liste de nodejs.org).
#[tauri::command(async)]
pub fn node_download(app: AppHandle, version: String) -> Result<Vec<NodeInstall>, String> {
    services::download_node(&app, &version)?;
    Ok(installs())
}

/// Supprime une version téléchargée par Ruche (celles de NVM et du système ne sont pas touchées).
#[tauri::command(async)]
pub fn node_remove(version: String) -> Result<Vec<NodeInstall>, String> {
    let install = installs().into_iter().find(|i| i.version == version && i.source == "ruche").ok_or("version inconnue")?;
    if !install.dir.starts_with(ruche_dir()) {
        return Err("dossier inattendu".into());
    }
    fs::remove_dir_all(&install.dir).map_err(|e| e.to_string())?;
    Ok(installs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specs() {
        let ok = |v, s| satisfies(v, s);
        assert!(ok("20.11.1", "20") && ok("20.11.1", "v20.11.1") && ok("20.11.1", "20.x") && !ok("22.1.0", "20"));
        assert!(ok("18.20.0", "^18.17.0") && !ok("18.16.0", "^18.17.0") && !ok("19.0.0", "^18"));
        assert!(ok("20.11.5", "~20.11") && !ok("20.12.0", "~20.11"));
        assert!(ok("20.0.0", ">=18 <21") && !ok("21.0.0", ">=18 <21") && ok("18.0.0", ">= 18"));
        assert!(ok("20.1.0", "18 || 20") && !ok("19.1.0", "^18 || ^20"));
        assert!(ok("17.3.0", "16 - 18") && !ok("19.0.0", "16 - 18"));
        assert!(ok("20.5.0", "lts/iron") && ok("22.0.0", "lts/*") && !ok("23.0.0", "lts/*") && ok("23.0.0", "node"));
    }

    #[test]
    fn pick() {
        let i = |v: &str, s| NodeInstall { version: v.into(), dir: PathBuf::new(), source: s };
        let all = [i("22.1.0", "ruche"), i("20.11.1", "nvm"), i("18.20.0", "system")];
        assert_eq!(resolve(&all, Some("20"), None).unwrap().version, "20.11.1");
        assert_eq!(resolve(&all, Some("16"), None).map(|x| x.version), None);
        assert_eq!(resolve(&all, None, None).unwrap().version, "18.20.0");
        assert_eq!(resolve(&all, Some("20"), Some("22.1.0")).unwrap().version, "22.1.0");
    }

    /// Liste réelle : `cargo test -- --ignored --nocapture real_node`
    #[test]
    #[ignore]
    fn real_node() {
        let _ = services::APP_DATA.set(PathBuf::from(std::env::var("APPDATA").unwrap()).join("fr.noann.ruche"));
        println!("installées : {:?}", installs().iter().map(|i| (&i.version, i.source)).collect::<Vec<_>>());
        println!("candidate 20 : {:?} / lts : {:?}", candidate(Some("20")), candidate(None));
        println!("menu : {:?}", services::list_releases("node").map(|l| serde_json::to_string(&l).unwrap()));
    }
}
