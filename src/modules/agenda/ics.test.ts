// Répétitions de l'agenda. Lancer : npm test.
import assert from "node:assert/strict";
import { test } from "node:test";
import { occurrences, parseIcs } from "./ics.ts";

const cal = (start: string, rrule: string) =>
  parseIcs(["BEGIN:VCALENDAR", "BEGIN:VEVENT", "UID:a", "SUMMARY:Rendu", `DTSTART:${start}`, `RRULE:${rrule}`, "END:VEVENT", "END:VCALENDAR"].join("\r\n"));

test("un mensuel du 31 saute les mois sans 31", () => {
  const days = occurrences(cal("20260131T090000", "FREQ=MONTHLY;COUNT=4"), new Date(2026, 0, 1), new Date(2027, 0, 1)).map((o) => [o.start.getMonth() + 1, o.start.getDate()]);
  assert.deepEqual(days, [[1, 31], [3, 31], [5, 31], [7, 31]]);
});

test("un annuel du 29 février saute les années normales", () => {
  const years = occurrences(cal("20240229T090000", "FREQ=YEARLY;COUNT=2"), new Date(2024, 0, 1), new Date(2030, 0, 1)).map((o) => o.start.getFullYear());
  assert.deepEqual(years, [2024, 2028]);
});
