/** Corbeille, verrouillage et fichiers déposés : appels Rust et logique partagée. */
import { invoke } from "@tauri-apps/api/core";
import { getState, setState, type AgendaEvent, type Category, type WebSpace } from "./store";

// ---------- Corbeille ----------

export type TrashKind = "project" | "db" | "webspace" | "category" | "event";
export interface TrashItem {
  id: string;
  kind: TrashKind;
  label: string;
  /** Secondes Unix. */
  deleted: number;
  data: unknown;
}

export const trashList = () => invoke<TrashItem[]>("trash_list");
export const trashPut = (kind: "webspace" | "category" | "event", label: string, data: unknown) => invoke<void>("trash_put", { kind, label, data });
const trashRestore = (id: string) => invoke<TrashItem>("trash_restore", { id });
export const trashDelete = (id?: string) => invoke<void>("trash_delete", { id: id ?? null });

/** Remet un élément en place ; projets et connexions sont restaurés côté Rust, le reste ici. */
export async function restore(id: string) {
  const item = await trashRestore(id);
  if (item.kind === "webspace") {
    const spaces = item.data as WebSpace[];
    setState((s) => ({ webSpaces: [...s.webSpaces, ...spaces.filter((w) => !s.webSpaces.some((x) => x.id === w.id))] }));
  } else if (item.kind === "category") {
    const { category, spaces } = item.data as { category: Category; spaces: string[] };
    setState((s) => ({
      categories: s.categories.some((c) => c.id === category.id) ? s.categories : [...s.categories, category],
      // Ses espaces y retournent s'ils sont toujours sans catégorie
      webSpaces: s.webSpaces.map((w) => (spaces.includes(w.id) && !w.category ? { ...w, category: category.id } : w)),
    }));
  } else if (item.kind === "event") {
    const e = item.data as AgendaEvent;
    setState((s) => ({ agendaEvents: s.agendaEvents.some((x) => x.id === e.id) ? s.agendaEvents : [...s.agendaEvents, e] }));
  }
  return item;
}

// ---------- Verrouillage ----------

export const lockStatus = () => invoke<{ hello: boolean; pin: boolean }>("lock_status");
export const lockHello = () => invoke<boolean>("lock_hello");
export const lockSetPin = (pin: string | null) => invoke<void>("lock_set_pin", { pin });
export const lockCheckPin = (pin: string) => invoke<boolean>("lock_check_pin", { pin });

/** Sections verrouillables : modules, et les fichiers .env des projets. */
export const LOCKABLE: [string, string][] = [
  ["mail", "Mail"],
  ["chat", "Chat"],
  ["drive", "Drive"],
  ["notes", "Notes"],
  ["databases", "Databases"],
  ["env", "Fichiers .env des projets"],
  ["github", "GitHub"],
  ["terminal", "Terminal"],
];

/** Cette section est-elle verrouillée en ce moment ? */
export const isLocked = (s: { lock: { enabled: boolean; sections: string[] }; unlocked: boolean }, section: string) =>
  s.lock.enabled && !s.unlocked && s.lock.sections.includes(section);

/** Reverrouille après `minutes` sans activité (souris, clavier) ; 0 = jamais. */
export function watchLock() {
  let last = Date.now();
  const touch = () => (last = Date.now());
  ["mousemove", "keydown", "mousedown", "wheel"].forEach((e) => window.addEventListener(e, touch, { passive: true }));
  setInterval(() => {
    const s = getState();
    if (s.lock.enabled && s.unlocked && s.lock.minutes > 0 && Date.now() - last > s.lock.minutes * 60_000) setState({ unlocked: false });
  }, 15_000);
}

// ---------- Fichiers déposés ----------

export interface DropItem {
  index: number;
  name: string;
  kind: "folder" | "ics" | "md" | "exe" | "other";
}
export const dropApply = (index: number, action: string, profileId: string) => invoke<unknown>("drop_apply", { index, action, profileId });
