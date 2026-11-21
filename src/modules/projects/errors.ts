import { getState, setState } from "../../lib/store";
import { projectErrorTail } from "../../lib/tauri";
import { notify } from "../notifications/bus";

/** Erreur PHP relevée dans un journal pendant qu'on travaille sur le projet (projet en cours). */
export interface PhpError {
  id: string;
  projectId: string;
  time: number;
  message: string;
  file: string;
  line: number;
}

// Fatal / Parse error de PHP (Apache, php_error_log, php -S) ; CRITICAL et plus de Monolog (Symfony, Laravel) ;
// ERROR de Monolog sauf les erreurs HTTP 4xx (NotFoundHttpException…)
const FATAL = /PHP (Fatal|Parse) error|\.(CRITICAL|ALERT|EMERGENCY): |\.ERROR: (?!.*HttpException)/;
const LEVEL = /PHP (Fatal|Parse) error:|\S+\.(CRITICAL|ALERT|EMERGENCY|ERROR): /;
// `in C:\…\x.php on line 5`, `in C:\…\x.php:5`, `at C:\…\x.php line 5`, `at C:\…\x.php:5`
const LOCATION = / (?:in|at) ([A-Za-z]:[\\/][^:"]*?\.php)(?: on line | line |:)(\d+)/;

/** Ligne de journal → erreur, ou null si ce n'est pas une erreur fatale avec son fichier. */
export function parseError(raw: string): { message: string; file: string; line: number } | null {
  if (!FATAL.test(raw)) return null;
  const text = raw.replace(/\\\\/g, "\\"); // chemins échappés dans le JSON de Laravel
  const loc = LOCATION.exec(text);
  if (!loc) return null;
  const start = text.search(LEVEL);
  const message = text
    .slice(Math.max(0, start), loc.index)
    .replace(LEVEL, "")
    .split(' {"exception"')[0]
    .trim()
    .replace(/^Uncaught (PHP Exception )?/, "")
    .trim();
  return { message: message.slice(0, 300) || "Erreur PHP", file: loc[1], line: Number(loc[2]) };
}

const norm = (p: string) => p.replace(/\//g, "\\").toLowerCase();
let lastNotify = 0;

/** Garde les erreurs dont le fichier est dans le projet en cours ; notification au plus toutes les 10 s. */
export function scanLines(lines: string[]) {
  const w = getState().workingOn;
  const p = w && getState().projects.find((x) => x.id === w.id);
  if (!p) return;
  const root = norm(p.path).replace(/\\?$/, "\\");
  const now = Date.now();
  const recent = getState().phpErrors;
  const found: PhpError[] = [];
  for (const raw of lines) {
    const e = parseError(raw);
    if (!e || !norm(e.file).startsWith(root)) continue;
    const dup = [...found, ...recent].some((x) => x.message === e.message && x.file === e.file && x.line === e.line && now - x.time < 60_000);
    if (!dup) found.push({ ...e, id: crypto.randomUUID(), projectId: p.id, time: now });
  }
  if (!found.length) return;
  setState((s) => ({ phpErrors: [...found.reverse(), ...s.phpErrors].slice(0, 30) }));
  if (now - lastNotify < 10_000) return;
  lastNotify = now;
  const e = found[0];
  notify({
    module: "projects",
    title: `Erreur PHP · ${p.name}`,
    body: `${e.message} (${e.file.split(/[\\/]/).pop()}:${e.line})`,
    action: { module: "projects", sub: p.id },
    level: "error",
  });
}

/** Toutes les 3 s, nouvelles lignes des journaux du projet en cours (projet, Apache, PHP). */
export function listenPhpErrors() {
  let project: string | null = null;
  let from: Record<string, number> = {};
  let busy = false;
  const timer = setInterval(async () => {
    const w = getState().workingOn;
    if (w?.id !== project) {
      project = w?.id ?? null;
      from = {};
    }
    if (!project || busy) return;
    busy = true;
    try {
      const tail = await projectErrorTail(project, from);
      // Un journal encore inconnu est lu à partir de sa fin : seules les nouvelles erreurs comptent
      scanLines(tail.lines);
      from = tail.from;
    } catch {
      // projet retiré ou journaux illisibles : on réessaie au prochain passage
    }
    busy = false;
  }, 3000);
  return Promise.resolve(() => clearInterval(timer));
}
