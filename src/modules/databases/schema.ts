// Disposition du schéma relationnel : une colonne par niveau, les tables parentes à gauche de leurs filles.
import type { DbRelations } from "../../lib/tauri";

export const BOX_W = 220;
export const HEAD_H = 30;
export const ROW_H = 22;
const GAP_X = 90;
const GAP_Y = 24;

export type Box = { name: string; x: number; y: number; h: number };

/** Niveau = longueur de la plus longue chaîne de parents (auto-référence et cycles ignorés). */
export function levels(r: DbRelations): Map<string, number> {
  const parents = new Map<string, string[]>(r.tables.map((t) => [t.name, []]));
  for (const l of r.links) if (l.from !== l.to) parents.get(l.from)?.push(l.to);
  const level = new Map<string, number>();
  const visit = (t: string, path: Set<string>): number => {
    const known = level.get(t);
    if (known !== undefined) return known;
    path.add(t);
    const up = (parents.get(t) ?? []).filter((p) => !path.has(p)).map((p) => visit(p, path) + 1);
    path.delete(t);
    const n = Math.max(0, ...up);
    level.set(t, n);
    return n;
  };
  for (const t of r.tables) visit(t.name, new Set());
  return level;
}

/** Position de chaque table ; tables sans aucun lien regroupées dans la dernière colonne. */
export function layout(r: DbRelations): { boxes: Map<string, Box>; width: number; height: number } {
  const linked = new Set(r.links.flatMap((l) => [l.from, l.to]));
  const lv = levels(r);
  const lone = r.tables.some((t) => !linked.has(t.name)) ? Math.max(-1, ...[...linked].map((t) => lv.get(t) ?? 0)) + 1 : -1;
  const columns: number[] = [];
  const boxes = new Map<string, Box>();
  for (const t of r.tables) {
    const col = linked.has(t.name) ? lv.get(t.name)! : lone;
    const y = columns[col] ?? 0;
    const h = HEAD_H + t.columns.length * ROW_H;
    boxes.set(t.name, { name: t.name, x: col * (BOX_W + GAP_X), y, h });
    columns[col] = y + h + GAP_Y;
  }
  const width = columns.length ? columns.length * (BOX_W + GAP_X) - GAP_X : 0;
  return { boxes, width, height: Math.max(0, ...columns.map((c) => (c ?? GAP_Y) - GAP_Y)) };
}
