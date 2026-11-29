import { useEffect, useMemo, useState, type ReactNode } from "react";
import { ArrowLeftRight, Binary, Braces, Diff, Globe, DatabaseZap, HardDrive, Route, Stethoscope, Clock, Copy, Fingerprint, Hash, KeyRound, Link, Palette, QrCode as QrIcon, Regex, ShieldCheck, type LucideIcon } from "lucide-react";
import QrCode from "../../components/QrCode";
import ColorTool from "./ColorTool";
import FakeDataTool from "./FakeDataTool";
import DoctorTool from "./DoctorTool";
import CleanupTool from "./CleanupTool";
import PathTool from "./PathTool";
import ApiTool from "./ApiTool";
import { ConvertTool, DiffTool } from "./TextTools";
import { toast } from "../../lib/store";

/** Outils de dev intégrés : tout est calculé dans l'app, rien n'est envoyé en ligne. */

const area = "w-full min-h-[140px] p-3 rounded-[8px] border border-border bg-bg font-mono text-[13px] text-text outline-none focus:border-border-strong resize-y";
const input = "h-[34px] px-3 rounded-[8px] border border-border bg-bg text-text outline-none focus:border-border-strong min-w-0";
const btn = "h-[32px] inline-flex items-center gap-2 px-3 rounded-[7px] font-medium border border-border bg-surface text-text hover:bg-surface-2";
const seg = (on: boolean) => `h-[30px] px-3 rounded-[7px] border text-[13px] ${on ? "border-accent bg-accent-soft text-text" : "border-border text-text-2 hover:text-text"}`;

const copy = (text: string) => navigator.clipboard.writeText(text).then(() => toast("Copié"), () => toast("Copie impossible"));

/** Résultat en lecture seule avec bouton Copier ; `error` en rouge. */
function Out({ value, error, label }: { value: string; error?: string | null; label?: string }) {
  return (
    <div className="flex flex-col gap-1.5">
      {label && <span className="text-[11px] font-semibold uppercase tracking-[.06em] text-text-3">{label}</span>}
      <div className="relative">
        <pre className={`min-h-[44px] max-h-[420px] overflow-auto p-3 pr-12 rounded-[8px] border border-border bg-surface font-mono text-[13px] whitespace-pre-wrap break-all select-text ${error ? "text-red" : "text-text"}`}>
          {error ?? (value || " ")}
        </pre>
        {!error && value && (
          <button className="absolute top-2 right-2 w-7 h-7 grid place-items-center rounded-[6px] text-text-3 hover:bg-surface-2 hover:text-text" title="Copier" onClick={() => copy(value)}>
            <Copy size={14} />
          </button>
        )}
      </div>
    </div>
  );
}

// ---------- Encodages ----------

function toBase64(s: string, url = false) {
  let bin = "";
  for (const b of new TextEncoder().encode(s)) bin += String.fromCharCode(b);
  const b64 = btoa(bin);
  return url ? b64.replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "") : b64;
}

function fromBase64(s: string) {
  const clean = s.trim().replace(/-/g, "+").replace(/_/g, "/").replace(/\s/g, "");
  const padded = clean + "=".repeat((4 - (clean.length % 4)) % 4);
  return new TextDecoder("utf-8", { fatal: true }).decode(Uint8Array.from(atob(padded), (c) => c.charCodeAt(0)));
}

/** Calcul qui peut échouer : [résultat, erreur]. */
function attempt(fn: () => string): [string, string | null] {
  try {
    return [fn(), null];
  } catch (e) {
    return ["", e instanceof Error ? e.message : String(e)];
  }
}

// ---------- Outils ----------

function JsonTool() {
  const [text, setText] = useState("");
  const [indent, setIndent] = useState<0 | 2 | 4>(2);
  const [out, err] = useMemo(() => (text.trim() ? attempt(() => JSON.stringify(JSON.parse(text), null, indent)) : ["", null]), [text, indent]);
  return (
    <>
      <textarea className={area} placeholder='{"nom": "Ruche"}' value={text} onChange={(e) => setText(e.target.value)} spellCheck={false} />
      <div className="flex gap-1.5">
        <button className={seg(indent === 2)} onClick={() => setIndent(2)}>Indenté (2)</button>
        <button className={seg(indent === 4)} onClick={() => setIndent(4)}>Indenté (4)</button>
        <button className={seg(indent === 0)} onClick={() => setIndent(0)}>Minifié</button>
      </div>
      <Out value={out} error={err && `JSON invalide : ${err}`} />
    </>
  );
}

function EncodeTool({ kind }: { kind: "base64" | "url" }) {
  const [text, setText] = useState("");
  const [decode, setDecode] = useState(false);
  const [out, err] = useMemo(() => {
    if (!text) return ["", null];
    if (kind === "url") return attempt(() => (decode ? decodeURIComponent(text) : encodeURIComponent(text)));
    return attempt(() => (decode ? fromBase64(text) : toBase64(text)));
  }, [text, decode, kind]);
  return (
    <>
      <div className="flex gap-1.5">
        <button className={seg(!decode)} onClick={() => setDecode(false)}>Encoder</button>
        <button className={seg(decode)} onClick={() => setDecode(true)}>Décoder</button>
      </div>
      <textarea className={area} value={text} onChange={(e) => setText(e.target.value)} spellCheck={false} />
      <Out value={out} error={err && `Entrée invalide : ${err}`} />
    </>
  );
}

function JwtTool() {
  const [token, setToken] = useState("");
  const parts = token.trim().split(".");
  const [header, hErr] = useMemo(() => (token.trim() ? attempt(() => JSON.stringify(JSON.parse(fromBase64(parts[0])), null, 2)) : ["", null]), [token]);
  const [payload, pErr] = useMemo(() => (parts.length > 1 ? attempt(() => JSON.stringify(JSON.parse(fromBase64(parts[1])), null, 2)) : ["", null]), [token]);
  const claims = useMemo(() => (payload ? (JSON.parse(payload) as Record<string, unknown>) : null), [payload]);
  const date = (k: string) => (claims && typeof claims[k] === "number" ? new Date((claims[k] as number) * 1000) : null);
  const exp = date("exp");
  return (
    <>
      <textarea className={area} placeholder="eyJhbGciOi…" value={token} onChange={(e) => setToken(e.target.value)} spellCheck={false} />
      <p className="text-[12.5px] text-text-3">Décodage seulement : la signature n'est pas vérifiée.</p>
      {exp && (
        <p className={`text-[13px] ${exp < new Date() ? "text-red" : "text-green"}`}>
          {exp < new Date() ? "Expiré" : "Valide jusqu'au"} {exp.toLocaleString("fr-FR")}
          {date("iat") && <span className="text-text-3"> · émis le {date("iat")!.toLocaleString("fr-FR")}</span>}
        </p>
      )}
      <div className="grid grid-cols-2 gap-3">
        <Out label="En-tête" value={header} error={hErr && "En-tête illisible"} />
        <Out label="Contenu" value={payload} error={pErr && "Contenu illisible"} />
      </div>
    </>
  );
}

function RegexTool() {
  const [pattern, setPattern] = useState("");
  const [flags, setFlags] = useState("g");
  const [text, setText] = useState("");
  const result = useMemo(() => {
    if (!pattern) return null;
    try {
      const re = new RegExp(pattern, flags.includes("g") ? flags : flags + "g");
      return { matches: [...text.matchAll(re)].slice(0, 500) };
    } catch (e) {
      return { error: (e as Error).message };
    }
  }, [pattern, flags, text]);
  return (
    <>
      <div className="flex gap-2 items-center font-mono">
        <span className="text-text-3">/</span>
        <input className={`${input} flex-1 font-mono`} placeholder="(\d{4})-(\d{2})" value={pattern} onChange={(e) => setPattern(e.target.value)} spellCheck={false} />
        <span className="text-text-3">/</span>
        <input className={`${input} w-[90px] font-mono`} value={flags} onChange={(e) => setFlags(e.target.value.replace(/[^dgimsuy]/g, ""))} title="Options : g i m s u y d" />
      </div>
      <textarea className={area} placeholder="Texte à tester" value={text} onChange={(e) => setText(e.target.value)} spellCheck={false} />
      {result && "error" in result && <Out value="" error={`Expression invalide : ${result.error}`} />}
      {result && "matches" in result && (
        <div className="flex flex-col gap-1.5">
          <span className="text-[13px] text-text-2">{result.matches!.length} correspondance{result.matches!.length > 1 ? "s" : ""}</span>
          {result.matches!.map((m, i) => (
            <div key={i} className="px-3 py-1.5 rounded-[7px] border border-border bg-surface font-mono text-[12.5px] select-text">
              <span className="text-text-3">#{i + 1} · {m.index}</span> <span className="text-accent">{m[0] || "(vide)"}</span>
              {m.slice(1).map((g, j) => (
                <span key={j} className="text-text-2"> · ${j + 1} = {g ?? "∅"}</span>
              ))}
            </div>
          ))}
        </div>
      )}
    </>
  );
}

function HashTool() {
  const [text, setText] = useState("");
  const [hashes, setHashes] = useState<[string, string][]>([]);
  useEffect(() => {
    let live = true;
    const data = new TextEncoder().encode(text);
    Promise.all(
      (["SHA-1", "SHA-256", "SHA-512"] as const).map(async (alg) => {
        const buf = await crypto.subtle.digest(alg, data);
        return [alg, [...new Uint8Array(buf)].map((b) => b.toString(16).padStart(2, "0")).join("")] as [string, string];
      }),
    ).then((h) => live && setHashes(h));
    return () => {
      live = false;
    };
  }, [text]);
  return (
    <>
      <textarea className={area} value={text} onChange={(e) => setText(e.target.value)} spellCheck={false} />
      {hashes.map(([alg, h]) => (
        <Out key={alg} label={alg} value={h} />
      ))}
    </>
  );
}

function UuidTool() {
  const [list, setList] = useState(() => [crypto.randomUUID()]);
  return (
    <>
      <div className="flex gap-2">
        <button className={btn} onClick={() => setList([crypto.randomUUID()])}>Générer 1</button>
        <button className={btn} onClick={() => setList(Array.from({ length: 10 }, () => crypto.randomUUID()))}>Générer 10</button>
      </div>
      <Out value={list.join("\n")} />
    </>
  );
}

function TimestampTool() {
  const [value, setValue] = useState(() => String(Math.floor(Date.now() / 1000)));
  const date = useMemo(() => {
    const v = value.trim();
    if (/^-?\d+$/.test(v)) return new Date(v.length > 11 ? Number(v) : Number(v) * 1000); // ms au-delà de 11 chiffres
    const d = new Date(v);
    return isNaN(+d) ? null : d;
  }, [value]);
  return (
    <>
      <div className="flex gap-2">
        <input className={`${input} flex-1 font-mono`} placeholder="1763550000, 1763550000000 ou 2026-11-19T09:00" value={value} onChange={(e) => setValue(e.target.value)} />
        <button className={btn} onClick={() => setValue(String(Math.floor(Date.now() / 1000)))}>Maintenant</button>
      </div>
      {date ? (
        <div className="grid grid-cols-2 gap-3">
          <Out label="Heure locale" value={date.toLocaleString("fr-FR", { dateStyle: "full", timeStyle: "medium" })} />
          <Out label="ISO 8601 (UTC)" value={date.toISOString()} />
          <Out label="Unix (secondes)" value={String(Math.floor(+date / 1000))} />
          <Out label="Unix (millisecondes)" value={String(+date)} />
        </div>
      ) : (
        <Out value="" error="Date ou timestamp non reconnu" />
      )}
    </>
  );
}

const SETS = { lower: "abcdefghijkmnopqrstuvwxyz", upper: "ABCDEFGHJKLMNPQRSTUVWXYZ", digits: "23456789", symbols: "!@#$%&*-_=+?" };

function PasswordTool() {
  const [length, setLength] = useState(20);
  const [symbols, setSymbols] = useState(true);
  const [seed, setSeed] = useState(0);
  const password = useMemo(() => {
    const chars = SETS.lower + SETS.upper + SETS.digits + (symbols ? SETS.symbols : "");
    // Rejet des valeurs au-delà du dernier multiple : tirage uniforme
    const max = 256 - (256 % chars.length);
    let out = "";
    while (out.length < length) {
      for (const b of crypto.getRandomValues(new Uint8Array(length * 2))) if (b < max && out.length < length) out += chars[b % chars.length];
    }
    return out;
  }, [length, symbols, seed]);
  return (
    <>
      <div className="flex items-center gap-4 flex-wrap">
        <label className="flex items-center gap-2 text-text-2">
          Longueur
          <input type="range" min={8} max={64} value={length} onChange={(e) => setLength(Number(e.target.value))} />
          <span className="w-6 text-text">{length}</span>
        </label>
        <label className="flex items-center gap-2 text-text-2 cursor-pointer">
          <input type="checkbox" checked={symbols} onChange={(e) => setSymbols(e.target.checked)} />
          Symboles
        </label>
        <button className={btn} onClick={() => setSeed((x) => x + 1)}>Nouveau</button>
      </div>
      <Out value={password} />
      <p className="text-[12.5px] text-text-3">Généré sur ce PC (aléatoire cryptographique), jamais enregistré.</p>
    </>
  );
}

function QrTool() {
  const [text, setText] = useState("");
  return (
    <>
      <textarea className={area} placeholder="https://… ou n'importe quel texte" value={text} onChange={(e) => setText(e.target.value)} spellCheck={false} />
      <QrCode text={text} size={240} />
      <p className="text-[12.5px] text-text-3">Scanne-le avec ton téléphone, par exemple pour ouvrir un projet partagé sur Internet.</p>
    </>
  );
}

const TOOLS: { id: string; name: string; icon: LucideIcon; view: () => ReactNode }[] = [
  { id: "json", name: "JSON", icon: Braces, view: () => <JsonTool /> },
  { id: "convert", name: "JSON, YAML, CSV", icon: ArrowLeftRight, view: () => <ConvertTool /> },
  { id: "diff", name: "Comparer deux textes", icon: Diff, view: () => <DiffTool /> },
  { id: "base64", name: "Base64", icon: Binary, view: () => <EncodeTool key="b64" kind="base64" /> },
  { id: "url", name: "Encodage d'URL", icon: Link, view: () => <EncodeTool key="url" kind="url" /> },
  { id: "api", name: "Testeur d'API", icon: Globe, view: () => <ApiTool /> },
  { id: "jwt", name: "JWT", icon: ShieldCheck, view: () => <JwtTool /> },
  { id: "regex", name: "Expressions régulières", icon: Regex, view: () => <RegexTool /> },
  { id: "hash", name: "Hash (SHA)", icon: Hash, view: () => <HashTool /> },
  { id: "uuid", name: "UUID", icon: Fingerprint, view: () => <UuidTool /> },
  { id: "time", name: "Timestamp", icon: Clock, view: () => <TimestampTool /> },
  { id: "password", name: "Mot de passe", icon: KeyRound, view: () => <PasswordTool /> },
  { id: "qr", name: "QR code", icon: QrIcon, view: () => <QrTool /> },
  { id: "color", name: "Couleurs et contraste", icon: Palette, view: () => <ColorTool /> },
  { id: "fake", name: "Données de test", icon: DatabaseZap, view: () => <FakeDataTool /> },
  { id: "doctor", name: "Diagnostic", icon: Stethoscope, view: () => <DoctorTool /> },
  { id: "cleanup", name: "Ménage du disque", icon: HardDrive, view: () => <CleanupTool /> },
  { id: "path", name: "PATH Windows", icon: Route, view: () => <PathTool /> },
];

export default function DevTools() {
  const [current, setCurrent] = useState(TOOLS[0].id);
  const tool = TOOLS.find((t) => t.id === current)!;
  return (
    <div className="flex gap-5 items-start">
      <nav className="w-[210px] flex-none flex flex-col gap-0.5">
        {TOOLS.map((t) => (
          <button
            key={t.id}
            onClick={() => setCurrent(t.id)}
            className={`h-[36px] flex items-center gap-2.5 px-2.5 rounded-[7px] text-left ${t.id === current ? "bg-surface-2 text-text font-medium" : "text-text-2 hover:bg-hover hover:text-text"}`}
          >
            <t.icon size={16} />
            {t.name}
          </button>
        ))}
      </nav>
      <div key={tool.id} className="flex-1 min-w-0 flex flex-col gap-3">
        {tool.view()}
      </div>
    </div>
  );
}
