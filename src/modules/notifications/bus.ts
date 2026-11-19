import { listen } from "@tauri-apps/api/event";
import { sendNotification } from "@tauri-apps/plugin-notification";
import { getState, navigate, setState, type Notification, type View } from "../../lib/store";

const RETENTION_MS = 30 * 24 * 3600 * 1000;

export interface NotifyInput {
  module: string;
  source?: string;
  title: string;
  body?: string;
  action?: View;
  level?: Notification["level"];
}

/** Bus commun (§6.16) : seul point d'entrée des notifications. Les badges en sont dérivés. */
export function notify(n: NotifyInput) {
  const now = Date.now();
  const entry: Notification = {
    ...n,
    level: n.level ?? "info",
    id: crypto.randomUUID(),
    profileId: getState().activeProfile,
    time: now,
    read: false,
  };
  setState((s) => ({
    notificationHistory: [entry, ...s.notificationHistory.filter((x) => now - x.time < RETENTION_MS)],
  }));

  // Notification Windows seulement si l'app est en arrière-plan, hors « Ne pas déranger », module autorisé
  const { dnd, native } = getState().notifications;
  if (!dnd && native[n.module] !== false && !document.hasFocus()) {
    sendNotification({ title: n.title, body: n.body });
  }
}

const updateHistory = (fn: (h: Notification[]) => Notification[]) =>
  setState((s) => ({ notificationHistory: fn(s.notificationHistory) }));

const inProfile = (n: Notification) => n.profileId === getState().activeProfile;

export const markRead = (id: string) =>
  updateHistory((h) => h.map((n) => (n.id === id ? { ...n, read: true } : n)));

export const markAllRead = () => updateHistory((h) => h.map((n) => (inProfile(n) ? { ...n, read: true } : n)));

/** Efface l'historique du profil actif. */
export const clearNotifications = () => updateHistory((h) => h.filter((n) => !inProfile(n)));

/** Clic sur une notification : marquée lue, puis son action (ouvrir la vue concernée). */
export function openNotification(n: Notification) {
  markRead(n.id);
  if (n.action) {
    navigate(n.action);
    setState({ notificationPanel: false });
  }
}

/**
 * Non-lus lus dans le titre d'une webview (`(3) Discord`). Le compteur fait le badge ;
 * une hausse crée une notification, un retour à 0 marque celles de cette source comme lues.
 */
export function reportUnread(key: string, count: number, name: string) {
  const prev = getState().liveUnread[key] ?? 0;
  if (count === prev) return;
  setState((s) => ({ liveUnread: { ...s.liveUnread, [key]: count } }));
  const [module, source] = key.split("/");
  if (count > prev) {
    notify({
      module,
      source,
      title: name,
      body: count > 1 ? `${count} non lus` : "1 non lu",
      action: { module, sub: source },
    });
  } else if (count === 0) {
    updateHistory((h) => h.map((n) => (n.module === module && n.source === source ? { ...n, read: true } : n)));
  }
}

/** Notifications du profil actif, plus récentes d'abord. */
export const profileNotifications = (history: Notification[], profileId: string) =>
  history.filter((n) => n.profileId === profileId);

/** Non-lus du profil actif, par module et par sous-élément ("mail" et "mail/outlook-ecole"). */
export function unreadCounts(history: Notification[], profileId: string) {
  const counts: Record<string, number> = {};
  for (const n of history) {
    if (n.read || n.profileId !== profileId) continue;
    counts[n.module] = (counts[n.module] ?? 0) + 1;
    if (n.source) counts[`${n.module}/${n.source}`] = (counts[`${n.module}/${n.source}`] ?? 0) + 1;
  }
  return counts;
}

/** Les tâches de fond Rust notifient via l'événement Tauri `notification`. */
export const listenRustNotifications = () => listen<NotifyInput>("notification", (e) => notify(e.payload));
