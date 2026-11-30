// Synchronisation entre PC par OneDrive (Paramètres > Données) : au démarrage, l'état des autres PC est fusionné
// avec celui-ci (fusion à trois, src/lib/merge.ts), puis l'état de ce PC est publié toutes les 10 minutes.
// Les secrets ne voyagent pas (Gestionnaire d'identification de chaque PC) : une connexion venue d'un autre PC
// redemande son mot de passe.
import { getState, setState, type Data } from "./store";
import { configBundle, configRestore, syncPush, syncState } from "./tauri";
import { merge3 } from "./merge";

/** Données de l'interface partagées entre PC (pas l'apparence, la fenêtre, les favoris ni le verrouillage, propres à chaque PC). */
const KEYS = [
  "user", "profiles", "modules", "mailAccounts", "chatServices", "drives", "webSpaces", "categories", "homeLayouts",
  "notifications", "agendaEvents", "agendaReminder", "agendaAlternance", "offers", "apiRequests", "closeCheck",
] as const satisfies readonly (keyof Data)[];
/** Fichiers de Rust partagés (services, système et notes dépendent des chemins de chaque PC ; dossier d'un projet
 * propre à un PC : `paths` de projects.json). */
const FILES = ["projects.json", "databases.json", "agenda.json"];

interface Shared {
  data: Record<string, unknown>;
  files: Record<string, unknown>;
}

async function current(): Promise<Shared> {
  const s = getState();
  const bundle = await configBundle();
  return { data: Object.fromEntries(KEYS.map((k) => [k, s[k]])), files: Object.fromEntries(FILES.filter((f) => f in bundle).map((f) => [f, bundle[f]])) };
}

/** Fusionne l'état des autres PC dans celui-ci. Renvoie true si quelque chose a changé ici. */
export async function syncPull(): Promise<boolean> {
  const st = await syncState();
  if (!st) return false;
  const local = await current();
  const base = st.base ? (JSON.parse(st.base) as Shared) : undefined;
  let merged: Shared = local;
  for (const o of st.others.sort((a, b) => a.modified - b.modified)) {
    try {
      merged = merge3(base, merged, JSON.parse(o.content) as Shared) as Shared;
    } catch {
      // Fichier d'un autre PC en cours d'écriture par OneDrive : repris la prochaine fois
    }
  }
  const changed = JSON.stringify(merged) !== JSON.stringify(local);
  if (changed) {
    await configRestore(merged.files ?? {});
    setState(Object.fromEntries(KEYS.filter((k) => k in (merged.data ?? {})).map((k) => [k, merged.data[k]])) as Partial<Data>);
  }
  await syncPush(JSON.stringify(merged), true);
  return changed;
}

/** Publie l'état de ce PC toutes les 10 minutes (sans fusion : elle se fait au démarrage de chaque PC). */
export function watchSync() {
  setInterval(() => getState().sync && current().then((c) => syncPush(JSON.stringify(c), false)).catch(() => {}), 10 * 60_000);
}
