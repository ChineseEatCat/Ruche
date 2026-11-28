// Fusion à trois de données JSON (synchronisation entre PC) : `base` = dernière fusion connue de ce PC,
// `local` = ce PC, `remote` = l'autre PC. `undefined` = absent (jamais créé, ou supprimé).

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
const isObject = (v: unknown): v is Record<string, unknown> => !!v && typeof v === "object" && !Array.isArray(v);
const byId = (v: unknown): v is { id: string }[] => Array.isArray(v) && v.every((x) => isObject(x) && typeof x.id === "string");

/**
 * Ce qui n'a changé que d'un côté est repris ; listes d'éléments avec `id` et objets fusionnés élément par
 * élément, clé par clé. Même valeur changée des deux côtés : ce PC l'emporte.
 */
export function merge3(base: unknown, local: unknown, remote: unknown): unknown {
  if (same(local, remote)) return local;
  if (same(base, local)) return remote;
  if (same(base, remote)) return local;
  // Supprimé ici mais modifié là-bas : on garde la modification
  if (local === undefined) return remote;
  // Ajouts des deux côtés (base absente) ou modifications des deux côtés : fusion fine si possible
  if (byId(local) && byId(remote) && (base === undefined || byId(base))) {
    const find = (list: { id: string }[] | undefined, id: string) => list?.find((x) => x.id === id);
    const ids = [...local.map((x) => x.id), ...remote.map((x) => x.id).filter((id) => !find(local, id))];
    return ids.map((id) => merge3(find(base as { id: string }[] | undefined, id), find(local, id), find(remote, id))).filter((x) => x !== undefined);
  }
  if (isObject(local) && isObject(remote) && (base === undefined || isObject(base))) {
    const b = (base ?? {}) as Record<string, unknown>;
    const out: Record<string, unknown> = {};
    for (const k of new Set([...Object.keys(local), ...Object.keys(remote)])) {
      const v = merge3(b[k], local[k], remote[k]);
      if (v !== undefined) out[k] = v;
    }
    return out;
  }
  return local;
}
