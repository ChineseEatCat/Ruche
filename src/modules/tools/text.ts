/** Outils texte (comparaison, conversions JSON / YAML / CSV), calculés dans l'app. */

// ---------- Comparaison ligne à ligne ----------

export interface DiffLine {
  kind: " " | "-" | "+";
  text: string;
  /** Numéro de ligne dans le texte de gauche (`-` et ` `) ou de droite (`+` et ` `). */
  a?: number;
  b?: number;
}

/** Diff par plus longue sous-suite commune. null : textes trop longs (plus de 16 millions de cases à comparer). */
export function diffLines(left: string, right: string): DiffLine[] | null {
  const a = left.split(/\r?\n/);
  const b = right.split(/\r?\n/);
  let start = 0;
  while (start < a.length && start < b.length && a[start] === b[start]) start++;
  let endA = a.length;
  let endB = b.length;
  while (endA > start && endB > start && a[endA - 1] === b[endB - 1]) {
    endA--;
    endB--;
  }
  const n = endA - start;
  const m = endB - start;
  if (n * m > 16_000_000) return null;
  // lcs[i][j] : longueur commune de a[start+i..endA] et b[start+j..endB]
  const w = m + 1;
  const lcs = new Uint32Array((n + 1) * w);
  for (let i = n - 1; i >= 0; i--)
    for (let j = m - 1; j >= 0; j--)
      lcs[i * w + j] = a[start + i] === b[start + j] ? lcs[(i + 1) * w + j + 1] + 1 : Math.max(lcs[(i + 1) * w + j], lcs[i * w + j + 1]);

  const out: DiffLine[] = [];
  for (let k = 0; k < start; k++) out.push({ kind: " ", text: a[k], a: k + 1, b: k + 1 });
  let i = 0;
  let j = 0;
  while (i < n || j < m) {
    if (i < n && j < m && a[start + i] === b[start + j]) {
      out.push({ kind: " ", text: a[start + i], a: start + i + 1, b: start + j + 1 });
      i++;
      j++;
    } else if (i < n && (j === m || lcs[(i + 1) * w + j] >= lcs[i * w + j + 1])) {
      // suppression avant ajout, comme git diff
      out.push({ kind: "-", text: a[start + i], a: start + i + 1 });
      i++;
    } else {
      out.push({ kind: "+", text: b[start + j], b: start + j + 1 });
      j++;
    }
  }
  for (let k = 0; k < a.length - endA; k++) out.push({ kind: " ", text: a[endA + k], a: endA + k + 1, b: endB + k + 1 });
  return out;
}

// ---------- JSON vers YAML ----------

const isBox = (v: unknown): v is object => v !== null && typeof v === "object" && Object.keys(v).length > 0;

/** Chaîne écrite telle quelle si YAML ne peut pas la lire autrement (nombre, booléen, caractère spécial…). */
const plain = (s: string) =>
  s !== "" && !/^[\s\-?:,[\]{}#&*!|>'"%@`]|[:#]\s|:$|\s$|[\n\r\t]/.test(s) && !/^(true|false|null|yes|no|on|off|y|n|~)$/i.test(s) && !/^[-+.]?\d/.test(s);

function scalar(v: unknown): string {
  if (v === null || v === undefined) return "null";
  if (typeof v === "string") return plain(v) ? v : JSON.stringify(v);
  if (typeof v === "object") return Array.isArray(v) ? "[]" : "{}";
  return String(v);
}

function yamlBlock(v: object, ind: string): string {
  const list = Array.isArray(v);
  return Object.entries(v)
    .map(([k, x]) => {
      const head = list ? `${ind}-` : `${ind}${scalar(k)}:`;
      if (!isBox(x)) return `${head} ${scalar(x)}`;
      const inner = yamlBlock(x, `${ind}  `);
      return list ? `${head} ${inner.slice(ind.length + 2)}` : `${head}\n${inner}`;
    })
    .join("\n");
}

export const toYaml = (v: unknown) => (isBox(v) ? yamlBlock(v, "") : scalar(v)) + "\n";

// ---------- CSV ----------

/** Tableau d'objets (ou de tableaux) vers CSV ; colonnes : toutes les clés, dans l'ordre d'apparition. */
export function toCsv(v: unknown, sep: string): string {
  if (!Array.isArray(v)) throw new Error("Il faut un tableau JSON : [ {…}, {…} ]");
  const cell = (x: unknown) => {
    const s = x === null || x === undefined ? "" : typeof x === "object" ? JSON.stringify(x) : String(x);
    return s.includes(sep) || /["\r\n]|^\s|\s$/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
  };
  if (v.every(Array.isArray)) return v.map((row: unknown[]) => row.map(cell).join(sep)).join("\r\n") + "\r\n";
  const cols: string[] = [];
  for (const row of v) for (const k of Object.keys(row ?? {})) if (!cols.includes(k)) cols.push(k);
  return [cols.map(cell).join(sep), ...v.map((row) => cols.map((c) => cell(row?.[c])).join(sep))].join("\r\n") + "\r\n";
}

/** Séparateur le plus présent dans la première ligne : `;` (Excel en français), `,` ou tabulation. */
export const guessSep = (text: string) => {
  const first = text.split(/\r?\n/, 1)[0];
  return [";", ",", "\t"].reduce((best, s) => (first.split(s).length > first.split(best).length ? s : best), ",");
};

function parseCsv(text: string, sep: string): string[][] {
  const rows: string[][] = [];
  let row: string[] = [];
  let cell = "";
  let quoted = false;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (quoted) {
      if (c === '"' && text[i + 1] === '"') {
        cell += '"';
        i++;
      } else if (c === '"') quoted = false;
      else cell += c;
    } else if (c === '"' && cell === "") quoted = true;
    else if (c === sep) {
      row.push(cell);
      cell = "";
    } else if (c === "\n" || c === "\r") {
      if (c === "\r" && text[i + 1] === "\n") i++;
      row.push(cell);
      rows.push(row);
      row = [];
      cell = "";
    } else cell += c;
  }
  if (cell !== "" || row.length) rows.push([...row, cell]);
  return rows.filter((r) => r.length > 1 || r[0] !== "");
}

/** CSV avec ligne d'en-tête vers tableau d'objets ; nombres et booléens convertis. */
export function fromCsv(text: string, sep: string): Record<string, unknown>[] {
  const [head, ...rows] = parseCsv(text, sep);
  if (!head) return [];
  const value = (s: string) => (/^-?(0|[1-9]\d*)(\.\d+)?$/.test(s) ? Number(s) : s === "true" ? true : s === "false" ? false : s);
  return rows.map((r) => Object.fromEntries(head.map((h, i) => [h, value(r[i] ?? "")])));
}
