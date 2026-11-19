import { listen } from "@tauri-apps/api/event";
import { forProfile, getState, setState, type Data } from "../../lib/store";
import { reportUnread } from "../notifications/bus";

/** Un site affiché dans une webview native. */
export interface WebTarget {
  /** `mail/outlook-ecole` : label de la webview et clé des badges. */
  key: string;
  module: string;
  id: string;
  name: string;
  url: string;
  /** Dossier de données WebView2 : un par compte mail (sessions séparées), un commun pour le reste. */
  partition: string;
}

const SHARED = "shared";

/** Sites des modules web, visibles dans le profil actif. */
function targets(d: Data, module: string): WebTarget[] {
  const p = d.activeProfile;
  const make = (id: string, name: string, url: string, partition = SHARED) => ({
    key: `${module}/${id}`, module, id, name, url, partition,
  });
  switch (module) {
    case "mail":
      return forProfile(d.mailAccounts, p).map((a) => make(a.id, a.name, a.url, `mail-${a.id}`));
    case "chat":
      return forProfile(d.chatServices, p).map((c) => make(c.id, c.name, c.url));
    case "drive":
      return forProfile(d.drives, p).flatMap((x) => (x.kind === "webview" && x.url ? [make(x.id, x.name, x.url)] : []));
    case "webspaces":
      return forProfile(d.webSpaces, p).map((w) => make(w.id, w.name, w.url));
    default:
      return [];
  }
}

/** Cible d'une vue ; sans sous-élément, le premier du module. null si absent du profil (ou drive local). */
export function webTarget(d: Data, module: string, sub?: string): WebTarget | null {
  const list = targets(d, module);
  return (sub ? list.find((t) => t.id === sub) : list[0]) ?? null;
}

/** Nombre de non-lus dans un titre : `(3) Discord`, `Boîte de réception (12) - Gmail`. */
export function titleCount(title: string): number {
  const m = title.match(/\((\d+)\)/);
  return m ? Number(m[1]) : 0;
}

/** Écoute l'état envoyé par les webviews (adresse, titre) et alimente les badges. */
export const listenWebStates = () =>
  listen<{ id: string; url: string; title: string | null }>("webspace-state", ({ payload }) => {
    const prev = getState().webStates[payload.id];
    const title = payload.title ?? prev?.title;
    setState((s) => ({ webStates: { ...s.webStates, [payload.id]: { url: payload.url, title } } }));
    if (payload.title !== null) {
      const [module, id] = payload.id.split("/");
      const name = webTarget(getState(), module, id)?.name ?? module;
      reportUnread(payload.id, titleCount(payload.title), name);
    }
  });
