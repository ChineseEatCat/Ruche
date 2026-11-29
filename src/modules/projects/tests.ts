import { projectTestRunners, projectTests, type Project, type TestCase } from "../../lib/tauri";
import { notify } from "../notifications/bus";

/** Dernier résultat par projet et lanceur, pour la session (fiche projet, vérification après un pull). */
export const knownRuns = new Map<string, TestCase[]>();

const key = (p: Project, runner: string) => `ruche.tests.${p.id}.${runner}`;
const ref = (c: TestCase) => `${c.file}\u0001${c.id}`;

/** Tests en échec au dernier lancement (gardés entre les sessions) ; null : jamais lancés depuis Ruche. */
function failingBefore(p: Project, runner: string): string[] | null {
  try {
    const raw = localStorage.getItem(key(p, runner));
    return raw ? JSON.parse(raw) : null;
  } catch {
    return null;
  }
}

/** Lance les tests et retient le résultat. */
export async function runTests(p: Project, runner: string, only: TestCase[] = []) {
  const cases = await projectTests(p.id, runner, only.map((c) => [c.file, c.id]));
  // Relance partielle : seuls les tests relancés changent (Vitest rapporte les autres comme ignorés)
  const again = new Set(only.map(ref));
  const merged = only.length ? (knownRuns.get(key(p, runner)) ?? []).map((c) => (again.has(ref(c)) && cases.find((n) => ref(n) === ref(c))) || c) : cases;
  knownRuns.set(key(p, runner), merged);
  window.dispatchEvent(new Event("ruche-tests"));
  try {
    localStorage.setItem(key(p, runner), JSON.stringify(merged.filter((c) => c.status === "failed").map(ref)));
  } catch {
    // stockage indisponible : la vérification après un pull ne se fera pas
  }
  return merged;
}

/**
 * Après un pull : relance les tests des projets dont les tests ont déjà été lancés depuis Ruche
 * (jamais d'office : des tests peuvent vider une base), et notifie ceux qui échouent et passaient avant.
 */
export async function testsAfterPull(p: Project) {
  for (const runner of await projectTestRunners(p.id).catch(() => [])) {
    const before = failingBefore(p, runner);
    if (!before) continue;
    const cases = await runTests(p, runner).catch(() => null);
    const broken = cases?.filter((c) => c.status === "failed" && !before.includes(ref(c))) ?? [];
    if (!broken.length) continue;
    notify({
      module: "projects",
      title: `${broken.length} test${broken.length > 1 ? "s" : ""} cassé${broken.length > 1 ? "s" : ""} après le pull · ${p.name}`,
      body: broken.slice(0, 3).map((c) => c.name).join(", ") + (broken.length > 3 ? "…" : ""),
      action: { module: "projects", sub: p.id },
      level: "error",
    });
  }
}
