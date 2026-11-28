import { useEffect, useState } from "react";
import { appIcon, appsAddExe, appsList, appsScan, launchApp, traySetFavorites, type InstalledApp } from "../../lib/tauri";
import { getState, onStoreChange, setState, toast, type Data, type State } from "../../lib/store";

export async function loadApps() {
  try {
    setState({ installedApps: await appsList() });
  } catch (e) {
    setState({ installedApps: [] });
    toast(`Applications : ${e}`);
  }
}

export async function scanApps() {
  const apps = await appsScan();
  setState({ installedApps: apps });
  toast(`${apps.length} applications trouvées`);
}

export async function addExe() {
  const app = await appsAddExe();
  if (!app) return;
  await loadApps();
  toggleFavorite(app.id, true);
  toast(`${app.name} ajoutée aux favoris`);
}

export const launch = (app: InstalledApp) =>
  launchApp(app.id).catch((e) => toast(`Impossible de lancer ${app.name} : ${e}`));

/** Favoris du profil actif, dans l'ordre. */
export const favoriteIds = (d: Data) => d.favoriteApps[d.activeProfile] ?? [];

export function favoriteApps(d: State) {
  const byId = new Map((d.installedApps ?? []).map((a) => [a.id, a]));
  return favoriteIds(d).flatMap((id) => byId.get(id) ?? []);
}

/** Menu de la zone de notification : favoris du profil actif, renvoyés à Rust quand ils changent. */
export function syncTrayFavorites() {
  let last = "";
  const send = () => {
    const items = favoriteApps(getState()).map((a): [string, string] => [a.id, a.name]);
    const key = JSON.stringify(items);
    if (key !== last) {
      last = key;
      traySetFavorites(items).catch(() => {});
    }
  };
  send();
  onStoreChange(send);
}

/** Glisser-déposer : le favori `id` prend la place de `target` (barre latérale, accueil et menu suivent). */
export function moveFavorite(id: string, target: string) {
  const s = getState();
  const list = [...favoriteIds(s)];
  const from = list.indexOf(id);
  const to = list.indexOf(target);
  if (from < 0 || to < 0 || from === to) return;
  list.splice(to, 0, ...list.splice(from, 1));
  setState({ favoriteApps: { ...s.favoriteApps, [s.activeProfile]: list } });
}

export function toggleFavorite(id: string, force?: boolean) {
  const s = getState();
  const current = favoriteIds(s);
  const on = force ?? !current.includes(id);
  const next = on ? [...current.filter((x) => x !== id), id] : current.filter((x) => x !== id);
  setState({ favoriteApps: { ...s.favoriteApps, [s.activeProfile]: next } });
}

// Cache mémoire : une seule requête par icône, partagée entre barre latérale, grille et accueil.
// File d'attente : au plus 4 extractions à la fois (la grille « Toutes » en demande ~200 d'un coup).
const icons = new Map<string, Promise<string | null>>();
let running = 0;
const waiting: (() => void)[] = [];

async function queued<T>(job: () => Promise<T>): Promise<T> {
  if (running >= 4) await new Promise<void>((r) => waiting.push(r));
  running++;
  try {
    return await job();
  } finally {
    running--;
    waiting.shift()?.();
  }
}

export function useAppIcon(id: string) {
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    if (!icons.has(id)) {
      icons.set(
        id,
        queued(() => appIcon(id))
          .then((buf) => URL.createObjectURL(new Blob([buf], { type: "image/png" })))
          .catch(() => null),
      );
    }
    let alive = true;
    icons.get(id)!.then((u) => alive && setUrl(u));
    return () => {
      alive = false;
    };
  }, [id]);
  return url;
}
