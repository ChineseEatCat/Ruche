import { useState } from "react";
import { Trash2 } from "lucide-react";
import type { QueryResult } from "../../lib/tauri";

/** Édition directe : modifier une cellule, supprimer une ligne (index dans `result.rows`). */
export interface TableEdit {
  save: (row: number, col: number, value: string | null) => Promise<void>;
  remove: (row: number) => Promise<void>;
}

const isBinary = (v: string | null) => v?.startsWith("(binaire, ") ?? false;

/**
 * Tableau de résultats : en-têtes fixes, cellules coupées (valeur complète au survol), NULL en gris.
 * Avec `edit` : double-clic sur une cellule pour la modifier, corbeille au survol d'une ligne.
 */
export default function ResultTable({ result, empty = "Aucune ligne.", edit }: { result: QueryResult; empty?: string; edit?: TableEdit }) {
  const [editing, setEditing] = useState<{ r: number; c: number; value: string } | null>(null);
  const [confirmRow, setConfirmRow] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);

  const commit = async (value: string | null) => {
    if (!editing || !edit || busy) return;
    if (value === result.rows[editing.r][editing.c]) return setEditing(null);
    setBusy(true);
    try {
      await edit.save(editing.r, editing.c, value);
      setEditing(null);
    } catch {
      // erreur déjà affichée ; la cellule reste en édition pour corriger
    } finally {
      setBusy(false);
    }
  };

  if (!result.columns.length) return <p className="p-4 text-text-3">{empty}</p>;
  return (
    <div className="h-full overflow-auto">
      <table className="min-w-full border-separate border-spacing-0 text-[12.5px]">
        <thead className="sticky top-0 z-[1] bg-surface-2">
          <tr>
            {edit && <th className="w-[34px] border-b border-r border-border" />}
            {result.columns.map((c, i) => (
              <th key={i} className="px-3 py-2 text-left font-semibold whitespace-nowrap border-b border-r border-border last:border-r-0">
                {c}
              </th>
            ))}
          </tr>
        </thead>
        <tbody className="font-mono">
          {result.rows.map((row, r) => (
            <tr key={r} className="group hover:bg-hover">
              {edit && (
                <td className="px-1 border-b border-r border-border text-center">
                  {confirmRow === r ? (
                    <button
                      className="px-1 font-sans font-semibold text-red hover:underline"
                      onBlur={() => setConfirmRow(null)}
                      autoFocus
                      onClick={() => edit.remove(r).finally(() => setConfirmRow(null))}
                    >
                      Supprimer ?
                    </button>
                  ) : (
                    <button
                      title="Supprimer la ligne"
                      className="opacity-0 group-hover:opacity-100 w-[24px] h-[22px] grid place-items-center rounded-[5px] text-text-3 hover:text-red hover:bg-red/10"
                      onClick={() => setConfirmRow(r)}
                    >
                      <Trash2 size={13} />
                    </button>
                  )}
                </td>
              )}
              {row.map((v, i) =>
                editing?.r === r && editing.c === i ? (
                  <td key={i} className="p-0 border-b border-r border-border last:border-r-0">
                    <div className="flex items-center">
                      <input
                        autoFocus
                        disabled={busy}
                        value={editing.value}
                        onChange={(e) => setEditing({ ...editing, value: e.target.value })}
                        onKeyDown={(e) => {
                          if (e.key === "Enter") commit(editing.value);
                          if (e.key === "Escape") setEditing(null);
                        }}
                        className="flex-1 min-w-[140px] px-3 py-1.5 bg-bg outline outline-1 outline-accent text-text font-mono"
                      />
                      <button
                        title="Mettre la valeur à NULL"
                        disabled={busy}
                        onMouseDown={(e) => e.preventDefault()}
                        onClick={() => commit(null)}
                        className="px-2 font-sans text-[11.5px] font-semibold text-text-3 hover:text-text"
                      >
                        NULL
                      </button>
                    </div>
                  </td>
                ) : (
                  <td
                    key={i}
                    title={edit && !isBinary(v) ? `${v ?? "NULL"}\nDouble-clic pour modifier` : (v ?? "NULL")}
                    onDoubleClick={() => edit && !isBinary(v) && setEditing({ r, c: i, value: v ?? "" })}
                    className="px-3 py-1.5 max-w-[360px] truncate border-b border-r border-border last:border-r-0 select-text"
                  >
                    {v ?? <span className="italic text-text-3">NULL</span>}
                  </td>
                ),
              )}
            </tr>
          ))}
        </tbody>
      </table>
      {!result.rows.length && <p className="p-4 text-text-3">{empty}</p>}
    </div>
  );
}
