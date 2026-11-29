//! JDK installés (dossiers des distributions courantes et ceux téléchargés par IntelliJ dans `~/.jdks`)
//! et version de Java demandée par un projet Maven / Gradle.

use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Jdk {
    /// `17.0.12`, `1.8.0_411`…
    pub version: String,
    /// Dossier du JDK (JAVA_HOME).
    pub home: String,
}

/// Version majeure : `1.8.0_411` → 8, `17.0.12` → 17.
pub(crate) fn major(v: &str) -> Option<u32> {
    let mut parts = v.trim().trim_matches(['"', '\'']).split(['.', '_', '-', '+']);
    match parts.next()?.parse().ok()? {
        1 => parts.next()?.parse().ok(),
        n => Some(n),
    }
}

fn jdk_at(home: &Path) -> Option<Jdk> {
    // javac requis : un JRE seul ne compile pas (Maven, Gradle)
    if !home.join("bin/javac.exe").is_file() {
        return None;
    }
    let release = fs::read_to_string(home.join("release")).ok()?;
    let version = release.lines().find_map(|l| l.strip_prefix("JAVA_VERSION="))?.trim_matches('"').to_string();
    Some(Jdk { version, home: home.to_string_lossy().into_owned() })
}

/// JDK installés, du plus récent au plus ancien.
pub fn installs() -> Vec<Jdk> {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let mut roots: Vec<PathBuf> = Vec::new();
    for pf in [env("ProgramFiles"), env("ProgramFiles(x86)")].into_iter().flatten() {
        for vendor in ["Java", "Eclipse Adoptium", "Microsoft", "Zulu", "Amazon Corretto", "BellSoft", "OpenJDK", "Semeru", "RedHat"] {
            roots.push(pf.join(vendor));
        }
    }
    roots.extend(env("USERPROFILE").map(|h| h.join(".jdks")));
    let mut out: Vec<Jdk> = roots.iter().flat_map(|r| fs::read_dir(r).into_iter().flatten().flatten()).filter_map(|e| jdk_at(&e.path())).collect();
    out.extend(env("JAVA_HOME").and_then(|h| jdk_at(&h)));
    out.sort_by(|a, b| b.version.cmp(&a.version));
    out.dedup_by(|a, b| a.home.eq_ignore_ascii_case(&b.home));
    out.sort_by_key(|j| std::cmp::Reverse(major(&j.version)));
    out
}

/// Version majeure demandée par le projet : `<java.version>` / `maven.compiler.*` du pom.xml,
/// `JavaLanguageVersion.of(17)`, `JavaVersion.VERSION_17` ou `sourceCompatibility = '17'` de Gradle.
pub fn project_spec(dir: &Path) -> Option<u32> {
    let pom = fs::read_to_string(dir.join("pom.xml")).unwrap_or_default();
    for tag in ["java.version", "maven.compiler.release", "maven.compiler.source", "release"] {
        if let Some(v) = pom.split(&format!("<{tag}>")).nth(1).and_then(|r| r.split('<').next()).and_then(major) {
            return Some(v);
        }
    }
    let gradle = fs::read_to_string(dir.join("build.gradle")).unwrap_or_default() + &fs::read_to_string(dir.join("build.gradle.kts")).unwrap_or_default();
    let after = |key: &str| gradle.split(key).nth(1).map(|r| r.trim_start_matches([' ', '=', '(', '\'', '"']).chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<String>());
    ["JavaLanguageVersion.of", "JavaVersion.VERSION_", "sourceCompatibility"].iter().find_map(|k| after(k).as_deref().and_then(major))
}

/// JDK du projet : celui choisi s'il existe encore, sinon le plus récent de la version demandée ; aucun = JAVA_HOME du système.
pub fn resolve(dir: &Path, chosen: Option<&str>) -> Option<Jdk> {
    if let Some(j) = chosen.and_then(|h| jdk_at(Path::new(h))) {
        return Some(j);
    }
    let want = project_spec(dir)?;
    installs().into_iter().find(|j| major(&j.version) == Some(want))
}

#[tauri::command(async)]
pub fn java_installs() -> Vec<Jdk> {
    installs()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_versions() {
        assert_eq!(major("1.8.0_411"), Some(8));
        assert_eq!(major("17.0.12"), Some(17));
        assert_eq!(major("21"), Some(21));
        let dir = std::env::temp_dir().join("ruche-java-spec");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("pom.xml"), "<properties>\n<java.version>17</java.version>\n</properties>").unwrap();
        assert_eq!(project_spec(&dir), Some(17));
        fs::remove_file(dir.join("pom.xml")).unwrap();
        fs::write(dir.join("build.gradle"), "java {\n  toolchain {\n    languageVersion = JavaLanguageVersion.of(21)\n  }\n}").unwrap();
        assert_eq!(project_spec(&dir), Some(21));
        fs::write(dir.join("build.gradle"), "sourceCompatibility = '1.8'").unwrap();
        assert_eq!(project_spec(&dir), Some(8));
        let _ = fs::remove_dir_all(&dir);
    }
}
