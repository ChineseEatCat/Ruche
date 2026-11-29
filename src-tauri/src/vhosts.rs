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

/// Certificat (crt, key) par adresse pour le port 443 ; `None` : pas de HTTPS.
type Tls<'a> = Option<&'a dyn Fn(&str) -> Option<(PathBuf, PathBuf)>>;

fn apache_conf(projects: &[Project], port: u16, fcgi: &[(PathBuf, u16)], tls: Tls) -> String {
    let mut c = String::from("# Généré par Ruche à chaque démarrage d'Apache : ne pas modifier.\n\n");
    let php: Vec<(&Project, u16)> =
        projects.iter().filter_map(|p| php_cgi(p).and_then(|cgi| fcgi.iter().find(|(x, _)| *x == cgi)).map(|(_, port)| (p, *port))).collect();
    let hosts: Vec<&Project> = projects.iter().filter(|p| p.host.as_deref().is_some_and(valid_host)).collect();
    let proxied = hosts.iter().any(|p| p.proxy_port.is_some());
    if !php.is_empty() || proxied {
        c.push_str("<IfModule !proxy_module>\n  LoadModule proxy_module modules/mod_proxy.so\n</IfModule>\n");
    }
    if !php.is_empty() {
        c.push_str("<IfModule !proxy_fcgi_module>\n  LoadModule proxy_fcgi_module modules/mod_proxy_fcgi.so\n</IfModule>\n\n");
    }
    if proxied {
        c.push_str("<IfModule !proxy_http_module>\n  LoadModule proxy_http_module modules/mod_proxy_http.so\n</IfModule>\n\n");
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
    if !hosts.is_empty() {
        // Sans hôte virtuel existant, le premier déclaré devient celui par défaut : on garde localhost tel quel
        c.push_str(&format!("<VirtualHost *:{port}>\n  ServerName localhost\n</VirtualHost>\n\n"));
    }
    let secure: Vec<(&Project, (PathBuf, PathBuf))> = hosts.iter().filter_map(|p| Some((*p, tls?(p.host.as_deref()?)?))).collect();
    if !secure.is_empty() {
        // mod_ssl et le port 443, sauf si le httpd.conf de XAMPP / WAMP les a déjà
        c.push_str("<IfModule !ssl_module>\n  LoadModule ssl_module modules/mod_ssl.so\n  Listen 443\n</IfModule>\n\n");
    }
    for p in hosts {
        let root = ap(&doc_root(p));
        let host = p.host.as_deref().unwrap_or_default();
        let body = match p.proxy_port {
            // Serveur Node : localhost (Vite n'écoute souvent que sur ::1, d'autres sur 127.0.0.1), Host d'origine non transmis (Vite refuse les noms inconnus), websockets du rechargement à chaud
            // relayés (`upgrade=websocket` : Apache 2.4.47 ou plus récent)
            Some(port) => format!(
                "  ServerName {host}\n  <Location \"/\">\n    Require local\n  </Location>\n  ProxyPass \"/\" \"http://localhost:{port}/\" upgrade=websocket\n  ProxyPassReverse \"/\" \"http://localhost:{port}/\"\n"
            ),
            None => format!("  ServerName {host}\n  DocumentRoot \"{root}\"\n  <Directory \"{root}\">\n    Options +Indexes +FollowSymLinks\n    AllowOverride All\n    Require local\n  </Directory>\n"),
        };
        c.push_str(&format!("<VirtualHost *:{port}>\n{body}</VirtualHost>\n\n"));
        if let Some((_, (crt, key))) = secure.iter().find(|(x, _)| std::ptr::eq(*x, p)) {
            c.push_str(&format!(
                "<VirtualHost *:443>\n{body}  SSLEngine on\n  SSLCertificateFile \"{}\"\n  SSLCertificateKeyFile \"{}\"\n</VirtualHost>\n\n",
                ap(crt),
                ap(key)
            ));
        }
    }
    c
}

// ---------- HTTPS : autorité de certification locale, limitée à .test et .local ----------
//
// Ruche crée sa propre autorité (clé dans le dossier de données) avec l'openssl.exe livré avec Apache, l'ajoute
// aux autorités de confiance de l'utilisateur (Windows demande confirmation, pas d'admin), puis signe un
// certificat par adresse. Contrainte de nom : même volée, la clé ne peut pas signer d'autre domaine.

const CA_NAME: &str = "Ruche local CA (.test .local)";
const OPENSSL_CNF: &str = "[req]\ndistinguished_name = dn\nprompt = no\n[dn]\nCN = Ruche\n[ca]\nbasicConstraints = critical, CA:TRUE, pathlen:0\nkeyUsage = critical, keyCertSign, cRLSign\nsubjectKeyIdentifier = hash\nnameConstraints = critical, permitted;DNS:test, permitted;DNS:local\n";

fn certs_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("certs"))
}

/// HTTPS activé : autorité créée et acceptée dans le magasin de Windows (empreinte notée dans `trusted`).
fn https_on(app: &AppHandle) -> bool {
    certs_dir(app).is_ok_and(|d| d.join("ca.crt").is_file() && d.join("ca.key").is_file() && d.join("trusted").is_file())
}

/// `openssl.exe` à côté du `httpd.exe` (XAMPP, WAMP, Laragon le livrent).
fn openssl_for(apache: &Path) -> Option<PathBuf> {
    let exe = apache.with_file_name("openssl.exe");
    exe.is_file().then_some(exe)
}

fn any_openssl(app: &AppHandle) -> Option<PathBuf> {
    let configured = services::load_config(app).ok().into_iter().flat_map(|c| c.services).filter(|s| s.kind == "apache").filter_map(|s| s.binary);
    configured.chain(services::installs("apache").into_iter().map(|i| i.binary)).find_map(|b| openssl_for(Path::new(&b)))
}

fn openssl(exe: &Path, dir: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new(exe);
    // Sa propre conf : celle prévue au moment de la compilation d'openssl.exe n'existe pas sur ce PC
    cmd.args(args).current_dir(dir).env("OPENSSL_CONF", dir.join("openssl.cnf"));
    services::win::no_window(&mut cmd);
    let out = cmd.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("openssl : {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

const EC: [&str; 4] = ["-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1"];

fn create_ca(exe: &Path, dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    fs::write(dir.join("openssl.cnf"), OPENSSL_CNF).map_err(|e| e.to_string())?;
    let subj = format!("/CN={CA_NAME}");
    let mut args = vec!["req", "-x509", "-new", "-nodes", "-config", "openssl.cnf", "-extensions", "ca", "-days", "3650", "-keyout", "ca.key", "-out", "ca.crt", "-subj", &subj];
    args.extend(EC);
    openssl(exe, dir, &args).map(|_| ())
}

/// Certificat de `host` signé par l'autorité (créé une fois, valable 825 jours, refait s'il manque).
fn host_cert(exe: &Path, dir: &Path, host: &str) -> Result<(PathBuf, PathBuf), String> {
    let (crt, key) = (dir.join(format!("{host}.crt")), dir.join(format!("{host}.key")));
    if crt.is_file() && key.is_file() {
        return Ok((crt, key));
    }
    // Nom validé (valid_host) : rien d'interprétable par openssl
    let ext = format!("basicConstraints = CA:FALSE\nkeyUsage = critical, digitalSignature\nextendedKeyUsage = serverAuth\nsubjectAltName = DNS:{host}\n");
    fs::write(dir.join(format!("{host}.ext")), ext).map_err(|e| e.to_string())?;
    let (csr, extf, subj) = (format!("{host}.csr"), format!("{host}.ext"), format!("/CN={host}"));
    let (crt_name, key_name) = (format!("{host}.crt"), format!("{host}.key"));
    let mut req = vec!["req", "-new", "-nodes", "-config", "openssl.cnf", "-keyout", &key_name, "-out", &csr, "-subj", &subj];
    req.extend(EC);
    let signed = openssl(exe, dir, &req).and_then(|_| {
        openssl(exe, dir, &["x509", "-req", "-in", &csr, "-CA", "ca.crt", "-CAkey", "ca.key", "-CAcreateserial", "-days", "825", "-extfile", &extf, "-out", &crt_name])
    });
    let _ = fs::remove_file(dir.join(&csr));
    let _ = fs::remove_file(dir.join(&extf));
    signed.map(|_| (crt, key))
}

fn certutil(args: &[&str]) -> Result<(), String> {
    let exe = PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())).join(r"System32\certutil.exe");
    let mut cmd = Command::new(exe);
    cmd.args(args);
    services::win::no_window(&mut cmd);
    let out = cmd.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stdout).lines().find(|l| !l.trim().is_empty()).unwrap_or("certutil a échoué").trim().to_string());
    }
    Ok(())
}

#[derive(serde::Serialize)]
pub struct HttpsStatus {
    enabled: bool,
    /// openssl.exe trouvé à côté d'Apache.
    available: bool,
}

#[tauri::command(async)]
pub fn https_status(app: AppHandle) -> HttpsStatus {
    HttpsStatus { enabled: https_on(&app), available: any_openssl(&app).is_some() }
}

/// Crée l'autorité locale, la fait accepter par Windows (fenêtre de confirmation), puis redémarre Apache.
#[tauri::command(async)]
pub fn https_enable(app: AppHandle) -> Result<(), String> {
    let exe = any_openssl(&app).ok_or("openssl.exe introuvable à côté d'Apache (XAMPP, WAMP ou Laragon)")?;
    let dir = certs_dir(&app)?;
    if !dir.join("ca.crt").is_file() || !dir.join("ca.key").is_file() {
        create_ca(&exe, &dir)?;
    }
    // Empreinte SHA-1 : pour retirer exactement ce certificat plus tard
    let fp = openssl(&exe, &dir, &["x509", "-noout", "-fingerprint", "-sha1", "-in", "ca.crt"])?;
    let thumb: String = fp.split('=').nth(1).unwrap_or_default().chars().filter(char::is_ascii_hexdigit).collect();
    if thumb.len() != 40 {
        return Err("empreinte du certificat illisible".into());
    }
    let ca = dir.join("ca.crt");
    certutil(&["-user", "-addstore", "Root", &ca.to_string_lossy()]).map_err(|e| format!("certificat refusé : {e}"))?;
    fs::write(dir.join("trusted"), &thumb).map_err(|e| e.to_string())?;
    vhosts_apply(app)
}

/// Retire l'autorité du magasin de Windows, supprime clés et certificats, redémarre Apache (HTTP seul).
#[tauri::command(async)]
pub fn https_disable(app: AppHandle) -> Result<(), String> {
    let dir = certs_dir(&app)?;
    if let Ok(thumb) = fs::read_to_string(dir.join("trusted")) {
        let thumb: String = thumb.chars().filter(char::is_ascii_hexdigit).collect();
        if thumb.len() == 40 {
            certutil(&["-user", "-delstore", "Root", &thumb]).map_err(|e| format!("certificat non retiré : {e}"))?;
        }
    }
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    vhosts_apply(app)
}

/// Avant le démarrage d'Apache par Ruche : écrit la conf, lance les serveurs FastCGI de PHP. Renvoie la conf à inclure.
pub(crate) fn prepare_apache(app: &AppHandle, apache_id: &str, binary: &Path, port: u16) -> Result<PathBuf, String> {
    let projects = crate::projects::load(app)?;
    let fcgi = fcgi_map(&projects);
    for (cgi, fport) in &fcgi {
        if let Err(e) = start_fcgi(app, cgi, *fport) {
            services::log(app, apache_id, format!("PHP FastCGI {} : {e}", version_of(cgi)));
        }
    }
    // HTTPS : seulement si le port 443 est libre (sinon Apache refuserait de démarrer)
    let exe = if https_on(app) { openssl_for(binary) } else { None };
    let exe = match (exe, services::port_owner(443)) {
        (Some(_), Some(owner)) => {
            services::log(app, apache_id, format!("HTTPS désactivé : port 443 déjà utilisé par {} (PID {})", owner.name, owner.pid));
            None
        }
        (exe, _) => exe,
    };
    let dir = certs_dir(app)?;
    let tls = |host: &str| -> Option<(PathBuf, PathBuf)> {
        let exe = exe.as_deref()?;
        host_cert(exe, &dir, host).map_err(|e| services::log(app, apache_id, format!("Certificat {host} : {e}"))).ok()
    };
    let file = app.path().app_data_dir().map_err(|e| e.to_string())?.join(r"apache\ruche.conf");
    fs::create_dir_all(file.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::write(&file, apache_conf(&projects, port, &fcgi, exe.is_some().then_some(&tls as &dyn Fn(&str) -> Option<(PathBuf, PathBuf)>))).map_err(|e| e.to_string())?;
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
        let conf = apache_conf(&[p], 80, &[], None);
        assert!(conf.contains("ServerName demo.test") && conf.contains("ruche-vhost-test/public\"") && conf.contains("ServerName localhost"));
        assert!(!conf.contains("proxy_fcgi"));
        assert_eq!(apache_conf(&[project("C:/x", None, None)], 80, &[], None).lines().filter(|l| !l.is_empty()).count(), 1);
        let mut node = project("C:/app", Some("app.test"), None);
        node.proxy_port = Some(5173);
        let conf = apache_conf(&[node], 80, &[], None);
        assert!(conf.contains("ProxyPass \"/\" \"http://localhost:5173/\" upgrade=websocket") && conf.contains("mod_proxy_http.so") && !conf.contains("DocumentRoot"));
    }

    /// Avec l'openssl et l'Apache de WAMP : autorité, certificat de demo.test vérifié, conf SSL acceptée par httpd -t.
    #[test]
    #[ignore]
    fn real_https_certs() {
        let apache = Path::new(r"C:\wamp64\bin\apache\apache2.4.62.1");
        let exe = openssl_for(&apache.join(r"bin\httpd.exe")).unwrap();
        let dir = std::env::temp_dir().join("ruche-https-test");
        let _ = fs::remove_dir_all(&dir);
        create_ca(&exe, &dir).unwrap();
        let (crt, key) = host_cert(&exe, &dir, "demo.test").unwrap();
        assert!(openssl(&exe, &dir, &["verify", "-CAfile", "ca.crt", "demo.test.crt"]).unwrap().contains("OK"));
        // Contrainte de nom : un certificat pour un autre domaine signé par cette autorité est rejeté
        let (bad, _) = host_cert(&exe, &dir, "exemple.com").unwrap();
        assert!(openssl(&exe, &dir, &["verify", "-CAfile", "ca.crt", &bad.to_string_lossy()]).is_err());
        let site = dir.join("site");
        fs::create_dir_all(&site).unwrap();
        let tls = |_: &str| Some((crt.clone(), key.clone()));
        let conf = dir.join("ruche.conf");
        fs::write(&conf, apache_conf(&[project(site.to_str().unwrap(), Some("demo.test"), None)], 80, &[], Some(&tls))).unwrap();
        let t = Command::new(apache.join(r"bin\httpd.exe")).args(["-t", "-c", &format!("Include \"{}\"", ap(&conf))]).current_dir(apache).output().unwrap();
        assert!(t.status.success(), "{}", String::from_utf8_lossy(&t.stderr));
    }

    /// Avec le WAMP de ce PC et un serveur Vite sur 5173 : app.test renvoie la page de Vite et accepte le websocket
    /// du rechargement à chaud. Port 80 libre requis.
    #[test]
    #[ignore]
    fn real_apache_proxy() {
        let apache = Path::new(r"C:\wamp64\bin\apache\apache2.4.62.1");
        let dir = std::env::temp_dir().join("ruche-vhost-proxy");
        fs::create_dir_all(&dir).unwrap();
        let mut node = project(dir.to_str().unwrap(), Some("app.test"), None);
        node.proxy_port = Some(5173);
        let conf = dir.join("ruche.conf");
        fs::write(&conf, apache_conf(&[node], 80, &[], None)).unwrap();
        let include = format!("Include \"{}\"", ap(&conf));
        let httpd = apache.join(r"bin\httpd.exe");
        let mut web = Command::new(&httpd).args(["-c", &include]).current_dir(apache).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(3));
        let curl = |args: &[&str]| {
            let o = Command::new("curl.exe").args(["-s", "-i", "--max-time", "3", "-H", "Host: app.test"]).args(args).arg("http://127.0.0.1/").output().unwrap();
            String::from_utf8_lossy(&o.stdout).to_string()
        };
        let page = curl(&[]);
        let ws = curl(&[
            "--http1.1", "-N", "-H", "Connection: Upgrade", "-H", "Upgrade: websocket", "-H", "Sec-WebSocket-Version: 13",
            "-H", "Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==", "-H", "Sec-WebSocket-Protocol: vite-hmr",
        ]);
        let _ = Command::new("taskkill").args(["/F", "/T", "/PID", &web.id().to_string()]).output();
        let _ = web.wait();
        assert!(page.starts_with("HTTP/1.1 200") && page.contains("/@vite/client"), "page : {page}");
        assert!(ws.starts_with("HTTP/1.1 101"), "websocket : {ws}");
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
        fs::write(&conf, apache_conf(&projects, 80, &fcgi, None)).unwrap();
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
