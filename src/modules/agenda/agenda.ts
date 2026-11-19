import { invoke } from "@tauri-apps/api/core";
import { trashPut } from "../../lib/features";
import { getState, setState, type AgendaEvent, type State } from "../../lib/store";
import { notify } from "../notifications/bus";
import { occurrences, parseIcs, type IcsEvent, type Occurrence } from "./ics";

export type CalendarKind = "ecole" | "entreprise" | "autre";
export interface Calendar {
  id: string;
  name: string;
  kind: CalendarKind;
  color: string;
  /** null = fichier importé. */
  url: string | null;
}
export interface AgendaData {
  calendars: Calendar[];
  /** Événements par calendrier. */
  events: Record<string, IcsEvent[]>;
}
/** Occurrence avec son calendrier. */
export type Slot = Occurrence & { cal: Calendar };

export const KINDS: Record<CalendarKind, string> = { ecole: "École", entreprise: "Entreprise", autre: "Autre" };

export const agendaList = () => invoke<Calendar[]>("agenda_list");
export const agendaAddUrl = (name: string, url: string, kind: CalendarKind, color: string) =>
  invoke<Calendar[]>("agenda_add_url", { name, url, kind, color });
export const agendaAddFile = (name: string, kind: CalendarKind, color: string) => invoke<Calendar[] | null>("agenda_add_file", { name, kind, color });
export const agendaUpdate = (id: string, name: string, kind: CalendarKind, color: string) => invoke<Calendar[]>("agenda_update", { id, name, kind, color });
export const agendaRemove = (id: string) => invoke<Calendar[]>("agenda_remove", { id });
const agendaRead = (id: string, refresh: boolean) => invoke<string>("agenda_read", { id, refresh });

/** Relit les calendriers ; `refresh` : retélécharge ceux abonnés par adresse. */
export async function loadAgenda(refresh = false) {
  // Hors ligne : on relit le cache au lieu de retélécharger
  refresh &&= getState().online;
  try {
    const calendars = await agendaList();
    const events: Record<string, IcsEvent[]> = {};
    await Promise.all(
      calendars.map(async (c) => {
        events[c.id] = await agendaRead(c.id, refresh).then(parseIcs, () => getState().agenda?.events[c.id] ?? []);
      }),
    );
    setState({ agenda: { calendars, events } });
  } catch {
    // Agenda indisponible : la vue affiche l'erreur à l'ouverture
  }
}

/** Pseudo-calendriers des événements créés dans Ruche, un par type. */
export const MINE: Record<CalendarKind, Calendar> = {
  ecole: { id: "local-ecole", name: "Mes événements", kind: "ecole", color: "#7c6cff", url: null },
  entreprise: { id: "local-entreprise", name: "Mes événements", kind: "entreprise", color: "#3dd68c", url: null },
  autre: { id: "local-autre", name: "Mes événements", kind: "autre", color: "#f5b83d", url: null },
};

/** `2026-11-19T09:00` ou `2026-11-19`, en heure locale. */
export const parseLocal = (v: string) => new Date(v.length === 10 ? `${v}T00:00` : v);
/** Date au format des champs `date` / `datetime-local`. */
export function toInput(d: Date, allDay: boolean) {
  const p = (n: number) => String(n).padStart(2, "0");
  const day = `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
  return allDay ? day : `${day}T${p(d.getHours())}:${p(d.getMinutes())}`;
}

export function toIcs(e: AgendaEvent): IcsEvent {
  const start = parseLocal(e.start);
  const end = e.allDay ? addDays(parseLocal(e.end), 1) : parseLocal(e.end);
  return {
    uid: e.id, title: e.title, location: e.location, start, duration: Math.max(0, +end - +start), allDay: e.allDay,
    rrule: e.repeat ? { FREQ: e.repeat } : null, exdates: [], recurrenceId: null,
  };
}

/** Occurrences des calendriers et des événements créés dans Ruche sur [from, to[. */
export function slots(s: Pick<State, "agenda" | "agendaEvents">, from: Date, to: Date): Slot[] {
  const subscribed = (s.agenda?.calendars ?? []).flatMap((cal) => occurrences(s.agenda!.events[cal.id] ?? [], from, to).map((o) => ({ ...o, cal })));
  const mine = s.agendaEvents.flatMap((e) => occurrences([toIcs(e)], from, to).map((o) => ({ ...o, cal: MINE[e.kind] })));
  return [...subscribed, ...mine].sort((x, y) => +x.start - +y.start);
}

/** Événement créé dans Ruche derrière une occurrence (null : calendrier abonné, en lecture seule). */
export const ownEvent = (s: Pick<State, "agendaEvents">, x: Slot) => (x.cal.id.startsWith("local-") ? s.agendaEvents.find((e) => x.key.startsWith(`${e.id}@`)) ?? null : null);

/** Rendus : occurrences à venir (`days` jours) des événements de Ruche liés à un projet. */
export function deadlines(s: Pick<State, "agenda" | "agendaEvents">, days: number, projectId?: string) {
  if (!s.agendaEvents.some((e) => e.projectId && (!projectId || e.projectId === projectId))) return [];
  const now = new Date();
  return slots({ agenda: null, agendaEvents: s.agendaEvents }, startOfDay(now), addDays(now, days))
    .filter((x) => x.end > now)
    .map((x) => ({ slot: x, event: ownEvent(s, x)! }))
    .filter(({ event }) => event?.projectId && (!projectId || event.projectId === projectId));
}

/** « aujourd'hui », « demain », « dans 3 jours », « dans 2 semaines ». */
export function dueIn(d: Date) {
  const days = Math.round((+startOfDay(d) - +startOfDay(new Date())) / 864e5);
  if (days <= 0) return "aujourd'hui";
  if (days === 1) return "demain";
  if (days < 14) return `dans ${days} jours`;
  return `dans ${Math.round(days / 7)} semaines`;
}

export function saveEvent(e: AgendaEvent) {
  setState((s) => ({ agendaEvents: s.agendaEvents.some((x) => x.id === e.id) ? s.agendaEvents.map((x) => (x.id === e.id ? e : x)) : [...s.agendaEvents, e] }));
}
export function deleteEvent(id: string) {
  const e = getState().agendaEvents.find((x) => x.id === id);
  if (e) trashPut("event", e.title || "Événement", e).catch(() => {});
  setState((s) => ({ agendaEvents: s.agendaEvents.filter((x) => x.id !== id) }));
}

/** École / Entreprise pour une journée : d'après les événements ; en alternance, un jour de semaine sans cours = entreprise. */
export function dayKind(s: State, day: Slot[], date: Date): CalendarKind | null {
  if (day.some((x) => x.cal.kind === "ecole")) return "ecole";
  if (day.some((x) => x.cal.kind === "entreprise")) return "entreprise";
  const weekday = date.getDay() > 0 && date.getDay() < 6;
  const hasSchool = s.agenda?.calendars.some((c) => c.kind === "ecole") || s.agendaEvents.some((e) => e.kind === "ecole");
  return s.agendaAlternance && weekday && hasSchool ? "entreprise" : null;
}

const reminded = new Set<string>();

/** Rappels avant chaque cours, via le centre de notifications (§6.16). */
function remind() {
  const s = getState();
  if (!s.agendaReminder) return;
  const now = new Date();
  const soon = new Date(now.getTime() + s.agendaReminder * 60_000);
  for (const x of slots(s, now, soon)) {
    if (x.allDay || x.start < now || reminded.has(x.key)) continue;
    reminded.add(x.key);
    const time = x.start.toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" });
    notify({ module: "agenda", title: `${time} · ${x.title}`, body: x.location || x.cal.name, action: { module: "agenda" } });
  }
}

/** Au démarrage : calendriers retéléchargés, puis toutes les 30 min ; rappels vérifiés chaque minute. */
export function watchAgenda() {
  loadAgenda(true);
  setInterval(() => loadAgenda(true), 30 * 60_000);
  setInterval(remind, 60_000);
}

export const startOfDay = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate());
export const addDays = (d: Date, n: number) => new Date(d.getFullYear(), d.getMonth(), d.getDate() + n);
/** Lundi de la semaine. */
export const startOfWeek = (d: Date) => addDays(startOfDay(d), -((d.getDay() + 6) % 7));
export const sameDay = (a: Date, b: Date) => a.toDateString() === b.toDateString();
export const hm = (d: Date) => d.toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" });
