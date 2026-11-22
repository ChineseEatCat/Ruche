import { useEffect, useState } from "react";
import { RefreshCw, Trash2 } from "lucide-react";
import { toast } from "../../lib/store";
import { cleanupDelete, cleanupScan, type Heavy } from "../../lib/tauri";
import { ago } from "../projects/projects";

const btn = "h-[32px] inline-flex items-center gap-2 px-3 rounded-[7px] font-medium border border-border bg-surface text-text hover:bg-surface-2 disabled:opacity-40";
const danger = "h-[32px] inline-flex items-center gap-2 px-3 rounded-[7px] font-semibold bg-red text-white hover:brightness-110 disabled:opacity-40";
const MONTH = 30 * 86400;

const size = (b: number) => (b >= 1 << 30 ? `${(b / (1 << 30)).toFixed(1)} Go` : `${Math.max(1, Math.round(b / (1 << 20)))} Mo`);
const key = (h: Heavy) => `${h.projectId}/${h.folder}`;

/** node_modules, vendor, caches… des projets : place récupérée, `composer install` / `npm install` les recrée. */
export default function CleanupTool() {
  const [items, setItems] = useState<Heavy[] | null>(null);
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [confirm, setConfirm] = useState(false);
  const [busy, setBusy] = useState(false);

  const scan = () => {
    setItems(null);
    setConfirm(false);
    cleanupScan().then((list) => {
      setItems(list);
      // Cochés d'office : projets pas lancés depuis un mois
      const old = Date.now() / 1000 - MONTH;
      setPicked(new Set(list.filter((h) => (h.lastUsed ?? 0) < old).map(key)));
    }, (e) => toast(String(e)));
  };
  useEffect(scan, []);

  const toggle = (k: string) =>
    setPicked((p) => {
      const next = new Set(p);
      if (!next.delete(k)) next.add(k);
      return next;
    });
  const chosen = (items ?? []).filter((h) => picked.has(key(h)));
  const total = chosen.reduce((n, h) => n + h.size, 0);

  const remove = async () => {
    if (!confirm) return setConfirm(true);
    setBusy(true);
    let freed = 0;
    for (const h of chosen) {
      try {
        await cleanupDelete(h.projectId, h.folder);
        freed += h.size;
      } catch (e) {
        toast(`${h.project} : ${e}`);
      }
    }
    setBusy(false);
    toast(`${size(freed)} libérés`);
    scan();
  };

  return (
    <>
      <div className="flex flex-wrap items-center gap-2">
        <p className="flex-1 min-w-[240px] text-[13px] text-text-2">
          Dossiers que tes projets recréent seuls (<code>composer install</code>, <code>npm install</code>, build). Cochés d'office : projets pas lancés depuis un mois.
        </p>
        <button className={btn} disabled={!items} onClick={scan}>
          <RefreshCw size={14} className={!items ? "animate-spin" : ""} />
          Analyser
        </button>
        <button className={danger} disabled={busy || !chosen.length} onClick={remove} onBlur={() => setConfirm(false)}>
          <Trash2 size={14} />
          {busy ? "Suppression…" : confirm ? `Confirmer : supprimer ${size(total)}` : `Supprimer ${chosen.length ? size(total) : ""}`}
        </button>
      </div>
      <div className="rounded-[10px] border border-border bg-surface overflow-hidden">
        {!items ? (
          <p className="p-3 text-[13px] text-text-3">Calcul des tailles…</p>
        ) : !items.length ? (
          <p className="p-3 text-[13px] text-text-3">Rien à nettoyer dans les projets reliés.</p>
        ) : (
          items.map((h) => (
            <label key={key(h)} className="flex items-center gap-3 h-10 px-3 border-b border-border last:border-0 hover:bg-hover cursor-pointer">
              <input type="checkbox" checked={picked.has(key(h))} onChange={() => toggle(key(h))} />
              <span className="flex-1 min-w-0 truncate">
                {h.project} <span className="font-mono text-[12.5px] text-text-3">{h.folder}</span>
              </span>
              <span className="text-[12.5px] text-text-3">{h.lastUsed ? ago(h.lastUsed) : "jamais lancé"}</span>
              <span className="w-[80px] text-right font-medium">{size(h.size)}</span>
            </label>
          ))
        )}
      </div>
    </>
  );
}
