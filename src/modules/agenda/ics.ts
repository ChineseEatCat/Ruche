/** Lecture des calendriers ICS (RFC 5545) : événements simples et répétitions courantes d'un emploi du temps. */

export interface IcsEvent {
  uid: string;
  title: string;
  location: string;
  start: Date;
  /** Durée en ms. */
  duration: number;
  allDay: boolean;
  rrule: Record<string, string> | null;
  /** Occurrences supprimées (EXDATE), en ms. */
  exdates: number[];
  /** Occurrence remplacée par cet événement (RECURRENCE-ID), en ms. */
  recurrenceId: number | null;
}

export interface Occurrence {
  key: string;
  title: string;
  location: string;
  start: Date;
  end: Date;
  allDay: boolean;
}

const unescape = (v: string) => v.replace(/\\n/gi, "\n").replace(/\\([,;\\])/g, "$1");

/**
 * `20261119T090000Z` (UTC), `20261119T090000` (heure locale ou TZID), `20261119` (journée entière).
 * ponytail: un TZID est lu comme l'heure locale du PC ; juste pour un emploi du temps dans le même fuseau.
 */
export function parseDate(value: string, allDayParam = false): { date: Date; allDay: boolean } | null {
  const d = /^(\d{4})(\d{2})(\d{2})$/.exec(value);
  if (d || allDayParam) {
    const m = d ?? /^(\d{4})(\d{2})(\d{2})/.exec(value);
    if (!m) return null;
    return { date: new Date(+m[1], +m[2] - 1, +m[3]), allDay: true };
  }
  const t = /^(\d{4})(\d{2})(\d{2})T(\d{2})(\d{2})(\d{2})(Z?)$/.exec(value);
  if (!t) return null;
  const [y, mo, da, h, mi, s] = t.slice(1, 7).map(Number);
  return { date: t[7] ? new Date(Date.UTC(y, mo - 1, da, h, mi, s)) : new Date(y, mo - 1, da, h, mi, s), allDay: false };
}

/** `PT1H30M`, `P1D` → ms. */
function parseDuration(v: string): number {
  const m = /^-?P(?:(\d+)W)?(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?(?:(\d+)S)?)?$/.exec(v);
  if (!m) return 0;
  const [w, d, h, mi, s] = m.slice(1).map((x) => Number(x ?? 0));
  return ((((w * 7 + d) * 24 + h) * 60 + mi) * 60 + s) * 1000;
}

export function parseIcs(text: string): IcsEvent[] {
  const lines = text.replace(/\r?\n[ \t]/g, "").split(/\r?\n/);
  const out: IcsEvent[] = [];
  let cur: Record<string, { value: string; params: string }[]> | null = null;
  for (const line of lines) {
    if (line === "BEGIN:VEVENT") cur = {};
    else if (line === "END:VEVENT" && cur) {
      const ev = toEvent(cur);
      if (ev) out.push(ev);
      cur = null;
    } else if (cur) {
      const m = /^([A-Za-z-]+)((?:;[^:]*)?):(.*)$/.exec(line);
      if (m) (cur[m[1].toUpperCase()] ??= []).push({ params: m[2], value: m[3] });
    }
  }
  return out;
}

function toEvent(p: Record<string, { value: string; params: string }[]>): IcsEvent | null {
  const get = (k: string) => p[k]?.[0];
  if (get("STATUS")?.value.toUpperCase() === "CANCELLED") return null;
  const dt = get("DTSTART");
  const start = dt && parseDate(dt.value, /VALUE=DATE(?!-)/i.test(dt.params));
  if (!start) return null;
  const endRaw = get("DTEND");
  const end = endRaw && parseDate(endRaw.value, /VALUE=DATE(?!-)/i.test(endRaw.params));
  const duration = end
    ? Math.max(0, end.date.getTime() - start.date.getTime())
    : get("DURATION")
      ? parseDuration(get("DURATION")!.value)
      : start.allDay
        ? 86_400_000
        : 0;
  const rr = get("RRULE");
  const rrule = rr ? Object.fromEntries(rr.value.split(";").map((kv) => kv.split("=") as [string, string])) : null;
  const exdates = (p.EXDATE ?? []).flatMap((x) => x.value.split(",").flatMap((v) => parseDate(v, /VALUE=DATE(?!-)/i.test(x.params))?.date.getTime() ?? []));
  const rid = get("RECURRENCE-ID");
  return {
    uid: get("UID")?.value ?? crypto.randomUUID(),
    title: unescape(get("SUMMARY")?.value ?? "(sans titre)"),
    location: unescape(get("LOCATION")?.value ?? ""),
    start: start.date,
    duration,
    allDay: start.allDay,
    rrule,
    exdates,
    recurrenceId: rid ? (parseDate(rid.value, /VALUE=DATE(?!-)/i.test(rid.params))?.date.getTime() ?? null) : null,
  };
}

const DAYS = ["SU", "MO", "TU", "WE", "TH", "FR", "SA"];

/** Débuts des occurrences d'un événement répété, jusqu'à `to` (au plus 3000 générées). */
function starts(ev: IcsEvent, to: Date): Date[] {
  const r = ev.rrule!;
  const freq = r.FREQ;
  const interval = Math.max(1, Number(r.INTERVAL ?? 1));
  const count = r.COUNT ? Number(r.COUNT) : Infinity;
  const until = r.UNTIL ? (parseDate(r.UNTIL)?.date.getTime() ?? Infinity) : Infinity;
  const limit = Math.min(until, to.getTime());
  const s = ev.start;
  // Recomposée en heure locale : l'heure du cours ne bouge pas aux changements d'heure
  const at = (y: number, m: number, d: number) => new Date(y, m, d, s.getHours(), s.getMinutes(), s.getSeconds());
  const byDay = (r.BYDAY ?? "").split(",").map((x) => DAYS.indexOf(x.slice(-2))).filter((x) => x >= 0);
  const out: Date[] = [];
  for (let i = 0, n = 0; i < 3000 && n < count; i++) {
    let batch: Date[];
    if (freq === "DAILY") batch = [at(s.getFullYear(), s.getMonth(), s.getDate() + i * interval)];
    else if (freq === "WEEKLY") {
      // Semaine i : du lundi au dimanche, jours demandés (ou celui du premier cours)
      const monday = s.getDate() - ((s.getDay() + 6) % 7) + i * 7 * interval;
      const days = byDay.length ? byDay : [s.getDay()];
      batch = days.map((d) => at(s.getFullYear(), s.getMonth(), monday + ((d + 6) % 7))).sort((a, b) => +a - +b);
    } else if (freq === "MONTHLY") batch = [at(s.getFullYear(), s.getMonth() + i * interval, s.getDate())];
    else if (freq === "YEARLY") batch = [at(s.getFullYear() + i * interval, s.getMonth(), s.getDate())];
    else return [s];
    for (const d of batch) {
      // 31 en février, 29 février d'une année normale : date inexistante, sautée (RFC 5545)
      if (d < s || ((freq === "MONTHLY" || freq === "YEARLY") && d.getDate() !== s.getDate())) continue;
      if (d.getTime() > limit || n >= count) return out;
      out.push(d);
      n++;
    }
  }
  return out;
}

/** Occurrences qui touchent [from, to[, triées. */
export function occurrences(events: IcsEvent[], from: Date, to: Date): Occurrence[] {
  // Occurrences déplacées ou modifiées : remplacées par leur événement RECURRENCE-ID
  const moved = new Set(events.filter((e) => e.recurrenceId !== null).map((e) => `${e.uid}@${e.recurrenceId}`));
  const out: Occurrence[] = [];
  for (const ev of events) {
    const list = ev.rrule && ev.recurrenceId === null ? starts(ev, to) : [ev.start];
    for (const start of list) {
      const t = start.getTime();
      if (ev.rrule && ev.recurrenceId === null && (ev.exdates.includes(t) || moved.has(`${ev.uid}@${t}`))) continue;
      const end = new Date(t + ev.duration);
      if (end <= from || start >= to) continue;
      out.push({ key: `${ev.uid}@${t}`, title: ev.title, location: ev.location, start, end, allDay: ev.allDay });
    }
  }
  return out.sort((a, b) => +a.start - +b.start);
}
