import { useState } from "react";
import { Copy, Pipette } from "lucide-react";
import { toast } from "../../lib/store";

/** Pipette (n'importe où à l'écran), conversions et contraste WCAG entre un texte et son fond. */

type Rgb = [number, number, number];

export function parseColor(s: string): Rgb | null {
  const t = s.trim().toLowerCase();
  let m = /^#?([0-9a-f]{3}|[0-9a-f]{6})$/.exec(t);
  if (m) {
    const h = m[1].length === 3 ? [...m[1]].map((c) => c + c).join("") : m[1];
    return [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16)) as Rgb;
  }
  m = /^rgba?\(\s*(\d{1,3})[\s,]+(\d{1,3})[\s,]+(\d{1,3})/.exec(t);
  if (m) {
    const rgb = m.slice(1, 4).map(Number) as Rgb;
    return rgb.every((v) => v <= 255) ? rgb : null;
  }
  m = /^hsla?\(\s*(\d+(?:\.\d+)?)(?:deg)?[\s,]+(\d+(?:\.\d+)?)%[\s,]+(\d+(?:\.\d+)?)%/.exec(t);
  if (m) {
    const [h, sat, l] = [Number(m[1]) % 360, Number(m[2]) / 100, Number(m[3]) / 100];
    const a = sat * Math.min(l, 1 - l);
    const f = (n: number) => {
      const k = (n + h / 30) % 12;
      return Math.round(255 * (l - a * Math.max(-1, Math.min(k - 3, 9 - k, 1))));
    };
    return [f(0), f(8), f(4)];
  }
  return null;
}

const hex = (c: Rgb) => `#${c.map((v) => v.toString(16).padStart(2, "0")).join("")}`;

function hsl([r, g, b]: Rgb) {
  const [R, G, B] = [r / 255, g / 255, b / 255];
  const max = Math.max(R, G, B);
  const min = Math.min(R, G, B);
  const l = (max + min) / 2;
  const d = max - min;
  if (!d) return `hsl(0, 0%, ${Math.round(l * 100)}%)`;
  const s = d / (1 - Math.abs(2 * l - 1));
  const h = max === R ? ((G - B) / d) % 6 : max === G ? (B - R) / d + 2 : (R - G) / d + 4;
  return `hsl(${Math.round((h * 60 + 360) % 360)}, ${Math.round(s * 100)}%, ${Math.round(l * 100)}%)`;
}

/** Luminance relative (WCAG 2.x). */
function luminance(c: Rgb) {
  const [r, g, b] = c.map((v) => {
    const x = v / 255;
    return x <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

export function contrast(a: Rgb, b: Rgb) {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

const field = "h-[34px] px-3 rounded-[8px] border border-border bg-bg text-text outline-none focus:border-border-strong min-w-0 font-mono text-[13px]";
const btn = "h-[34px] inline-flex items-center gap-2 px-3 rounded-[7px] font-medium border border-border bg-surface text-text hover:bg-surface-2";

const copy = (t: string) => navigator.clipboard.writeText(t).then(() => toast(`Copié : ${t}`), () => toast("Copie impossible"));

// API EyeDropper de Chromium (WebView2) : absente des types TypeScript
type EyeDropperCtor = new () => { open: () => Promise<{ sRGBHex: string }> };
const EyeDropper = (window as unknown as { EyeDropper?: EyeDropperCtor }).EyeDropper;

function ColorInput({ label, value, onChange }: { label: string; value: string; onChange: (v: string) => void }) {
  const c = parseColor(value);
  const pick = () =>
    new EyeDropper!()
      .open()
      .then((r) => onChange(r.sRGBHex))
      .catch(() => {}); // Échap : rien de choisi
  return (
    <div className="flex flex-col gap-2 p-3 rounded-[10px] border border-border bg-surface">
      <span className="text-[11px] font-semibold uppercase tracking-[.06em] text-text-3">{label}</span>
      <div className="flex gap-2">
        <input type="color" className="w-[34px] h-[34px] flex-none rounded-[8px] border border-border bg-bg cursor-pointer" value={c ? hex(c) : "#000000"} onChange={(e) => onChange(e.target.value)} />
        <input className={`${field} flex-1`} value={value} onChange={(e) => onChange(e.target.value)} spellCheck={false} placeholder="#7c6cff, rgb(…), hsl(…)" />
        {EyeDropper && (
          <button className={btn} title="Prendre une couleur n'importe où à l'écran" onClick={pick}>
            <Pipette size={15} />
          </button>
        )}
      </div>
      {c ? (
        <div className="flex flex-col">
          {[hex(c), `rgb(${c.join(", ")})`, hsl(c)].map((v) => (
            <button key={v} className="flex items-center justify-between h-7 px-2 -mx-2 rounded-[6px] font-mono text-[13px] text-text-2 hover:bg-hover hover:text-text" onClick={() => copy(v)}>
              {v}
              <Copy size={13} className="text-text-3" />
            </button>
          ))}
        </div>
      ) : (
        <span className="text-[13px] text-red">Couleur non reconnue</span>
      )}
    </div>
  );
}

const verdict = (ok: boolean) => <span className={`font-semibold ${ok ? "text-green" : "text-red"}`}>{ok ? "Réussi" : "Échoué"}</span>;

export default function ColorTool() {
  const [fg, setFg] = useState("#ededef");
  const [bg, setBg] = useState("#151517");
  const a = parseColor(fg);
  const b = parseColor(bg);
  const ratio = a && b ? contrast(a, b) : null;
  return (
    <>
      <div className="grid gap-3 grid-cols-2 max-[900px]:grid-cols-1">
        <ColorInput label="Texte" value={fg} onChange={setFg} />
        <ColorInput label="Fond" value={bg} onChange={setBg} />
      </div>
      {a && b && ratio && (
        <div className="flex gap-3 items-stretch max-[900px]:flex-col">
          <div className="flex-1 p-4 rounded-[10px] border border-border" style={{ background: hex(b), color: hex(a) }}>
            <p className="text-[24px] font-bold">Grand texte (24 px)</p>
            <p className="text-[14px]">Texte courant (14 px) : le rapide renard brun saute par-dessus le chien paresseux.</p>
          </div>
          <div className="w-[260px] max-[900px]:w-auto p-4 rounded-[10px] border border-border bg-surface flex flex-col gap-1.5">
            <span className="text-[28px] font-bold tabular-nums">{ratio.toFixed(2)} : 1</span>
            <span className="text-[13px] text-text-2">AA texte courant (4,5) : {verdict(ratio >= 4.5)}</span>
            <span className="text-[13px] text-text-2">AA grand texte (3) : {verdict(ratio >= 3)}</span>
            <span className="text-[13px] text-text-2">AAA texte courant (7) : {verdict(ratio >= 7)}</span>
            <span className="text-[13px] text-text-2">AAA grand texte (4,5) : {verdict(ratio >= 4.5)}</span>
          </div>
        </div>
      )}
      {!EyeDropper && <p className="text-[12.5px] text-text-3">La pipette demande une version récente de WebView2.</p>}
    </>
  );
}
