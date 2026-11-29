//! Routes du projet : `debug:router --format=json` (Symfony) ou `route:list --json` (Laravel), lancés avec le
//! PHP du projet. Contrôleur résolu en fichier et ligne (autoload PSR-4 de `composer.json`) pour l'ouvrir dans l'éditeur.

use std::fs;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

use serde::Serialize;
use serde_json::Value;
use tauri::AppHandle;

use crate::services::win::CREATE_NO_WINDOW;
use crate::{projects, setup};

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Route {
    /// `GET`, `POST|PUT`, ou vide (toutes).
    pub(crate) method: String,
    pub(crate) path: String,
    pub(crate) name: Option<String>,
    pub(crate) controller: Option<String>,
    /// Fichier relatif au projet (`src/Controller/HomeController.php`) et ligne, si trouvés.
    pub(crate) file: Option<String>,
    pub(crate) line: Option<u32>,
}

/// Routes du projet Symfony / Laravel (console du framework), Spring Boot / Node.js (code), sans les routes internes (profiler, `_error`…).
#[tauri::command(async)]
pub fn project_routes(app: AppHandle, id: String) -> Result<Vec<Route>, String> {
    let p = projects::find(&app, &id)?;
    let dir = Path::new(&p.path);
    // Spring Boot, Node.js : lues dans le code, les deux langages (back Java et front Node, ou l'inverse)
    if p.kind == "java" || p.kind == "node" {
        let mut routes = crate::routes_src::source_routes(dir, "java");
        routes.extend(crate::routes_src::source_routes(dir, "node"));
        return Ok(routes);
    }
    let laravel = dir.join("artisan").is_file();
    let args: &[&str] = if laravel {
        &["artisan", "route:list", "--json"]
    } else if dir.join("bin/console").is_file() {
        &["bin/console", "debug:router", "--format=json"]
    } else {
        return Err("ni artisan ni bin/console".into());
    };
    let php = setup::php_exe(&app, Some(&p)).ok_or("PHP introuvable : ajoute-le dans Services")?;
    let mut cmd = Command::new(php);
    cmd.args(args).current_dir(dir).creation_flags(CREATE_NO_WINDOW).stdin(Stdio::null()).env("NO_COLOR", "1");
    if let Some(path) = projects::tools_path(&p) {
        cmd.env("PATH", path);
    }
    let out = cmd.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("liste des routes : {}", setup::last_lines(&[out.stderr, out.stdout].concat(), 3)));
    }
    let json: Value = serde_json::from_slice(&out.stdout).map_err(|_| "réponse inattendue de la console".to_string())?;
    let psr4 = psr4(dir);
    let mut routes = if laravel { laravel_routes(&json) } else { symfony_routes(&json) };
    for r in routes.iter_mut().filter(|r| r.file.is_none()) {
        if let Some((file, line)) = r.controller.as_deref().and_then(|c| locate(dir, &psr4, c)) {
            r.file = Some(file);
            r.line = line;
        }
    }
    Ok(routes)
}

fn symfony_routes(json: &Value) -> Vec<Route> {
    let Some(map) = json.as_object() else { return Vec::new() };
    map.iter()
        .filter(|(name, _)| !name.starts_with('_'))
        .map(|(name, r)| Route {
            method: r["method"].as_str().filter(|m| *m != "ANY").unwrap_or("").to_string(),
            path: r["path"].as_str().unwrap_or("").to_string(),
            name: Some(name.clone()),
            controller: r["defaults"]["_controller"].as_str().map(String::from),
            file: None,
            line: None,
        })
        .collect()
}

fn laravel_routes(json: &Value) -> Vec<Route> {
    json.as_array()
        .into_iter()
        .flatten()
        .filter(|r| !r["path"].as_str().is_some_and(|f| f.starts_with("vendor/")))
        .map(|r| {
            let uri = r["uri"].as_str().unwrap_or("");
            // `routes/web.php:5` (Laravel 11+) : fichier de la closure ou du contrôleur
            let (file, line) = match r["path"].as_str().and_then(|f| f.rsplit_once(':')) {
                Some((f, l)) => (Some(f.to_string()), l.parse().ok()),
                None => (None, None),
            };
            Route {
                method: r["method"].as_str().unwrap_or("").trim_end_matches("|HEAD").to_string(),
                path: if uri.starts_with('/') { uri.to_string() } else { format!("/{uri}") },
                name: r["name"].as_str().map(String::from),
                controller: r["action"].as_str().filter(|a| *a != "Closure").map(String::from),
                file,
                line,
            }
        })
        .collect()
}

/// Autoload PSR-4 de `composer.json` : (préfixe d'espace de noms, dossier).
fn psr4(dir: &Path) -> Vec<(String, String)> {
    let json: Value = fs::read_to_string(dir.join("composer.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    json["autoload"]["psr-4"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(ns, d)| Some((ns.clone(), d.as_str().or_else(|| d.get(0)?.as_str())?.to_string())))
        .collect()
}

/// `App\Controller\HomeController::index` ou `…@index` (Laravel) → fichier relatif et ligne de la méthode.
fn locate(dir: &Path, psr4: &[(String, String)], controller: &str) -> Option<(String, Option<u32>)> {
    let (class, method) = controller.split_once("::").or_else(|| controller.split_once('@')).unwrap_or((controller, "__invoke"));
    let (ns, base) = psr4.iter().filter(|(ns, _)| class.starts_with(ns.as_str())).max_by_key(|(ns, _)| ns.len())?;
    let rel = format!("{}/{}.php", base.trim_end_matches('/'), class[ns.len()..].replace('\\', "/"));
    let text = fs::read_to_string(dir.join(&rel)).ok()?;
    let line = text.lines().position(|l| l.split("function").nth(1).is_some_and(|r| r.trim_start().strip_prefix(method).is_some_and(|r| r.trim_start().starts_with('('))));
    Some((rel, line.map(|i| i as u32 + 1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_routes() {
        let sf: Value = serde_json::from_str(r#"{"_wdt":{"path":"/_wdt/{token}","method":"ANY","defaults":{"_controller":"web_profiler.controller.profiler::toolbarAction"}},
            "app_home":{"path":"/","method":"GET|POST","defaults":{"_controller":"App\\Controller\\HomeController::index"}}}"#).unwrap();
        assert_eq!(symfony_routes(&sf), [Route { method: "GET|POST".into(), path: "/".into(), name: Some("app_home".into()), controller: Some(r"App\Controller\HomeController::index".into()), file: None, line: None }]);
        let lv: Value = serde_json::from_str(r#"[{"method":"GET|HEAD","uri":"posts/{post}","name":"posts.show","action":"App\\Http\\Controllers\\PostController@show","path":"app/Http/Controllers/PostController.php:12"},
            {"method":"PUT","uri":"storage/{path}","name":null,"action":"Closure","path":"vendor/laravel/framework/x.php:1"}]"#).unwrap();
        let r = laravel_routes(&lv);
        assert_eq!((r.len(), r[0].method.as_str(), r[0].path.as_str(), r[0].line), (1, "GET", "/posts/{post}", Some(12)));
    }

    #[test]
    fn locate_method() {
        let dir = std::env::temp_dir().join("ruche-routes-test");
        fs::create_dir_all(dir.join("src/Controller")).unwrap();
        fs::write(dir.join("src/Controller/HomeController.php"), "<?php\nclass HomeController {\n    public function indexAll() {}\n    public function index(): Response {}\n    public function __invoke() {}\n}\n").unwrap();
        let psr4 = [("App\\".to_string(), "src/".to_string())];
        assert_eq!(locate(&dir, &psr4, r"App\Controller\HomeController::index"), Some(("src/Controller/HomeController.php".into(), Some(4))));
        assert_eq!(locate(&dir, &psr4, r"App\Controller\HomeController"), Some(("src/Controller/HomeController.php".into(), Some(5))));
        assert_eq!(locate(&dir, &psr4, r"Other\X::y"), None);
    }
}
