import { useEffect, useMemo, useState } from "react";
import { KeyRound, Link2 } from "lucide-react";
import { dbRelations, type DbConnection, type DbRelations } from "../../lib/tauri";
import { BOX_W, HEAD_H, ROW_H, layout } from "./schema";

/** Schéma relationnel d'un schéma (MCD/MLD lu depuis les clés étrangères). Clic sur une table : ses données. */
export default function SchemaDiagram({ c, schema, onOpen }: { c: DbConnection; schema: string; onOpen: (table: string) => void }) {
  const [rel, setRel] = useState<DbRelations | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [hover, setHover] = useState<string | null>(null);

  useEffect(() => {
    setRel(null);
    setError(null);
    dbRelations(c.id, schema).then(setRel).catch((e) => setError(String(e)));
  }, [c.id, schema]);

  const lay = useMemo(() => rel && layout(rel), [rel]);

  if (error) return <p className="p-4 text-red select-text">{error}</p>;
  if (!rel || !lay) return <p className="p-4 text-text-3 text-[13px]">Lecture du schéma…</p>;
  if (!rel.tables.length) return <p className="p-4 text-text-3 text-[13px]">Aucune table dans {schema}.</p>;

  const rowY = (table: string, col: string) => {
    const b = lay.boxes.get(table)!;
    const i = rel.tables.find((t) => t.name === table)!.columns.findIndex((x) => x.name === col);
    return b.y + HEAD_H + Math.max(0, i) * ROW_H + ROW_H / 2;
  };
  const pad = 16;

  return (
    <div className="h-full overflow-auto [scrollbar-width:thin]">
      <div className="px-4 pt-3 text-[12.5px] text-text-3 flex items-center gap-3">
        <span>
          {rel.tables.length} tables · {rel.links.length} clés étrangères
        </span>
        <span className="flex items-center gap-1">
          <KeyRound size={12} className="text-yellow" /> clé primaire
        </span>
        <span className="flex items-center gap-1">
          <Link2 size={12} className="text-accent" /> clé étrangère
        </span>
      </div>
      <svg width={lay.width + pad * 2} height={lay.height + pad * 2} className="block" role="img" aria-label={`Schéma relationnel de ${schema}`}>
        <g transform={`translate(${pad} ${pad})`}>
          {rel.links.map((l, i) => {
            const a = lay.boxes.get(l.from)!;
            const b = lay.boxes.get(l.to)!;
            const y1 = rowY(l.from, l.fromCol);
            const y2 = rowY(l.to, l.toCol);
            const lit = hover === l.from || hover === l.to;
            let d: string;
            if (l.from === l.to) {
              // Auto-référence : boucle sur le côté droit
              const x = a.x + BOX_W;
              d = `M ${x} ${y1} C ${x + 40} ${y1}, ${x + 40} ${y2}, ${x} ${y2}`;
            } else {
              // Fille → parente : du bord le plus proche de chaque table
              const right = b.x >= a.x + BOX_W;
              const x1 = right ? a.x + BOX_W : a.x;
              const x2 = right ? b.x : b.x + BOX_W;
              const bend = Math.max(40, Math.abs(x2 - x1) / 2) * (right ? 1 : -1);
              d = b.x === a.x ? `M ${a.x} ${y1} C ${a.x - 40} ${y1}, ${a.x - 40} ${y2}, ${a.x} ${y2}` : `M ${x1} ${y1} C ${x1 + bend} ${y1}, ${x2 - bend} ${y2}, ${x2} ${y2}`;
            }
            return (
              <path key={i} d={d} fill="none" stroke={lit ? "var(--accent)" : "var(--text-3)"} strokeWidth={lit ? 2 : 1.2} opacity={hover && !lit ? 0.25 : 1}>
                <title>{`${l.from}.${l.fromCol} → ${l.to}.${l.toCol}`}</title>
              </path>
            );
          })}
          {rel.tables.map((t) => {
            const b = lay.boxes.get(t.name)!;
            const fks = new Set(rel.links.filter((l) => l.from === t.name).map((l) => l.fromCol));
            return (
              <g
                key={t.name}
                transform={`translate(${b.x} ${b.y})`}
                className="cursor-pointer"
                onMouseEnter={() => setHover(t.name)}
                onMouseLeave={() => setHover(null)}
                onClick={() => onOpen(t.name)}
              >
                <rect width={BOX_W} height={b.h} rx={8} fill="var(--surface-2)" stroke={hover === t.name ? "var(--accent)" : "var(--border)"} />
                <text x={10} y={HEAD_H / 2 + 5} fill="var(--text)" fontSize={13} fontWeight={600}>
                  {clip(t.name, 26)}
                </text>
                <line x1={0} x2={BOX_W} y1={HEAD_H} y2={HEAD_H} stroke="var(--border)" />
                {t.columns.map((col, i) => {
                  const y = HEAD_H + i * ROW_H + ROW_H / 2 + 4;
                  return (
                    <g key={col.name}>
                      <text x={10} y={y} fontSize={12} fill={col.pk ? "var(--yellow)" : fks.has(col.name) ? "var(--accent)" : "var(--text-2)"} fontWeight={col.pk ? 600 : 400}>
                        {clip(col.name, 18)}
                      </text>
                      <text x={BOX_W - 10} y={y} fontSize={11} fill="var(--text-3)" textAnchor="end">
                        {clip(col.kind, 12)}
                      </text>
                    </g>
                  );
                })}
                <title>{t.name}</title>
              </g>
            );
          })}
        </g>
      </svg>
    </div>
  );
}

const clip = (s: string, n: number) => (s.length > n ? `${s.slice(0, n - 1)}…` : s);
