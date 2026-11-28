import { useMemo, useState } from "react";
import { CalendarPlus, ChevronLeft, ChevronRight, FileText, MapPin, Plus, RefreshCw, Trash2 } from "lucide-react";
import { setState, toast, useApp, type AgendaEvent } from "../../lib/store";
import type { ModuleDef } from "../registry";
import { COLORS } from "../webspaces/SpaceDialog";
import { openOrCreateNote, safeName } from "../notes/notes";
import { pressable } from "../../lib/pressable";
import {
  addDays, agendaAddFile, agendaAddUrl, agendaRemove, dayKind, deleteEvent, hm, KINDS, loadAgenda, ownEvent, parseLocal, sameDay, saveEvent, slots, startOfDay, startOfWeek, toInput,
  type CalendarKind, type Slot,
} from "./agenda";

const btn =
  "h-[34px] inline-flex items-center gap-2 px-3.5 rounded-[8px] font-semibold border border-border bg-surface text-text hover:bg-surface-2 disabled:opacity-40 disabled:pointer-events-none";
const primary = `${btn} border-accent bg-accent text-white hover:bg-accent hover:brightness-110`;
const input = "h-[34px] px-3 rounded-[8px] border border-border bg-bg text-text outline-none focus:border-border-strong min-w-0";
const iconBtn = "w-[34px] h-[34px] rounded-[8px] grid place-items-center border border-border text-text-2 hover:bg-surface-2 hover:text-text";
const WEEKDAYS = ["Lun", "Mar", "Mer", "Jeu", "Ven", "Sam", "Dim"];
const KIND_STYLE: Record<CalendarKind, string> = { ecole: "bg-accent-soft text-accent", entreprise: "bg-green/15 text-green", autre: "" };
const HOURS = { from: 7, to: 21 };
const HOUR_PX = 44;

/** Ajout d'un calendrier : adresse ICS (Outlook publié, Google…) ou fichier .ics. */
function AddCalendar({ close }: { close: () => void }) {
  const [name, setName] = useState("");
  const [url, setUrl] = useState("");
  const [kind, setKind] = useState<CalendarKind>("ecole");
  const [color, setColor] = useState(COLORS[0]);
  const [busy, setBusy] = useState(false);
  const done = async (p: Promise<unknown>) => {
    setBusy(true);
    try {
      if ((await p) !== null) {
        await loadAgenda();
        close();
      }
    } catch (e) {
      toast(String(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="flex flex-col gap-3 p-4 rounded-[10px] border border-border bg-surface">
      <div className="grid grid-cols-[110px_1fr] items-center gap-x-4 gap-y-2.5">
        <span className="text-text-2">Nom</span>
        <input className={input} autoFocus maxLength={60} placeholder="Emploi du temps Ynov" value={name} onChange={(e) => setName(e.target.value)} />
        <span className="text-text-2">Type</span>
        <div className="flex gap-1.5">
          {(Object.keys(KINDS) as CalendarKind[]).map((k) => (
            <button key={k} onClick={() => setKind(k)} className={`h-[30px] px-3 rounded-[7px] border text-[13px] ${kind === k ? "border-accent bg-accent-soft" : "border-border text-text-2"}`}>
              {KINDS[k]}
            </button>
          ))}
          <div className="flex gap-1.5 ml-3 items-center">
            {COLORS.map((c) => (
              <button key={c} aria-label={c} onClick={() => setColor(c)} className={`w-6 h-6 rounded-full border-2 ${color === c ? "border-text" : "border-transparent"}`} style={{ background: c }} />
            ))}
          </div>
        </div>
        <span className="text-text-2">Adresse ICS</span>
        <input className={input} placeholder="https://… ou webcal://… (calendrier publié)" value={url} onChange={(e) => setUrl(e.target.value)} />
      </div>
      <div className="flex gap-2 justify-end">
        <button className={btn} onClick={close}>
          Annuler
        </button>
        <button className={btn} disabled={busy || !name.trim()} onClick={() => done(agendaAddFile(name, kind, color))}>
          Importer un fichier .ics
        </button>
        <button className={primary} disabled={busy || !name.trim() || !url.trim()} onClick={() => done(agendaAddUrl(name, url, kind, color))}>
          {busy ? "Téléchargement…" : "S'abonner"}
        </button>
      </div>
    </div>
  );
}

const REPEATS: Record<AgendaEvent["repeat"], string> = { "": "Jamais", DAILY: "Chaque jour", WEEKLY: "Chaque semaine", MONTHLY: "Chaque mois", YEARLY: "Chaque année" };

/** Nouvel événement d'une heure à `start`. */
const blankEvent = (start: Date): AgendaEvent => ({
  id: crypto.randomUUID(), title: "", location: "", start: toInput(start, false), end: toInput(new Date(+start + 3_600_000), false),
  allDay: false, kind: "ecole", repeat: "",
});

/** Note du cours dans Notes : `Cours/<matière>/<AAAA-MM-JJ>.md`, ouverte si elle existe déjà. */
const courseNote = (title: string, start: Date, end: Date, allDay: boolean, location: string) => {
  const when = start.toLocaleDateString("fr-FR", { weekday: "long", day: "numeric", month: "long", year: "numeric" }) + (allDay ? "" : ` · ${hm(start)}–${hm(end)}`);
  openOrCreateNote(`Cours/${safeName(title) || "Sans titre"}`, toInput(start, true), `# ${title}\n\n${when}${location ? ` · ${location}` : ""}\n\n`).catch((e) => toast(String(e)));
};

/** Événement d'un calendrier abonné (lecture seule) : détails et note du cours. */
function SlotCard({ x, close }: { x: Slot; close: () => void }) {
  return (
    <div className="flex items-center gap-3 p-4 rounded-[10px] border border-border bg-surface">
      <span className="w-2.5 h-2.5 rounded-full flex-none" style={{ background: x.cal.color }} />
      <div className="flex-1 min-w-0">
        <div className="font-semibold truncate">{x.title}</div>
        <div className="text-[13px] text-text-3 truncate">
          {x.start.toLocaleDateString("fr-FR", { weekday: "long", day: "numeric", month: "long" })}
          {!x.allDay && ` · ${hm(x.start)}–${hm(x.end)}`}
          {x.location && ` · ${x.location}`} · {x.cal.name} (lecture seule)
        </div>
      </div>
      <button className={btn} onClick={close}>
        Fermer
      </button>
      <button className={primary} onClick={() => (courseNote(x.title, x.start, x.end, x.allDay, x.location), close())}>
        <FileText size={14} />
        Notes du cours
      </button>
    </div>
  );
}

/** Création / modification d'un événement de l'agenda. `slot` : l'occurrence cliquée (date de la note). */
function EventForm({ initial, slot, close }: { initial: AgendaEvent; slot?: Slot; close: () => void }) {
  const exists = useApp((s) => s.agendaEvents.some((e) => e.id === initial.id));
  const projects = useApp((s) => s.projects);
  const [e, setE] = useState(initial);
  const [confirm, setConfirm] = useState(false);
  const set = (p: Partial<AgendaEvent>) => setE((x) => ({ ...x, ...p }));
  // Journée entière <-> horaire : les dates gardent leur jour
  const toggleAllDay = (allDay: boolean) =>
    set({ allDay, start: toInput(parseLocal(e.start), allDay), end: toInput(allDay ? parseLocal(e.end) : new Date(+parseLocal(e.end) + 3_600_000), allDay) });
  const valid = !!e.title.trim() && !!e.start && !!e.end && parseLocal(e.end) >= parseLocal(e.start);
  const save = () => {
    saveEvent({ ...e, title: e.title.trim(), location: e.location.trim() });
    close();
  };
  return (
    <div className="flex flex-col gap-3 p-4 rounded-[10px] border border-border bg-surface">
      <div className="grid grid-cols-[110px_1fr] items-center gap-x-4 gap-y-2.5">
        <span className="text-text-2">Titre</span>
        <input className={input} autoFocus maxLength={120} placeholder="Partiel de réseau" value={e.title} onChange={(x) => set({ title: x.target.value })} onKeyDown={(x) => x.key === "Enter" && valid && save()} />
        <span className="text-text-2">Type</span>
        <div className="flex gap-1.5">
          {(Object.keys(KINDS) as CalendarKind[]).map((k) => (
            <button key={k} onClick={() => set({ kind: k })} className={`h-[30px] px-3 rounded-[7px] border text-[13px] ${e.kind === k ? "border-accent bg-accent-soft" : "border-border text-text-2"}`}>
              {KINDS[k]}
            </button>
          ))}
        </div>
        <span className="text-text-2">Quand</span>
        <div className="flex items-center gap-2 flex-wrap">
          <input type={e.allDay ? "date" : "datetime-local"} className={input} value={e.start} onChange={(x) => set({ start: x.target.value })} />
          <span className="text-text-3">à</span>
          <input type={e.allDay ? "date" : "datetime-local"} className={input} value={e.end} onChange={(x) => set({ end: x.target.value })} />
          <label className="flex items-center gap-2 text-text-2 cursor-pointer ml-2">
            <input type="checkbox" checked={e.allDay} onChange={(x) => toggleAllDay(x.target.checked)} />
            Journée entière
          </label>
        </div>
        <span className="text-text-2">Lieu</span>
        <input className={input} maxLength={120} placeholder="Salle 204, Teams…" value={e.location} onChange={(x) => set({ location: x.target.value })} />
        <span className="text-text-2">Rendu du projet</span>
        <select className={`${input} w-fit`} value={e.projectId ?? ""} onChange={(x) => set({ projectId: x.target.value || null })}>
          <option value="">Aucun</option>
          {projects.map((p) => (
            <option key={p.id} value={p.id}>
              {p.name}
            </option>
          ))}
        </select>
        <span className="text-text-2">Répétition</span>
        <select className={`${input} w-fit`} value={e.repeat} onChange={(x) => set({ repeat: x.target.value as AgendaEvent["repeat"] })}>
          {Object.entries(REPEATS).map(([k, v]) => (
            <option key={k} value={k}>
              {v}
            </option>
          ))}
        </select>
      </div>
      <div className="flex gap-2">
        {exists &&
          (confirm ? (
            <button className={`${btn} text-red`} onClick={() => (deleteEvent(e.id), close())}>
              Supprimer {e.repeat ? "toutes les occurrences" : "l'événement"} ?
            </button>
          ) : (
            <button className={btn} onClick={() => setConfirm(true)}>
              <Trash2 size={14} />
              Supprimer
            </button>
          ))}
        {exists && (
          <button className={btn} onClick={() => (courseNote(e.title, slot?.start ?? parseLocal(e.start), slot?.end ?? parseLocal(e.end), e.allDay, e.location), close())}>
            <FileText size={14} />
            Notes
          </button>
        )}
        <div className="flex-1" />
        <button className={btn} onClick={close}>
          Annuler
        </button>
        <button className={primary} disabled={!valid} onClick={save}>
          Enregistrer
        </button>
      </div>
    </div>
  );
}

function Chip({ x, compact, open, sel }: { x: Slot; compact?: boolean; open: (x: Slot) => void; sel?: string }) {
  return (
    <div
      {...pressable((ev) => (ev.stopPropagation(), open(x)))}
      className={`rounded-[5px] px-1.5 py-0.5 text-[12px] leading-tight truncate border-l-[3px] cursor-pointer hover:brightness-125 ${x.key === sel ? "bg-accent-soft ring-1 ring-accent font-semibold" : "bg-surface-2"}`}
      style={{ borderColor: x.cal.color }}
      title={`${x.allDay ? "Journée" : `${hm(x.start)}–${hm(x.end)}`} · ${x.title}${x.location ? ` · ${x.location}` : ""}`}
    >
      {!x.allDay && !compact && <span className="text-text-3 mr-1">{hm(x.start)}</span>}
      {x.title}
    </div>
  );
}

/** `open` : modifier un événement ; `create` : nouvel événement à cette date ; `sel` : clé de l'occurrence ouverte. */
interface GridProps {
  cursor: Date;
  sel?: string;
  list: Slot[];
  open: (x: Slot) => void;
  create: (start: Date) => void;
}

function Month({ cursor, list, open, create, sel }: GridProps) {
  const s = useApp((s) => s);
  const first = startOfWeek(new Date(cursor.getFullYear(), cursor.getMonth(), 1));
  const days = Array.from({ length: 42 }, (_, i) => addDays(first, i));
  return (
    <div className="grid grid-cols-7 rounded-[10px] border border-border overflow-hidden bg-surface">
      {WEEKDAYS.map((d) => (
        <div key={d} className="px-2 py-1.5 text-[11px] font-semibold uppercase tracking-[.06em] text-text-3 border-b border-border">
          {d}
        </div>
      ))}
      {days.map((d) => {
        const day = list.filter((x) => x.start < addDays(d, 1) && x.end > d);
        const kind = dayKind(s, day, d);
        const out = d.getMonth() !== cursor.getMonth();
        return (
          <div
            key={d.toISOString()}
            onClick={() => create(new Date(d.getFullYear(), d.getMonth(), d.getDate(), 9))}
            className={`min-h-[96px] p-1.5 flex flex-col gap-1 border-b border-r border-border hover:bg-hover cursor-pointer ${out ? "opacity-45" : ""}`}
          >
            <div className="flex items-center gap-1.5">
              <span className={`text-[12.5px] font-semibold w-6 h-6 grid place-items-center rounded-full ${sameDay(d, new Date()) ? "bg-accent text-white" : "text-text-2"}`}>{d.getDate()}</span>
              {kind && kind !== "autre" && <span className={`px-1.5 rounded-[4px] text-[10.5px] font-semibold ${KIND_STYLE[kind]}`}>{KINDS[kind]}</span>}
            </div>
            {day.slice(0, 3).map((x) => (
              <Chip key={x.key} x={x} compact open={open} sel={sel} />
            ))}
            {day.length > 3 && <span className="text-[11.5px] text-text-3 px-1">+{day.length - 3}</span>}
          </div>
        );
      })}
    </div>
  );
}

function Week({ cursor, list, open, create, sel }: GridProps) {
  const s = useApp((s) => s);
  const monday = startOfWeek(cursor);
  const days = Array.from({ length: 7 }, (_, i) => addDays(monday, i));
  const hours = Array.from({ length: HOURS.to - HOURS.from }, (_, i) => HOURS.from + i);
  const top = (d: Date) => Math.max(0, (d.getHours() + d.getMinutes() / 60 - HOURS.from) * HOUR_PX);
  return (
    <div className="rounded-[10px] border border-border bg-surface overflow-hidden">
      <div className="grid grid-cols-[48px_repeat(7,1fr)] border-b border-border">
        <div />
        {days.map((d, i) => {
          const day = list.filter((x) => x.start < addDays(d, 1) && x.end > d);
          const kind = dayKind(s, day, d);
          return (
            <div key={i} className="px-2 py-1.5 flex flex-col gap-1">
              <div className={`text-[12.5px] font-semibold ${sameDay(d, new Date()) ? "text-accent" : "text-text-2"}`}>
                {WEEKDAYS[i]} {d.getDate()}
              </div>
              {kind && kind !== "autre" && <span className={`self-start px-1.5 rounded-[4px] text-[10.5px] font-semibold ${KIND_STYLE[kind]}`}>{KINDS[kind]}</span>}
              {day.filter((x) => x.allDay).map((x) => (
                <Chip key={x.key} x={x} open={open} sel={sel} />
              ))}
            </div>
          );
        })}
      </div>
      <div className="grid grid-cols-[48px_repeat(7,1fr)] relative" style={{ height: hours.length * HOUR_PX }}>
        <div>
          {hours.map((h) => (
            <div key={h} className="text-[11px] text-text-3 text-right pr-2 -mt-1.5" style={{ height: HOUR_PX }}>
              {h}h
            </div>
          ))}
        </div>
        {days.map((d, i) => (
          <div
            key={i}
            className="relative border-l border-border cursor-pointer"
            // Clic sur un créneau vide : nouvel événement à cette heure (à la demi-heure près)
            onClick={(ev) => {
              const y = ev.clientY - ev.currentTarget.getBoundingClientRect().top;
              const half = Math.floor((y / HOUR_PX) * 2);
              create(new Date(d.getFullYear(), d.getMonth(), d.getDate(), HOURS.from + Math.floor(half / 2), (half % 2) * 30));
            }}
          >
            {hours.map((h) => (
              <div key={h} className="border-t border-border/60" style={{ height: HOUR_PX }} />
            ))}
            {list
              .filter((x) => !x.allDay && sameDay(x.start, d))
              .map((x) => (
                <div
                  key={x.key}
                  {...pressable((ev) => (ev.stopPropagation(), open(x)))}
                  className={`absolute left-0.5 right-0.5 rounded-[6px] px-1.5 py-1 overflow-hidden text-[12px] leading-tight border-l-[3px] cursor-pointer hover:brightness-125 ${x.key === sel ? "ring-2 ring-accent z-10 shadow-lg" : ""}`}
                  style={{ top: top(x.start), height: Math.max(20, top(x.end) - top(x.start) - 2), borderColor: x.cal.color, background: `${x.cal.color}${x.key === sel ? "66" : "26"}` }}
                  title={`${hm(x.start)}–${hm(x.end)} · ${x.title}${x.location ? ` · ${x.location}` : ""}`}
                >
                  <div className="font-semibold truncate">{x.title}</div>
                  <div className="text-text-2 truncate">
                    {hm(x.start)}–{hm(x.end)}
                    {x.location && ` · ${x.location}`}
                  </div>
                </div>
              ))}
          </div>
        ))}
      </div>
    </div>
  );
}

/** Agenda école + entreprise (§11.2) : semaine, mois, rappels. */
export default function AgendaView({ sub }: { module: ModuleDef; sub?: string }) {
  const s = useApp((s) => s);
  const [mode, setMode] = useState<"week" | "month">("week");
  const [cursor, setCursor] = useState(() => startOfDay(sub && !sub.startsWith("rendu:") && !isNaN(+new Date(`${sub}T00:00`)) ? new Date(`${sub}T00:00`) : new Date()));
  const [adding, setAdding] = useState(false);
  // « Ajouter un rendu » depuis la fiche d'un projet : journée entière demain, liée au projet
  const [editing, setEditing] = useState<AgendaEvent | null>(() => {
    if (!sub?.startsWith("rendu:")) return null;
    const day = toInput(addDays(startOfDay(new Date()), 1), true);
    return { ...blankEvent(new Date()), title: "Rendu ", allDay: true, start: day, end: day, projectId: sub.slice(6) };
  });
  const [slot, setSlot] = useState<Slot | null>(null);
  const [viewing, setViewing] = useState<Slot | null>(null);
  const [confirm, setConfirm] = useState<string | null>(null);
  const calendars = s.agenda?.calendars ?? [];

  const range = mode === "week" ? [startOfWeek(cursor), addDays(startOfWeek(cursor), 7)] : [startOfWeek(new Date(cursor.getFullYear(), cursor.getMonth(), 1)), addDays(startOfWeek(new Date(cursor.getFullYear(), cursor.getMonth(), 1)), 42)];
  const list = useMemo(() => slots(s, range[0], range[1]), [s.agenda, s.agendaEvents, +range[0], +range[1]]);
  // Événement de Ruche : modifiable ; calendrier abonné : lecture seule
  const open = (x: Slot) => {
    const e = ownEvent(s, x);
    setSlot(x);
    setViewing(e ? null : x);
    setEditing(e);
  };
  // Occurrence dont la fiche est ouverte : mise en évidence dans la grille
  const sel = editing || viewing ? slot?.key : undefined;
  const create = (start: Date) => (setSlot(null), setViewing(null), setEditing(blankEvent(start)));
  const move = (n: number) => setCursor((c) => (mode === "week" ? addDays(c, 7 * n) : new Date(c.getFullYear(), c.getMonth() + n, 1)));
  const label =
    mode === "week"
      ? `Semaine du ${startOfWeek(cursor).toLocaleDateString("fr-FR", { day: "numeric", month: "long" })}`
      : cursor.toLocaleDateString("fr-FR", { month: "long", year: "numeric" });

  const remove = (id: string) =>
    agendaRemove(id).then(
      () => (setConfirm(null), loadAgenda()),
      (e) => toast(String(e)),
    );

  return (
    <div className="flex flex-col gap-4">
      <div className="flex items-center gap-2 flex-wrap">
        <h1 className="text-[26px] font-bold tracking-[-0.02em] mr-3">Agenda</h1>
        <button className={iconBtn} title="Précédent" onClick={() => move(-1)}>
          <ChevronLeft size={16} />
        </button>
        <button className={btn} onClick={() => setCursor(startOfDay(new Date()))}>
          Aujourd'hui
        </button>
        <button className={iconBtn} title="Suivant" onClick={() => move(1)}>
          <ChevronRight size={16} />
        </button>
        <span className="font-semibold capitalize ml-2 flex-1">{label}</span>
        <div className="flex gap-1.5">
          {(["week", "month"] as const).map((m) => (
            <button key={m} onClick={() => setMode(m)} className={`h-[34px] px-3.5 rounded-[8px] border font-medium ${mode === m ? "bg-surface-2 border-border-strong" : "border-border text-text-2"}`}>
              {m === "week" ? "Semaine" : "Mois"}
            </button>
          ))}
        </div>
        <button className={iconBtn} title="Retélécharger les calendriers" onClick={() => loadAgenda(true).then(() => toast("Agenda à jour"))}>
          <RefreshCw size={15} />
        </button>
        <button className={btn} title="S'abonner à un calendrier ICS ou importer un fichier .ics" onClick={() => setAdding(true)}>
          <CalendarPlus size={15} />
          Calendrier
        </button>
        <button className={primary} onClick={() => create(new Date(new Date().setMinutes(0, 0, 0) + 3_600_000))}>
          <Plus size={15} />
          Nouvel événement
        </button>
      </div>

      {adding && <AddCalendar close={() => setAdding(false)} />}
      {editing && <EventForm key={`${editing.id}${slot?.key}`} initial={editing} slot={slot ?? undefined} close={() => setEditing(null)} />}
      {viewing && <SlotCard key={viewing.key} x={viewing} close={() => setViewing(null)} />}

      <div className="flex flex-wrap items-center gap-2 text-[13px]">
        {calendars.map((c) => (
          <span key={c.id} className="group h-[30px] inline-flex items-center gap-2 pl-2.5 pr-1 rounded-[7px] border border-border bg-surface">
            <span className="w-2.5 h-2.5 rounded-full" style={{ background: c.color }} />
            {c.name}
            <span className="text-text-3">{KINDS[c.kind]}</span>
            {confirm === c.id ? (
              <button className="px-1.5 text-red font-semibold" onClick={() => remove(c.id)}>
                Retirer ?
              </button>
            ) : (
              <button className="w-6 h-6 grid place-items-center rounded-[5px] text-text-3 opacity-0 group-hover:opacity-100 hover:text-text" title="Retirer" onClick={() => setConfirm(c.id)}>
                <Trash2 size={13} />
              </button>
            )}
          </span>
        ))}
        <div className="flex-1" />
        <label className="flex items-center gap-2 text-text-2">
          Rappel
          <select className={`${input} h-[30px]`} value={s.agendaReminder} onChange={(e) => setState({ agendaReminder: Number(e.target.value) })}>
            {[0, 5, 10, 15, 30, 60].map((m) => (
              <option key={m} value={m}>
                {m ? `${m} min avant` : "Aucun"}
              </option>
            ))}
          </select>
        </label>
        <label className="flex items-center gap-2 text-text-2 cursor-pointer" title="Jours de semaine sans cours affichés en « Entreprise »">
          <input type="checkbox" checked={s.agendaAlternance} onChange={(e) => setState({ agendaAlternance: e.target.checked })} />
          Alternance
        </label>
      </div>

      {mode === "week" ? <Week cursor={cursor} list={list} open={open} create={create} sel={sel} /> : <Month cursor={cursor} list={list} open={open} create={create} sel={sel} />}
      {!calendars.length && (
        <p className="text-[13px] text-text-3">
          Clique sur un créneau pour ajouter un événement. Ton emploi du temps peut aussi s'afficher ici : bouton « Calendrier », avec l'adresse ICS d'un
          calendrier publié (Outlook : Paramètres &gt; Calendrier &gt; Calendriers partagés &gt; Publier un calendrier) ou un fichier .ics.
        </p>
      )}
    </div>
  );
}

/** Bloc de l'accueil : prochains cours (14 jours). */
export function NextClassesWidget() {
  const agenda = useApp((s) => s.agenda);
  const agendaEvents = useApp((s) => s.agendaEvents);
  const now = new Date();
  const next = useMemo(
    () => slots({ agenda, agendaEvents }, now, addDays(now, 14)).filter((x) => x.end > now).slice(0, 5),
    [agenda, agendaEvents, Math.floor(+now / 60_000)],
  );
  if (!next.length) return <p className="text-text-3 text-[13px]">Rien de prévu dans les 14 prochains jours.</p>;
  return (
    <div className="flex flex-col gap-2">
      {next.map((x) => (
        <div key={x.key} className="flex items-center gap-3">
          <span className="w-1 self-stretch rounded-full" style={{ background: x.cal.color }} />
          <div className="w-[86px] flex-none text-[12.5px] text-text-2">
            <div className="capitalize">{sameDay(x.start, now) ? "Aujourd'hui" : x.start.toLocaleDateString("fr-FR", { weekday: "short", day: "numeric" })}</div>
            <div>{x.allDay ? "Journée" : hm(x.start)}</div>
          </div>
          <div className="min-w-0">
            <div className="font-medium truncate">{x.title}</div>
            {x.location && (
              <div className="flex items-center gap-1 text-[12.5px] text-text-3 truncate">
                <MapPin size={11} />
                {x.location}
              </div>
            )}
          </div>
        </div>
      ))}
    </div>
  );
}
