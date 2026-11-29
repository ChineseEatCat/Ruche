import { forProfile, getState, navigate, setState, switchProfile, toast, type State } from "../../lib/store";
import { dockerAction, dockerContainers, portOwner, projectDepsStatus, projectEnvMissing, projectGitBehind, projectStop as stopNpm, serviceStop } from "../../lib/tauri";
import {
  projectAdd,
  projectEditors,
  projectLaunch,
  projectOpenEditor,
  projectOpenFolder,
  projectOpenTerminal,
  projectNode,
  projectRestart,
  projectStop,
  projectsList,
  type Project,
  type ProjectFields,
} from "../../lib/tauri";

export const KIND_LABELS: Record<string, string> = {
  symfony: "Symfony",
  laravel: "Laravel",
  php: "PHP",
  node: "Node.js",
  rust: "Rust",
  python: "Python",
  java: "Java",
  other: "Autre",
};

export async function loadProjects() {
  try {
    setState({ projects: await projectsList() });
  } catch (e) {
    toast(`Projets : ${e}`);
  }
}

/** Projets du profil actif. À appeler dans le rendu, pas comme sélecteur (nouveau tableau à chaque appel). */
export const profileProjects = (s: State) => forProfile(s.projects, s.activeProfile);

/** Projets du profil, du plus récemment lancé au plus ancien. */
export const recentProjects = (s: State) =>
  profileProjects(s)
    .filter((p) => p.lastOpened)
    .sort((a, b) => b.lastOpened! - a.lastOpened!);

export async function addProject() {
  try {
    const p = await projectAdd(getState().activeProfile);
    if (!p) return;
    await loadProjects();
    navigate({ module: "projects", sub: p.id });
  } catch (e) {
    toast(String(e));
  }
}

/** Champs modifiables de la fiche projet. */
export const projectFields = (p: Project): ProjectFields => ({
  name: p.name,
  editor: p.editor,
  services: p.services,
  localUrl: p.localUrl,
  npmScript: p.npmScript ?? null,
  extraScripts: p.extraScripts ?? [],
  nodeVersion: p.nodeVersion ?? null,
  php: p.php ?? null,
  java: p.java ?? null,
  host: p.host ?? null,
  proxyPort: p.proxyPort ?? null,
  database: p.database ?? null,
  containers: p.containers ?? [],
  profileIds: p.profileIds,
});

/** Vérifications déjà faites (relance depuis la fenêtre LaunchCheck). */
export type Checked = { pull?: boolean; deps?: boolean; env?: boolean; ports?: boolean };

/**
 * Lance le projet, après quatre vérifications qui peuvent ouvrir la fenêtre LaunchCheck : commits distants à récupérer,
 * dépendances à réinstaller, variables du modèle absentes du .env, port d'un service déjà pris par un autre programme.
 */
export async function launchProject(p: Project, done: Checked = {}) {
  // Script npm : la version de Node.js demandée doit être installée, sinon on demande quoi faire (NodePrompt)
  if ([p.npmScript, ...p.extraScripts].some((sc) => sc && !isJavaScript(sc))) {
    try {
      const check = await projectNode(p.id);
      if (!check.resolved) return setState({ nodePrompt: { project: p, check } });
    } catch (e) {
      return toast(String(e));
    }
  }
  // Rappel de pull : le dépôt distant a-t-il des commits pas encore récupérés ?
  if (!done.pull && getState().online) {
    toast(`Vérification du dépôt de ${p.name}…`);
    const behind = await projectGitBehind(p.id).catch(() => null);
    if (behind) return setState({ launchCheck: { kind: "pull", project: p, behind }, toast: null });
  }
  // Dépendances : composer.lock / package-lock.json plus récents que l'installation (après un pull, par exemple)
  if (!done.deps) {
    const deps = await projectDepsStatus(p.id).catch(() => []);
    if (deps.length) return setState({ launchCheck: { kind: "deps", project: p, deps }, toast: null });
  }
  // .env incomplet : variables ajoutées au modèle (.env.example…) depuis la création du .env, après un pull par exemple
  if (!done.env) {
    const vars = await projectEnvMissing(p.id).catch(() => []);
    if (vars.length) return setState({ launchCheck: { kind: "env", project: p, vars }, toast: null });
  }
  // Ports des services à démarrer déjà pris par un autre programme (XAMPP, Laragon, un autre MySQL…)
  if (!done.ports) {
    const ports = await busyPorts(p);
    if (ports.length) return setState({ launchCheck: { kind: "ports", project: p, ports }, toast: null });
  }
  await beginWork(p);
  toast(`Lancement de ${p.name}…`);
  try {
    const problems = await projectLaunch(p.id);
    if (problems.length) toast(problems.join(" · "));
    await loadProjects();
  } catch (e) {
    toast(String(e));
  }
}

/** Services du projet pas encore lancés par Ruche dont le port est déjà pris. */
async function busyPorts(p: Project) {
  const s = getState();
  const todo = (s.servicesConfig?.services ?? []).filter((c) => p.services.includes(c.id) && !s.serviceStatus.some((x) => x.id === c.id && x.state === "running"));
  const owners = await Promise.all(todo.map((c) => portOwner(c.port).then((o) => (o ? { port: c.port, service: c.name, pid: o.pid, name: o.name } : null), () => null)));
  return owners.filter((o) => o !== null);
}

/**
 * Contexte de travail : le projet lancé devient « en cours ». Ruche passe sur son profil et retient ce que
 * le lancement démarre (pas ce qui tournait déjà), pour l'arrêter avec « Terminer ».
 */
async function beginWork(p: Project) {
  const s = getState();
  if (!p.profileIds.includes(s.activeProfile) && p.profileIds[0]) switchProfile(p.profileIds[0]);
  const running = new Set(s.serviceStatus.filter((x) => x.state === "running").map((x) => x.id));
  const wanted = [...p.services, ...(p.npmScript || p.extraScripts?.length ? [npmKey(p.id)] : [])];
  let containers: string[] = [];
  if (p.containers?.length) {
    const list = await dockerContainers().catch(() => null);
    containers = list ? p.containers.filter((n) => !list.some((c) => c.name === n && c.state === "running")) : [];
  }
  const prev = s.workingOn;
  // Même projet relancé : on garde ce qu'il avait démarré. Autre projet : il reprend les services partagés, le reste s'arrête.
  const kept = prev ? prev.services.filter((id) => prev.id === p.id || p.services.includes(id)) : [];
  const keptContainers = prev?.id === p.id ? prev.containers : [];
  if (prev && prev.id !== p.id) await endWork(p.services);
  setState({
    workingOn: {
      id: p.id,
      services: [...new Set([...kept, ...wanted.filter((id) => !running.has(id))])],
      containers: [...new Set([...keptContainers, ...containers])],
    },
  });
}

/** Termine le projet en cours : arrête ce que son lancement a démarré, sauf `keep` (services repris par le projet suivant). */
export async function endWork(keep: string[] = []) {
  const w = getState().workingOn;
  if (!w) return;
  setState({ workingOn: null });
  await Promise.all([
    ...w.services.filter((id) => !keep.includes(id)).map((id) => (id === npmKey(w.id) ? stopNpm(w.id) : serviceStop(id)).catch(() => {})),
    ...w.containers.map((c) => dockerAction(c, "stop").catch(() => {})),
  ]);
}

/** Id du script npm du projet dans les statuts et logs des processus suivis. */
export const npmKey = (id: string) => `project:${id}`;
export const isJavaScript = (script: string) => /(^|\/)(spring-boot:run|bootRun|javafx:run)$/.test(script);
/** Commande de lancement affichée : `npm run dev`, Maven / Gradle pour Spring Boot, JavaFX, `client · npm run dev` pour un sous-dossier. */
export const runLabel = (script: string) => {
  const cut = script.indexOf("/");
  const name = script.slice(cut + 1);
  const cmd = name === "bootRun" ? "Gradle : bootRun" : name === "spring-boot:run" ? "Maven : spring-boot:run" : name === "javafx:run" ? "JavaFX" : `npm run ${name}`;
  return cut > 0 ? `${script.slice(0, cut)} · ${cmd}` : cmd;
};

/** Le script npm du projet tourne-t-il ? */
export const npmRunning = (s: State, id: string) => s.serviceStatus.some((x) => x.id === npmKey(id) && x.state === "running");

const run = (fn: (id: string) => Promise<void>) => (id: string) => fn(id).catch((e) => toast(String(e)));
export const openEditor = run(projectOpenEditor);
export const openFolder = run(projectOpenFolder);
export const openTerminal = run(projectOpenTerminal);
export const stopProject = run(projectStop);
export const restartProject = run(projectRestart);

/** Éditeurs installés : ne changent pas pendant la session. */
let editors: ReturnType<typeof projectEditors> | undefined;
export const installedEditors = () => (editors ??= projectEditors());

const rtf = new Intl.RelativeTimeFormat("fr", { numeric: "auto" });
/** « il y a 3 heures » à partir de secondes Unix. */
export function ago(seconds: number) {
  const diff = seconds - Date.now() / 1000;
  const units: [Intl.RelativeTimeFormatUnit, number][] = [["year", 31536000], ["month", 2592000], ["day", 86400], ["hour", 3600], ["minute", 60]];
  for (const [unit, size] of units) if (Math.abs(diff) >= size) return rtf.format(Math.round(diff / size), unit);
  return "à l'instant";
}
