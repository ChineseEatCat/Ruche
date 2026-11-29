//! Tests du projet : PHPUnit (journal TeamCity) ou Vitest (rapport JSON), lancés dans le dossier du projet avec
//! son PHP / son Node.js. Résultats par test avec le fichier et la ligne de l'échec, pour l'ouvrir dans l'éditeur.

use std::collections::HashMap;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

use serde::Serialize;
use serde_json::Value;
use tauri::AppHandle;

use crate::services::win::CREATE_NO_WINDOW;
use crate::{projects, setup};

#[derive(Serialize, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct TestCase {
    /// Fichier du test, chemin absolu.
    file: String,
    /// Classe (PHPUnit) ou blocs `describe` (Vitest).
    suite: String,
    name: String,
    /// Identifiant passé au filtre pour relancer ce test.
    id: String,
    /// `passed`, `failed` ou `skipped`.
    status: String,
    message: String,
    line: Option<u32>,
    ms: u64,
}

const PHPUNIT: &str = "vendor/phpunit/phpunit/phpunit";
const VITEST: &str = "node_modules/vitest/vitest.mjs";

/// Lanceurs de tests installés dans le projet, puis dans ses sous-dossiers (front, back) : `client/vitest`.
#[tauri::command(async)]
pub fn project_test_runners(app: AppHandle, id: String) -> Result<Vec<String>, String> {
    let root = projects::find(&app, &id)?.path;
    let root = Path::new(&root);
    let found = |dir: &Path| [("phpunit", PHPUNIT), ("vitest", VITEST)].into_iter().filter(|(_, f)| dir.join(f).is_file()).map(|(r, _)| r.to_string()).collect::<Vec<_>>();
    let mut out = found(root);
    for sub in projects::sub_dirs(root) {
        out.extend(found(&root.join(&sub)).into_iter().map(|r| format!("{sub}/{r}")));
    }
    Ok(out)
}

/// Lance les tests (tous, ou seulement `only` : couples fichier / identifiant d'une liste précédente).
#[tauri::command(async)]
pub fn project_tests(app: AppHandle, id: String, runner: String, only: Vec<(String, String)>) -> Result<Vec<TestCase>, String> {
    let p = projects::find(&app, &id)?;
    // `client/vitest` : tests d'un sous-dossier du projet
    if runner.split_once('/').is_some_and(|(sub, _)| !projects::sub_dirs(Path::new(&p.path)).iter().any(|d| d == sub)) {
        return Err("dossier inconnu".into());
    }
    let (dir, runner) = projects::script_dir(Path::new(&p.path), &runner);
    let dir = dir.as_path();
    let report = std::env::temp_dir().join(format!("ruche-tests-{}-{}.txt", std::process::id(), id.replace(|c: char| !c.is_ascii_alphanumeric(), "")));
    let _ = fs::remove_file(&report);
    let mut cmd = match runner.as_str() {
        "phpunit" => {
            let mut c = Command::new(setup::php_exe(&app, Some(&p)).ok_or("PHP introuvable : ajoute-le dans Services")?);
            c.arg(PHPUNIT).arg("--log-teamcity").arg(&report);
            if !only.is_empty() {
                c.arg("--filter").arg(phpunit_filter(only.iter().map(|(_, i)| i.as_str())));
            }
            c
        }
        "vitest" => {
            let mut c = Command::new("node");
            c.args([VITEST, "run", "--reporter=json", "--outputFile"]).arg(&report);
            if !only.is_empty() {
                c.arg("-t").arg(format!("^(?:{})$", only.iter().map(|(_, i)| regex_escape(i)).collect::<Vec<_>>().join("|")));
                let mut files: Vec<&str> = only.iter().map(|(f, _)| f.as_str()).collect();
                files.sort();
                files.dedup();
                // Filtre de fichier de Vitest : chemin relatif au projet, en `/`
                let base = dir.to_string_lossy();
                c.arg("--").args(files.iter().map(|f| f.strip_prefix(base.as_ref()).unwrap_or(f).trim_start_matches(['\\', '/']).replace('\\', "/")));
            }
            c
        }
        _ => return Err("lanceur inconnu".into()),
    };
    cmd.current_dir(dir).creation_flags(CREATE_NO_WINDOW).stdin(Stdio::null()).env("NO_COLOR", "1");
    if let Some(path) = projects::tools_path(&p) {
        cmd.env("PATH", path);
    }
    let out = cmd.output().map_err(|e| e.to_string())?;
    let text = fs::read_to_string(&report).unwrap_or_default();
    let _ = fs::remove_file(&report);
    let cases = if runner == "phpunit" { teamcity(&text) } else { vitest(&text) };
    if cases.is_empty() && !out.status.success() {
        return Err(setup::last_lines(&[out.stderr, out.stdout].concat(), 6));
    }
    Ok(cases)
}

/// `--filter` de PHPUnit : `Classe::méthode` exacts, jeux de données compris.
fn phpunit_filter<'a>(ids: impl Iterator<Item = &'a str>) -> String {
    let mut names: Vec<String> = ids.map(|i| regex_escape(i.split(" with data set").next().unwrap_or(i))).collect();
    names.dedup();
    format!("/(?:{})(?: with data set .*)?$/", names.join("|"))
}

fn regex_escape(s: &str) -> String {
    s.chars().fold(String::new(), |mut o, c| {
        if "\\^$.|?*+()[]{}/".contains(c) {
            o.push('\\');
        }
        o.push(c);
        o
    })
}

/// Ligne de `file` citée dans un message d'erreur (`…\FooTest.php:23`, `…/a.test.ts:5:17`).
fn line_in(text: &str, file: &str) -> Option<u32> {
    let base = file.rsplit(['\\', '/']).next()?;
    text.match_indices(base).find_map(|(i, _)| {
        let rest = text[i + base.len()..].strip_prefix(':')?;
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        digits.parse().ok()
    })
}

/// Message TeamCity : `##teamcity[nom clé='valeur' …]`, valeurs échappées par `|`.
fn teamcity_message(line: &str) -> Option<(&str, HashMap<&str, String>)> {
    let body = line.trim().strip_prefix("##teamcity[")?.strip_suffix(']')?;
    let (name, mut rest) = body.split_once(' ').unwrap_or((body, ""));
    let mut attrs = HashMap::new();
    while let Some((k, v)) = rest.split_once("='") {
        let (mut value, mut chars, mut end) = (String::new(), v.char_indices(), v.len());
        while let Some((i, c)) = chars.next() {
            match c {
                '\'' => {
                    end = i + 1;
                    break;
                }
                '|' => match chars.next().map(|(_, c)| c) {
                    Some('n') => value.push('\n'),
                    Some('r') => value.push('\r'),
                    Some(c) => value.push(c),
                    None => {}
                },
                c => value.push(c),
            }
        }
        attrs.insert(k.trim(), value);
        rest = &v[end..];
    }
    Some((name, attrs))
}

/// Journal `--log-teamcity` de PHPUnit.
fn teamcity(text: &str) -> Vec<TestCase> {
    let mut cases: Vec<TestCase> = Vec::new();
    let mut sources: HashMap<String, String> = HashMap::new();
    for (event, a) in text.lines().filter_map(teamcity_message) {
        let get = |k: &str| a.get(k).cloned().unwrap_or_default();
        match event {
            "testStarted" => {
                // php_qn://C:\app\tests\Unit\FooTest.php::\Tests\Unit\FooTest::test_x
                let hint = get("locationHint");
                let (file, id) = hint.strip_prefix("php_qn://").and_then(|h| h.split_once("::")).unwrap_or(("", ""));
                let id = id.trim_start_matches('\\').to_string();
                let (suite, method) = id.rsplit_once("::").unwrap_or(("", &id));
                let method = method.split(" with data set").next().unwrap_or(method);
                let src = sources.entry(file.to_string()).or_insert_with(|| fs::read_to_string(file).unwrap_or_default());
                let line = src.lines().position(|l| l.contains(&format!("function {method}("))).map(|i| i as u32 + 1);
                cases.push(TestCase { file: file.into(), suite: suite.into(), name: get("name"), id, status: "passed".into(), line, ..Default::default() });
            }
            "testFailed" | "testIgnored" => {
                let Some(c) = cases.iter_mut().rev().find(|c| c.name == get("name")) else { continue };
                let details = get("details");
                c.status = if event == "testFailed" { "failed" } else { "skipped" }.into();
                c.message = format!("{}\n{}", get("message"), details.trim()).trim().to_string();
                if let Some(l) = line_in(&details, &c.file) {
                    c.line = Some(l);
                }
            }
            "testFinished" => {
                if let Some(c) = cases.iter_mut().rev().find(|c| c.name == get("name")) {
                    c.ms = get("duration").parse().unwrap_or(0);
                }
            }
            _ => {}
        }
    }
    cases
}

/// Rapport `--reporter=json` de Vitest (format de Jest).
fn vitest(text: &str) -> Vec<TestCase> {
    let Ok(json) = serde_json::from_str::<Value>(text) else { return Vec::new() };
    let mut cases = Vec::new();
    for file in json["testResults"].as_array().into_iter().flatten() {
        let path = file["name"].as_str().unwrap_or_default().replace('/', "\\");
        let tests = file["assertionResults"].as_array().cloned().unwrap_or_default();
        // Fichier qui ne se charge pas (erreur de syntaxe, import introuvable) : aucun test, un message
        if tests.is_empty() && file["status"] == "failed" {
            let message = file["message"].as_str().unwrap_or_default().to_string();
            cases.push(TestCase { line: line_in(&message, &path), file: path, name: "(chargement du fichier)".into(), status: "failed".into(), message, ..Default::default() });
            continue;
        }
        for t in tests {
            let message = t["failureMessages"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join("\n");
            let status = match t["status"].as_str() {
                Some("passed") => "passed",
                Some("failed") => "failed",
                _ => "skipped",
            };
            let line = t["location"]["line"].as_u64().map(|l| l as u32).or_else(|| line_in(&message, &path));
            cases.push(TestCase {
                suite: t["ancestorTitles"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join(" › "),
                name: t["title"].as_str().unwrap_or_default().into(),
                id: t["fullName"].as_str().unwrap_or_default().into(),
                status: status.into(),
                ms: t["duration"].as_f64().unwrap_or(0.0).round() as u64,
                line,
                message,
                file: path.clone(),
            });
        }
    }
    cases
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phpunit_log() {
        let log = "##teamcity[testSuiteStarted name='Tests\\Unit\\FooTest' flowId='1']\n\
            ##teamcity[testStarted name='test_ok' locationHint='php_qn://C:\\app\\tests\\FooTest.php::\\Tests\\Unit\\FooTest::test_ok' flowId='1']\n\
            ##teamcity[testFinished name='test_ok' duration='4' flowId='1']\n\
            ##teamcity[testStarted name='test_ko with data set #0' locationHint='php_qn://C:\\app\\tests\\FooTest.php::\\Tests\\Unit\\FooTest::test_ko with data set #0' flowId='1']\n\
            ##teamcity[testFailed name='test_ko with data set #0' message='Failed asserting that |'a|' is |'b|'.' details=' C:\\app\\tests\\FooTest.php:23|n' flowId='1']\n\
            ##teamcity[testFinished name='test_ko with data set #0' duration='2' flowId='1']\n";
        let cases = teamcity(log);
        assert_eq!(cases.len(), 2);
        assert_eq!((cases[0].status.as_str(), cases[0].ms, cases[0].suite.as_str()), ("passed", 4, "Tests\\Unit\\FooTest"));
        let ko = &cases[1];
        assert_eq!((ko.status.as_str(), ko.line, ko.id.as_str()), ("failed", Some(23), "Tests\\Unit\\FooTest::test_ko with data set #0"));
        assert!(ko.message.starts_with("Failed asserting that 'a' is 'b'."));
        assert_eq!(phpunit_filter([ko.id.as_str(), "A::b"].into_iter()), "/(?:Tests\\\\Unit\\\\FooTest::test_ko|A::b)(?: with data set .*)?$/");
    }

    #[test]
    fn vitest_report() {
        let report = r#"{"testResults":[
            {"name":"C:/app/src/a.test.ts","status":"failed","assertionResults":[
                {"ancestorTitles":["sum"],"title":"adds","fullName":"sum adds","status":"passed","duration":1.4,"failureMessages":[]},
                {"ancestorTitles":["sum"],"title":"fails","fullName":"sum fails","status":"failed","duration":3,
                 "failureMessages":["AssertionError: expected 3 to be 4\n    at C:/app/node_modules/x.js:1:1\n    at C:/app/src/a.test.ts:9:17"]}]},
            {"name":"C:/app/src/b.test.ts","status":"failed","message":"SyntaxError at C:/app/src/b.test.ts:2:5","assertionResults":[]}]}"#;
        let cases = vitest(report);
        assert_eq!(cases.len(), 3);
        assert_eq!((cases[0].status.as_str(), cases[0].ms, cases[0].suite.as_str()), ("passed", 1, "sum"));
        assert_eq!((cases[1].status.as_str(), cases[1].line, cases[1].id.as_str(), cases[1].file.as_str()), ("failed", Some(9), "sum fails", "C:\\app\\src\\a.test.ts"));
        assert_eq!((cases[2].status.as_str(), cases[2].line), ("failed", Some(2)));
    }
}
