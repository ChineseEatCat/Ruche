//! Routes lues dans le code, sans lancer le projet : Spring Boot (`@GetMapping`…), NestJS (`@Get()`…),
//! Express / Fastify / Hono (`router.get('/…')`), Next.js (dossiers `app/` et `pages/`).
//! Préfixes de montage Express suivis (`app.use('/api', require('./routes'))`) ; ceux calculés à l'exécution, non.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use crate::projects;
use crate::routes::Route;

const MAX_SIZE: u64 = 512 * 1024;
const VERBS: [&str; 5] = ["GET", "POST", "PUT", "DELETE", "PATCH"];

pub(crate) fn source_routes(dir: &Path, kind: &str) -> Vec<Route> {
    let next = fs::read_to_string(dir.join("package.json")).unwrap_or_default().contains("\"next\"");
    let mut files: Vec<(String, String)> = Vec::new();
    for rel in projects::deliverable_files(dir) {
        let ext = rel.rsplit('.').next().unwrap_or("");
        let wanted = if kind == "java" { matches!(ext, "java" | "kt") } else { matches!(ext, "js" | "ts" | "mjs" | "cjs" | "jsx" | "tsx") };
        let test = rel.contains(".test.") || rel.contains(".spec.") || rel.split('/').any(|d| matches!(d, "test" | "tests" | "__tests__" | "node_modules"));
        if !wanted || test || fs::metadata(dir.join(&rel)).map_or(true, |m| m.len() > MAX_SIZE) {
            continue;
        }
        if let Ok(text) = fs::read_to_string(dir.join(&rel)) {
            files.push((rel, text));
        }
    }
    let mounts = if kind == "java" { HashMap::new() } else { mounts(&files) };
    let mut out = Vec::new();
    for (rel, text) in &files {
        if kind == "java" || text.contains("@Controller(") {
            out.extend(annotated(rel, text));
        } else {
            let prefix = full_prefix(&mounts, rel, 0);
            out.extend(express(rel, text).into_iter().map(|mut r| {
                r.path = join(&prefix, &r.path);
                r
            }));
        }
        if next {
            out.extend(next_route(rel, text));
        }
    }
    out
}

/// Préfixe complet d'un fichier de routes monté (`app.use('/api', index)` puis `router.use('/users', users)`).
fn full_prefix(mounts: &HashMap<String, (String, String)>, rel: &str, depth: u8) -> String {
    match mounts.get(rel) {
        Some((parent, prefix)) if depth < 8 => join(&full_prefix(mounts, parent, depth + 1), prefix),
        _ => String::new(),
    }
}

/// Fichiers de routeur montés : fichier → (fichier qui le monte, préfixe). `X.use('/p', …, routeur)` avec
/// `routeur` venu de `require('./…')` ou d'un `import`, ou `require('./…')` directement en argument.
fn mounts(files: &[(String, String)]) -> HashMap<String, (String, String)> {
    let known: HashSet<&str> = files.iter().map(|(r, _)| r.as_str()).collect();
    let mut out = HashMap::new();
    for (rel, text) in files {
        let imports = imports(text);
        for l in text.lines() {
            for (at, _) in l.match_indices(".use(") {
                let rest = l[at + 5..].trim_start();
                let Some(q) = rest.chars().next().filter(|c| matches!(c, '"' | '\'' | '`')) else { continue };
                let prefix: String = rest[1..].chars().take_while(|c| *c != q).collect();
                let Some(args) = rest.get(prefix.len() + 2..).and_then(|a| a.trim_start().strip_prefix(',')) else { continue };
                if !prefix.starts_with('/') {
                    continue;
                }
                // Dernier argument : le routeur (les précédents sont des middlewares)
                let last = args.rsplit(',').next().unwrap_or(args).trim().trim_end_matches([';', ')']).trim();
                let spec = match last.strip_prefix("require(") {
                    Some(r) => quoted(r).into_iter().next(),
                    None => imports.iter().find(|(name, _)| name == last).map(|(_, spec)| spec.clone()),
                };
                if let Some(target) = spec.and_then(|s| resolve(rel, &s, &known)) {
                    out.entry(target).or_insert((rel.clone(), prefix));
                }
            }
        }
    }
    out
}

/// `const x = require('…')`, `import x from '…'`, `import { a, b as x } from '…'` : (nom, module).
fn imports(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for l in text.lines().map(str::trim) {
        if let Some((left, right)) = l.split_once("require(") {
            let name = left.trim_end().trim_end_matches('=').trim_end().rsplit(' ').next().unwrap_or("");
            if let Some(spec) = quoted(right).into_iter().next() {
                out.push((name.to_string(), spec));
            }
        } else if let Some(rest) = l.strip_prefix("import ") {
            let Some((names, from)) = rest.rsplit_once(" from ") else { continue };
            let Some(spec) = quoted(from).into_iter().next() else { continue };
            for n in names.split(|c| matches!(c, ',' | '{' | '}')).map(str::trim).filter(|n| !n.is_empty()) {
                let n = n.rsplit(" as ").next().unwrap_or(n).trim();
                out.push((n.to_string(), spec.clone()));
            }
        }
    }
    out
}

/// Module relatif (`./routes/auth`, `../x.js`) → fichier du projet, en essayant les extensions et `index`.
fn resolve(from: &str, spec: &str, known: &HashSet<&str>) -> Option<String> {
    if !spec.starts_with('.') {
        return None;
    }
    let mut parts: Vec<&str> = from.split('/').collect();
    parts.pop();
    for seg in spec.split('/') {
        match seg {
            "." | "" => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    let base = parts.join("/");
    // Les imports TypeScript écrivent `.js` pour un fichier `.ts`
    let stem = ["js", "mjs", "cjs", "ts"].iter().find_map(|x| base.strip_suffix(&format!(".{x}"))).unwrap_or(&base).to_string();
    [base.clone()]
        .into_iter()
        .chain(["js", "ts", "mjs", "cjs"].iter().map(|x| format!("{stem}.{x}")))
        .chain(["js", "ts"].iter().map(|x| format!("{base}/index.{x}")))
        .find(|c| known.contains(c.as_str()))
}

fn route(method: &str, path: String, controller: Option<String>, rel: &str, line: usize) -> Route {
    Route { method: method.into(), path, name: None, controller, file: Some(rel.into()), line: Some(line as u32) }
}

/// `/api` + `users/:id` → `/api/users/{id}`.
fn join(prefix: &str, path: &str) -> String {
    let joined = format!("/{}/{}", prefix.trim_matches('/'), path.trim_matches('/'));
    let parts: Vec<String> = joined.split('/').filter(|s| !s.is_empty()).map(|s| s.strip_prefix(':').map_or(s.to_string(), |p| format!("{{{p}}}"))).collect();
    format!("/{}", parts.join("/"))
}

/// Chaînes entre guillemets (`"`, `'`, `` ` ``).
fn quoted(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if matches!(c, '"' | '\'' | '`') {
            out.push(chars.by_ref().take_while(|x| *x != c).collect());
        }
    }
    out
}

/// Chemins d'une annotation : `("/a")`, `({"/a", "/b"})`, `(value = "/a", produces = "…")`, `(':id')`, ou aucun.
fn paths(args: &str) -> Vec<String> {
    let key = ["path", "value"].iter().find_map(|k| {
        let i = args.find(k)?;
        let rest = args[i + k.len()..].trim_start();
        (args[..i].chars().last().is_none_or(|c| !c.is_alphanumeric()) && rest.starts_with('=')).then(|| &rest[1..])
    });
    let seg = key.unwrap_or(args);
    // Jusqu'à la clé suivante : `produces = "application/json"` n'est pas un chemin
    let (mut quote, mut comma, mut end) = (None, 0, seg.len());
    for (i, c) in seg.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'' | '`') => quote = Some(c),
            (None, ',') => comma = i,
            (None, '=') => {
                end = comma;
                break;
            }
            _ => {}
        }
    }
    let found = quoted(&seg[..end]);
    if found.is_empty() { vec![String::new()] } else { found }
}

/// `@Nom(args…` en début de ligne : (nom, args sans la parenthèse fermante).
fn annotation<'a>(t: &'a str, names: &[&str]) -> Option<(&'a str, &'a str)> {
    let rest = t.strip_prefix('@')?;
    let n = rest.find(|c: char| !c.is_alphanumeric()).unwrap_or(rest.len());
    let (name, after) = rest.split_at(n);
    if !names.contains(&name) {
        return None;
    }
    let args = after.strip_prefix('(').map_or("", |a| a.rfind(')').map_or(a, |j| &a[..j]));
    Some((name, args))
}

fn class_name(t: &str) -> Option<String> {
    if t.starts_with("//") || t.starts_with('*') {
        return None;
    }
    let mut words = t.split_whitespace();
    words.find(|w| *w == "class")?;
    let name: String = words.next()?.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
    (!name.is_empty()).then_some(name)
}

/// Nom de la fonction déclarée sur la ligne : `public X list(`, `fun list(`, `async findAll(`.
fn func_name(t: &str) -> Option<String> {
    let before = t[..t.find('(')?].trim_end();
    let name: String = before.chars().rev().take_while(|c| c.is_alphanumeric() || *c == '_').collect::<Vec<_>>().into_iter().rev().collect();
    (!name.is_empty()).then_some(name)
}

/// Spring Boot (Java, Kotlin) et NestJS : préfixe de la classe puis annotation de chaque méthode.
fn annotated(rel: &str, text: &str) -> Vec<Route> {
    const METHODS: [&str; 12] = ["GetMapping", "PostMapping", "PutMapping", "DeleteMapping", "PatchMapping", "RequestMapping", "Get", "Post", "Put", "Delete", "Patch", "All"];
    let lines: Vec<&str> = text.lines().collect();
    let (mut prefix, mut class, mut out) = (String::new(), None::<String>, Vec::new());
    for (i, l) in lines.iter().enumerate() {
        let t = l.trim();
        let Some(class) = &class else {
            if let Some((_, args)) = annotation(t, &["RequestMapping", "Controller"]) {
                prefix = paths(args).into_iter().find(|p| !p.is_empty()).unwrap_or(prefix);
            }
            class = class_name(t);
            continue;
        };
        let Some((name, args)) = annotation(t, &METHODS) else { continue };
        let method = match name.trim_end_matches("Mapping") {
            "Request" => {
                let verbs: Vec<&str> = VERBS.into_iter().filter(|v| args.contains(&format!("RequestMethod.{v}"))).collect();
                verbs.join("|")
            }
            "All" => String::new(),
            verb => verb.to_uppercase(),
        };
        // Déclaration de la méthode : première ligne suivante qui n'est pas une annotation
        let (line, func) = lines[i + 1..]
            .iter()
            .enumerate()
            .find(|(_, l)| !l.trim().starts_with('@') && l.contains('('))
            .map_or((i + 1, None), |(j, l)| (i + j + 2, func_name(l.trim())));
        for path in paths(args) {
            out.push(route(&method, join(&prefix, &path), func.as_ref().map(|f| format!("{class}::{f}")), rel, line));
        }
    }
    out
}

/// `app.get('/x', …)`, `router.post("/x", …)`, `fastify.put(…)` : seulement sur un serveur ou un routeur
/// (pas `axios.get('/api/…')` ni `request(app).get(…)` d'un client ou d'un test).
fn express(rel: &str, text: &str) -> Vec<Route> {
    let server = |r: &str| {
        let r = r.to_lowercase();
        matches!(r.as_str(), "app" | "server" | "fastify" | "r") || r.ends_with("router") || r.ends_with("routes")
    };
    let mut out = Vec::new();
    for (i, l) in text.lines().enumerate() {
        for verb in ["get", "post", "put", "delete", "patch", "all"] {
            for (at, _) in l.match_indices(&format!(".{verb}(")) {
                let receiver: String = l[..at].chars().rev().take_while(|c| c.is_alphanumeric() || *c == '_').collect::<Vec<_>>().into_iter().rev().collect();
                let rest = l[at + verb.len() + 2..].trim_start();
                let Some(q) = rest.chars().next().filter(|c| matches!(c, '"' | '\'' | '`')) else { continue };
                let path: String = rest[1..].chars().take_while(|c| *c != q).collect();
                if server(&receiver) && path.starts_with('/') {
                    let method = if verb == "all" { String::new() } else { verb.to_uppercase() };
                    out.push(route(&method, join("", &path), None, rel, i + 1));
                }
            }
        }
    }
    out
}

/// Next.js : `app/…/page.tsx` (page), `app/…/route.ts` (méthodes exportées), `pages/…` (page ou API).
fn next_route(rel: &str, text: &str) -> Option<Route> {
    let r = rel.strip_prefix("src/").unwrap_or(rel);
    let (stem, _) = r.rsplit_once('.')?;
    let mut segs: Vec<&str> = stem.split('/').collect();
    let file = segs.pop()?;
    let method = match segs.first() {
        Some(&"app") if file == "page" => "GET".to_string(),
        Some(&"app") if file == "route" => VERBS.into_iter().filter(|v| text.contains(&format!("function {v}(")) || text.contains(&format!("const {v} "))).collect::<Vec<_>>().join("|"),
        Some(&"pages") if !file.starts_with('_') => {
            if file != "index" {
                segs.push(file);
            }
            if segs.get(1) == Some(&"api") { String::new() } else { "GET".into() }
        }
        _ => return None,
    };
    let dirs = &segs[1..];
    if dirs.iter().any(|d| d.starts_with('_')) {
        return None;
    }
    let path: Vec<String> = dirs
        .iter()
        .filter(|d| !(d.starts_with('(') || d.starts_with('@')))
        .map(|d| match d.strip_prefix('[') {
            Some(p) => format!("{{{}}}", p.trim_matches(|c| c == '[' || c == ']' || c == '.')),
            None => d.to_string(),
        })
        .collect();
    Some(route(&method, format!("/{}", path.join("/")), None, rel, 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn short(r: &[Route]) -> Vec<(String, String, Option<String>, Option<u32>)> {
        r.iter().map(|r| (r.method.clone(), r.path.clone(), r.controller.clone(), r.line)).collect()
    }
    fn s(m: &str, p: &str, c: Option<&str>, l: u32) -> (String, String, Option<String>, Option<u32>) {
        (m.into(), p.into(), c.map(String::from), Some(l))
    }

    #[test]
    fn spring_and_nest() {
        let java = "@RestController\n@RequestMapping(\"/api/users\")\npublic class UserController {\n    @GetMapping\n    public List<User> list() {}\n\n    @GetMapping(value = \"/{id}\", produces = \"application/json\")\n    @ResponseBody\n    public User one(@PathVariable Long id) {}\n    @RequestMapping(path = {\"/a\", \"/b\"}, method = RequestMethod.POST)\n    fun both(): String {}\n}\n";
        assert_eq!(
            short(&annotated("U.java", java)),
            [s("GET", "/api/users", Some("UserController::list"), 5), s("GET", "/api/users/{id}", Some("UserController::one"), 9), s("POST", "/api/users/a", Some("UserController::both"), 11), s("POST", "/api/users/b", Some("UserController::both"), 11)]
        );
        let nest = "@Controller('cats')\nexport class CatsController {\n  @Get(':id')\n  async findOne(@Param('id') id: string) {}\n  @Post()\n  create() {}\n}\n";
        assert_eq!(short(&annotated("c.ts", nest)), [s("GET", "/cats/{id}", Some("CatsController::findOne"), 4), s("POST", "/cats", Some("CatsController::create"), 6)]);
    }

    #[test]
    fn express_mounts() {
        let files = [
            ("app.js".to_string(), "const authRoutes = require('./routes/auth');\nimport { api as v1 } from './routes/index.js';\napp.use('/uploads', express.static('x'));\napp.use('/api/auth', limiter, authRoutes);\napp.use('/v1', v1);\n".to_string()),
            ("routes/auth.js".to_string(), "router.post('/login', login);\n".to_string()),
            ("routes/index.ts".to_string(), "api.use('/users', require('./users'));\n".to_string()),
            ("routes/users/index.js".to_string(), "router.get('/:id', show);\n".to_string()),
        ];
        let m = mounts(&files);
        assert_eq!(full_prefix(&m, "routes/auth.js", 0), "/api/auth");
        assert_eq!(full_prefix(&m, "routes/users/index.js", 0), "/v1/users");
        assert_eq!(full_prefix(&m, "app.js", 0), "");
    }

    #[test]
    fn express_and_next() {
        let js = "const router = express.Router();\nrouter.get('/users/:id', auth, show);\napp.post(\"/login\", login);\naxios.get('/api/x');\nuserRoutes.delete(`/x`, rm);\n";
        assert_eq!(short(&express("r.js", js)), [s("GET", "/users/{id}", None, 2), s("POST", "/login", None, 3), s("DELETE", "/x", None, 5)]);
        let page = |rel: &str, text: &str| next_route(rel, text).map(|r| (r.method, r.path));
        assert_eq!(page("src/app/(shop)/products/[id]/page.tsx", ""), Some(("GET".into(), "/products/{id}".into())));
        assert_eq!(page("app/api/items/route.ts", "export async function GET(req) {}\nexport async function POST() {}"), Some(("GET|POST".into(), "/api/items".into())));
        assert_eq!(page("pages/index.tsx", ""), Some(("GET".into(), "/".into())));
        assert_eq!(page("pages/api/hello.ts", ""), Some(("".into(), "/api/hello".into())));
        assert_eq!(page("pages/_app.tsx", ""), None);
        assert_eq!(page("app/layout.tsx", ""), None);
    }
}
