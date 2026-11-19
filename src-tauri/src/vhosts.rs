//! Adresses locales des projets (`mon-projet.test` / `.local`) et version de PHP par projet sous Apache (§11.3).
//!
//! - Apache : Ruche génère `apache/ruche.conf` (hôtes virtuels + PHP en FastCGI) et l'inclut au démarrage
//!   d'Apache avec `-c Include` : le `httpd.conf` de XAMPP / WAMP / Laragon n'est jamais modifié.
//! - Version de PHP : un `php-cgi.exe -b` par version choisie, branché par `SetHandler proxy:fcgi` sur le dossier
//!   du projet. Prend le pas sur le mod_php d'Apache, pour ce dossier seulement.
//! - Fichier hosts : un bloc Ruche, écrit par Ruche relancé en administrateur (UAC) pour cette seule opération,
//!   après sauvegarde dans `hosts.ruche.bak`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use tauri::{AppHandle, Manager};

use crate::projects::Project;
use crate::services;

const BEGIN: &str = "# >>> Ruche (adresses locales des projets, géré par Ruche)";
const END: &str = "# <<< Ruche";
/// Premier port des serveurs FastCGI de PHP (un par version utilisée).
const FCGI_BASE: u16 = 9170;
const ELEVATED_ARG: &str = "--ruche-hosts";

/// `mon-projet.test` ou `mon-projet.local` : minuscules, chiffres, tirets (rien d'interprétable par Apache ou hosts).
pub(crate) fn valid_host(h: &str) -> bool {
    let labels: Vec<&str> = h.split('.').collect();
    h.len() <= 100
        && labels.len() >= 2
        && matches!(labels.last(), Some(&"test" | &"local"))
        && labels.iter().all(|l| {
            !l.is_empty() && l.len() <= 63 && !l.starts_with('-') && !l.ends_with('-') && l.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        })
}

// ---------- Apache ----------

/// `php-cgi.exe` à côté du `php.exe` choisi pour le projet.
fn php_cgi(p: &Project) -> Option<PathBuf> {
    let cgi = Path::new(p.php.as_deref()?).with_file_name("php-cgi.exe");
    cgi.is_file().then_some(cgi)
}

/// Un serveur FastCGI par version de PHP utilisée : (php-cgi.exe, port).
fn fcgi_map(projects: &[Project]) -> Vec<(PathBuf, u16)> {
    let set: BTreeSet<PathBuf> = projects.iter().filter_map(php_cgi).collect();
    set.into_iter().zip(FCGI_BASE..).collect()
}

/// Dossier servi : `public/` (Symfony, Laravel) s'il contient un index.php, sinon le dossier du projet.
fn doc_root(p: &Project) -> PathBuf {
    let public = Path::new(&p.path).join("public");
    if public.join("index.php").is_file() {
        public
    } else {
        PathBuf::from(&p.path)
    }
}

/// Chemin pour Apache : barres obliques. Un chemin Windows ne contient jamais `"` ni de retour à la ligne.
fn ap(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_string()
}

fn apache_conf(projects: &[Project], port: u16, fcgi: &[(PathBuf, u16)]) -> String {
    let mut c = String::from("# Généré par Ruche à chaque démarrage d'Apache : ne pas modifier.\n\n");
    let php: Vec<(&Project, u16)> =
        projects.iter().filter_map(|p| php_cgi(p).and_then(|cgi| fcgi.iter().find(|(x, _)| *x == cgi)).map(|(_, port)| (p, *port))).collect();
    if !php.is_empty() {
        c.push_str("<IfModule !proxy_module>\n  LoadModule proxy_module modules/mod_proxy.so\n</IfModule>\n");
        c.push_str("<IfModule !proxy_fcgi_module>\n  LoadModule proxy_fcgi_module modules/mod_proxy_fcgi.so\n</IfModule>\n\n");
    }
    for (p, fport) in &php {
        // Sous Windows, mod_proxy_fcgi transmet « /C:/… » (ou « proxy:fcgi://hôte:port/C:/… ») : on rend le vrai chemin à PHP
        c.push_str(&format!(
            "# {name} : {cgi}\n<Directory \"{dir}\">\n  <FilesMatch \"\\.php$\">\n    SetHandler \"proxy:fcgi://127.0.0.1:{fport}/\"\n  </FilesMatch>\n  ProxyFCGISetEnvIf \"reqenv('SCRIPT_FILENAME') =~ m#^(?:proxy:fcgi://[^/]*)?/([A-Za-z]:.*)#\" SCRIPT_FILENAME \"$1\"\n</Directory>\n\n",
            name = p.name.replace('\n', " "),
            cgi = php_cgi(p).map(|x| ap(&x)).unwrap_or_default(),
            dir = ap(Path::new(&p.path)),
        ));
    }
    let hosts: Vec<&Project> = projects.iter().filter(|p| p.host.as_deref().is_some_and(valid_host)).collect();
    if !hosts.is_empty() {
        // Sans hôte virtuel existant, le premier déclaré devient celui par défaut : on garde localhost tel quel
        c.push_str(&format!("<VirtualHost *:{port}>\n  ServerName localhost\n</VirtualHost>\n\n"));
    }
    for p in hosts {
        let root = ap(&doc_root(p));
        c.push_str(&format!(
            "<VirtualHost *:{port}>\n  ServerName {host}\n  DocumentRoot \"{root}\"\n  <Directory \"{root}\">\n    Options +Indexes +FollowSymLinks\n    AllowOverride All\n    Require local\n  </Directory>\n</VirtualHost>\n\n",
            host = p.host.as_deref().unwrap_or_default(),
        ));
    }
    c
}

/// Avant le démarrage d'Apache par Ruche : écrit la conf, lance les serveurs FastCGI de PHP. Renvoie la conf à inclure.
pub(crate) fn prepare_apache(app: &AppHandle, apache_id: &str, port: u16) -> Result<PathBuf, String> {
    let projects = crate::projects::load(app)?;
    let fcgi = fcgi_map(&projects);
    for (cgi, fport) in &fcgi {
        if let Err(e) = start_fcgi(app, cgi, *fport) {
            services::log(app, apache_id, format!("PHP FastCGI {} : {e}", version_of(cgi)));
        }
    }
    let file = app.path().app_data_dir().map_err(|e| e.to_string())?.join(r"apache\ruche.conf");
    fs::create_dir_all(file.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::write(&file, apache_conf(&projects, port, &fcgi)).map_err(|e| e.to_string())?;
    Ok(file)
}

/// `php8.3.14` : nom du dossier de PHP.
fn version_of(cgi: &Path) -> String {
    cgi.parent().and_then(|d| d.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

// ponytail: php-cgi traite une requête à la fois sous Windows (pas de processus fils) ; suffisant en local,
// plusieurs instances derrière un balancer si des pages lentes se bloquent entre elles.
fn start_fcgi(app: &AppHandle, cgi: &Path, port: u16) -> Result<(), String> {
    let id = format!("fcgi:{port}");
    if services::is_running(app, &id) {
        return Ok(());
    }
    if let Some(owner) = services::port_owner(port) {
        return Err(format!("port {port} déjà utilisé par {} (PID {})", owner.name, owner.pid));
    }
    let mut cmd = Command::new(cgi);
    // PHP_FCGI_MAX_REQUESTS=0 : pas d'arrêt après 500 requêtes
    cmd.arg("-b").arg(format!("127.0.0.1:{port}")).env("PHP_FCGI_MAX_REQUESTS", "0").current_dir(cgi.parent().unwrap_or(cgi));
    let name = format!("PHP FastCGI ({})", version_of(cgi));
    services::spawn_tracked(app, &id, &name, cmd, serde_json::json!({ "module": "services" }))
}

// ---------- Fichier hosts ----------

fn hosts_file() -> PathBuf {
    PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())).join(r"System32\drivers\etc\hosts")
}

/// Le fichier hosts avec le bloc Ruche remplacé (retiré s'il n'y a plus d'adresse).
fn hosts_with(current: &str, names: &[String]) -> String {
    let mut out = String::new();
    let mut inside = false;
    for line in current.lines() {
        match line.trim() {
            l if l == BEGIN => inside = true,
            l if l == END && inside => inside = false,
            _ if inside => {}
            _ => {
                out.push_str(line);
                out.push_str("\r\n");
            }
        }
    }
    if !names.is_empty() {
        out.push_str(BEGIN);
        out.push_str("\r\n");
        for n in names {
            out.push_str(&format!("127.0.0.1 {n}\r\n::1 {n}\r\n"));
        }
        out.push_str(END);
        out.push_str("\r\n");
    }
    out
}

fn read_hosts() -> Result<String, String> {
    let bytes = fs::read(hosts_file()).map_err(|e| format!("fichier hosts illisible : {e}"))?;
    String::from_utf8(bytes).map_err(|_| "fichier hosts dans un encodage inattendu : modification annulée".into())
}

/// Met le bloc Ruche du fichier hosts à jour avec les adresses de tous les projets. Demande l'UAC seulement s'il change.
fn sync_hosts(app: &AppHandle) -> Result<(), String> {
    let names: BTreeSet<String> = crate::projects::load(app)?.into_iter().filter_map(|p| p.host).filter(|h| valid_host(h)).collect();
    let names: Vec<String> = names.into_iter().collect();
    let current = read_hosts()?;
    if hosts_with(&current, &names).lines().eq(current.lines()) {
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    // Noms validés : lettres, chiffres, `.` et `-`, rien à échapper
    let params = std::iter::once(ELEVATED_ARG.to_string()).chain(names).collect::<Vec<_>>().join(" ");
    match win::run_elevated(&exe, &params)? {
        0 => Ok(()),
        code => Err(format!("fichier hosts non modifié (code {code})")),
    }
}

/// Point d'entrée de Ruche relancé en administrateur : `ruche.exe --ruche-hosts a.test b.local`.
/// Sauvegarde le fichier hosts, réécrit le bloc Ruche, puis quitte. `None` : lancement normal.
pub fn elevated_entry() -> Option<i32> {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some(ELEVATED_ARG) {
        return None;
    }
    let names: Vec<String> = args.collect();
    if !names.iter().all(|n| valid_host(n)) {
        return Some(2);
    }
    let file = hosts_file();
    let Ok(current) = read_hosts() else { return Some(3) };
    if fs::copy(&file, file.with_file_name("hosts.ruche.bak")).is_err() {
        return Some(4);
    }
    Some(if fs::write(&file, hosts_with(&current, &names)).is_ok() { 0 } else { 5 })
}

// ---------- Commande ----------

/// Après un changement d'adresse ou de version de PHP : Apache lancé par Ruche redémarre (nouvelle conf),
/// puis le fichier hosts est mis à jour (fenêtre UAC si besoin).
#[tauri::command(async)]
pub fn vhosts_apply(app: AppHandle) -> Result<(), String> {
    let config = services::load_config(&app)?;
    for s in config.services.iter().filter(|s| s.kind == "apache" && services::is_running(&app, &s.id)) {
        services::service_restart(app.clone(), s.id.clone())?;
    }
    sync_hosts(&app)
}

mod win {
    use std::path::Path;

    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED};
    use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

    /// Lance `exe params` en administrateur (fenêtre UAC) et attend son code de sortie.
    pub fn run_elevated(exe: &Path, params: &str) -> Result<u32, String> {
        let (verb, file, params) = (HSTRING::from("runas"), HSTRING::from(exe.as_os_str()), HSTRING::from(params));
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: PCWSTR(verb.as_ptr()),
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: PCWSTR(params.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        unsafe {
            if let Err(e) = ShellExecuteExW(&mut info) {
                return Err(if e.code() == ERROR_CANCELLED.to_hresult() { "autorisation administrateur refusée".into() } else { e.message() });
            }
            let mut code = 1u32;
            WaitForSingleObject(info.hProcess, INFINITE);
            let _ = GetExitCodeProcess(info.hProcess, &mut code);
            let _ = CloseHandle(info.hProcess);
            Ok(code)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(path: &str, host: Option<&str>, php: Option<&str>) -> Project {
        serde_json::from_value(serde_json::json!({
            "id": "1", "name": "Démo", "path": path, "kind": "php", "editor": null, "services": [], "localUrl": null,
            "host": host, "php": php, "profileIds": ["ecole"], "lastOpened": null
        }))
        .unwrap()
    }

    #[test]
    fn hosts_and_names() {
        assert!(valid_host("mon-projet.test") && valid_host("a.b.local") && valid_host("site2.test"));
        assert!(!valid_host("test") && !valid_host("x.com") && !valid_host("-a.test") && !valid_host("A.test") && !valid_host("a b.test") && !valid_host("a..test"));
        let base = "127.0.0.1 localhost\n";
        let with = hosts_with(base, &["a.test".into()]);
        assert!(with.contains("127.0.0.1 a.test\r\n::1 a.test") && with.starts_with("127.0.0.1 localhost\r\n"));
        // Remplacement du bloc, puis retrait : le fichier revient à l'identique
        let other = hosts_with(&with, &["b.local".into()]);
        assert!(!other.contains("a.test") && other.contains("b.local"));
        assert!(hosts_with(&other, &[]).lines().eq(base.lines()));
    }

    #[test]
    fn conf_for_projects() {
        let dir = std::env::temp_dir().join("ruche-vhost-test");
        fs::create_dir_all(dir.join("public")).unwrap();
        fs::write(dir.join(r"public\index.php"), "<?php").unwrap();
        let p = project(dir.to_str().unwrap(), Some("demo.test"), None);
        let conf = apache_conf(&[p], 80, &[]);
        assert!(conf.contains("ServerName demo.test") && conf.contains("ruche-vhost-test/public\"") && conf.contains("ServerName localhost"));
        assert!(!conf.contains("proxy_fcgi"));
        assert_eq!(apache_conf(&[project("C:/x", None, None)], 80, &[]).lines().filter(|l| !l.is_empty()).count(), 1);
    }

    /// Avec le WAMP de ce PC : Apache (mod_php 8.x) sert demo.test avec PHP 7.4 en FastCGI. Port 80 libre requis.
    #[test]
    #[ignore]
    fn real_apache_fcgi() {
        let apache = Path::new(r"C:\wamp64\bin\apache\apache2.4.62.1");
        let php = r"C:\wamp64\bin\php\php7.4.33\php.exe";
        let dir = std::env::temp_dir().join("ruche-vhost-real");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("index.php"), "<?php echo PHP_VERSION;").unwrap();
        let projects = [project(dir.to_str().unwrap(), Some("demo.test"), Some(php))];
        let fcgi = fcgi_map(&projects);
        assert_eq!(fcgi.len(), 1);
        let conf = dir.join("ruche.conf");
        fs::write(&conf, apache_conf(&projects, 80, &fcgi)).unwrap();
        let include = format!("Include \"{}\"", ap(&conf));
        let httpd = apache.join(r"bin\httpd.exe");
        let t = Command::new(&httpd).args(["-t", "-c", &include]).current_dir(apache).output().unwrap();
        assert!(t.status.success(), "{}", String::from_utf8_lossy(&t.stderr));
        let mut cgi = Command::new(&fcgi[0].0).arg("-b").arg(format!("127.0.0.1:{}", fcgi[0].1)).env("PHP_FCGI_MAX_REQUESTS", "0").spawn().unwrap();
        let mut web = Command::new(&httpd).args(["-c", &include]).current_dir(apache).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(3));
        let get = |host: &str| {
            let o = Command::new("curl.exe").args(["-s", "-H", &format!("Host: {host}"), "http://127.0.0.1/index.php"]).output().unwrap();
            String::from_utf8_lossy(&o.stdout).to_string()
        };
        let demo = get("demo.test");
        // Apache lance un processus fils : arrêt de tout l'arbre
        let _ = Command::new("taskkill").args(["/F", "/T", "/PID", &web.id().to_string()]).output();
        let _ = web.wait();
        let _ = cgi.kill();
        assert!(demo.starts_with("7.4"), "réponse : {demo}");
    }
}
