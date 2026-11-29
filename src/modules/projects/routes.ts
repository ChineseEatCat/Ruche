import { openUrl } from "@tauri-apps/plugin-opener";
import { toast, type State } from "../../lib/store";
import { projectOpenAt, projectRoutes, type Project, type ProjectRoute } from "../../lib/tauri";
import { profileProjects } from "./projects";

/** Routes déjà lues par projet (fiche projet ou recherche Ctrl+K), pour la session. */
export const knownRoutes = new Map<string, ProjectRoute[]>();

/** Symfony / Laravel : console du framework ; Spring Boot, Node.js : routes lues dans le code. */
export const ROUTE_KINDS = ["symfony", "laravel", "java", "node"];
export const hasRoutes = (p: Project) => ROUTE_KINDS.includes(p.kind);

export async function loadRoutes(p: Project) {
  const routes = await projectRoutes(p.id);
  knownRoutes.set(p.id, routes);
  return routes;
}

/** Lit une fois par session les routes des projets Symfony / Laravel du profil. */
export function indexRoutes(s: State) {
  for (const p of profileProjects(s).filter(hasRoutes)) {
    if (knownRoutes.has(p.id)) continue;
    knownRoutes.set(p.id, []);
    loadRoutes(p).catch(() => knownRoutes.delete(p.id));
  }
}

/** Adresse locale d'une route sans paramètre et appelable par un navigateur (GET). */
export function routeUrl(p: Project, r: ProjectRoute) {
  if (!p.localUrl || r.path.includes("{") || (r.method && !r.method.split("|").includes("GET"))) return null;
  return p.localUrl.replace(/\/+$/, "") + r.path;
}

export const openController = (p: Project, r: ProjectRoute) =>
  projectOpenAt(p.id, `${p.path}\\${r.file!.replace(/\//g, "\\")}`, r.line ?? 1).catch((e) => toast(String(e)));

/** Ctrl+K : le contrôleur dans l'éditeur, sinon la page dans le navigateur. */
export function openRoute(p: Project, r: ProjectRoute) {
  if (r.file) return void openController(p, r);
  const url = routeUrl(p, r);
  if (url) void openUrl(url);
}
