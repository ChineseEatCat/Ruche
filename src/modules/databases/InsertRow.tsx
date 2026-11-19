import { useEffect, useState } from "react";
import { toast } from "../../lib/store";
import { dbEdit, dbTable, type DbConnection } from "../../lib/tauri";

const btn =
  "h-[34px] inline-flex items-center justify-center gap-2 px-3.5 rounded-[8px] font-semibold border border-border bg-surface text-text hover:bg-surface-2 disabled:opacity-40";
const primary = `${btn} border-accent bg-accent text-white hover:bg-accent hover:brightness-110`;
const input = "h-[34px] px-3 rounded-[8px] border border-border bg-bg text-text outline-none focus:border-border-strong min-w-0 font-mono text-[13px]";

/** Colonne : nom, type, nullable, défaut, clé, extra (vue « structure »). */
type Col = { name: string; type: string; nullable: boolean; fallback: string | null; auto: boolean };

/** Ajout d'une ligne : un champ par colonne ; vide = valeur par défaut de la base. */
export default function InsertRow({ c, schema, table, onClose, onDone }: { c: DbConnection; schema: string; table: string; onClose: () => void; onDone: () => void }) {
  const [cols, setCols] = useState<Col[] | null>(null);
  const [values, setValues] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    dbTable(c.id, schema, table, "structure", 0)
      .then((r) =>
        setCols(
          r.rows.map((row) => ({
            name: row[0] ?? "",
            type: row[1] ?? "",
            nullable: row[2] === "YES",
            fallback: row[3],
            auto: /auto_increment|nextval|identity/i.test(`${row[3] ?? ""} ${row[5] ?? ""}`) || (c.driver === "sqlite" && row[4] === "PRI" && /int/i.test(row[1] ?? "")),
          })),
        ),
      )
      .catch((e) => {
        toast(String(e));
        onClose();
      });
  }, [c.id, c.driver, schema, table]);

  const submit = async () => {
    setBusy(true);
    try {
      const filled = Object.entries(values).filter(([, v]) => v !== "") as [string, string][];
      await dbEdit(c.id, schema, table, "insert", [], filled);
      toast("Ligne ajoutée");
      onDone();
    } catch (e) {
      toast(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="fixed inset-0 z-40 grid place-items-center bg-black/50 anim-overlay" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div role="dialog" aria-label="Ajouter une ligne" className="w-[560px] max-h-[90vh] overflow-y-auto flex flex-col gap-4 p-5 bg-surface border border-border rounded-[10px]">
        <h2 className="text-[17px] font-semibold">Ajouter une ligne dans {table}</h2>
        {cols ? (
          <div className="grid grid-cols-[minmax(120px,auto)_1fr] items-center gap-x-4 gap-y-2.5">
            {cols.map((col) => (
              <label key={col.name} className="contents">
                <span className="flex flex-col min-w-0">
                  <span className="font-medium truncate">{col.name}</span>
                  <span className="text-[11.5px] text-text-3 truncate">{col.type}</span>
                </span>
                <input
                  className={input}
                  value={values[col.name] ?? ""}
                  onChange={(e) => setValues({ ...values, [col.name]: e.target.value })}
                  onKeyDown={(e) => e.key === "Enter" && submit()}
                  placeholder={col.auto ? "automatique" : col.fallback != null ? `défaut : ${col.fallback}` : col.nullable ? "NULL" : ""}
                />
              </label>
            ))}
          </div>
        ) : (
          <p className="text-text-3">Chargement des colonnes…</p>
        )}
        <p className="text-[12.5px] text-text-3">Un champ vide prend la valeur par défaut de la base.</p>
        <div className="flex justify-end gap-2">
          <button className={btn} onClick={onClose}>
            Annuler
          </button>
          <button className={primary} disabled={busy || !cols} onClick={submit}>
            {busy ? "Ajout…" : "Ajouter"}
          </button>
        </div>
      </div>
    </div>
  );
}
