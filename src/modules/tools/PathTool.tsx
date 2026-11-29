import { useEffect, useState } from "react";
import { ArrowDown, ArrowUp, Eraser, RefreshCw, Undo2, X } from "lucide-react";
import { toast } from "../../lib/store";
import { pathReport, pathUserSet, pathUserUndo, type PathEntry, type PathReport } from "../../lib/tauri";

const btn = "h-[32px] inline-flex items-center gap-2 px-3 rounded-[7px] font-medium border border-border bg-surface text-text hover:bg-surface-2 disabled:opacity-40";
const primary = "h-[32px] inline-flex items-center gap-2 px-3 rounded-[7px] font-semibold bg-accent text-white hover:brightness-110 disabled:opacity-40";
const icon = "w-7 h-7 grid place-items-center rounded-[7px] text-text-3 hover:bg-surface-2 hover:text-text disabled:opacity-30";
const label = "text-[11px] font-semibold uppercase tracking-[.06em] text-text-3";

function Badges({ e }: { e: PathEntry }) {
  return (
    <>
      {!e.exists && <span className="px-1.5 rounded-[5px] text-[11.5px] font-semibold bg-red/15 text-red">introuvable</span>}
      {e.duplicate && <span className="px-1.5 rounded-[5px] text-[11.5px] font-semibold bg-surface-2 text-text-3">doublon</span>}
    </>
  );
}

/** PATH utilisateur et système : dossiers morts, doublons, programmes en concurrence ; réordonner ou retirer. */
export default function PathTool() {
  const [report, setReport] = useState<PathReport | null>(null);
  const [draft, setDraft] = useState<PathEntry[]>([]);
  const [busy, setBusy] = useState(false);

  const load = () =>
    pathReport().then((r) => {
      setReport(r);
      setDraft(r.user);
    }, (e) => toast(String(e)));
  useEffect(() => void load(), []);

  const changed = !!report && draft.map((e) => e.raw).join(";") !== report.user.map((e) => e.raw).join(";");
  const move = (i: number, d: number) =>
    setDraft((l) => {
      const next = [...l];
      [next[i], next[i + d]] = [next[i + d], next[i]];
      return next;
    });
  const act = (run: () => Promise<void>, done: string) => async () => {
    setBusy(true);
    try {
      await run();
      toast(done);
      await load();
    } catch (e) {
      toast(String(e));
    }
    setBusy(false);
  };

  if (!report) return <p className="text-[13px] text-text-3">Lecture du PATH…</p>;
  const bad = draft.filter((e) => !e.exists || e.duplicate).length;

  return (
    <>
      <p className="text-[13px] text-text-2">
        Windows cherche un programme dans le PATH système, puis dans le tien : le premier dossier qui le contient gagne. Seul ton PATH se modifie ici ; une sauvegarde est faite avant
        chaque enregistrement. Les terminaux déjà ouverts gardent l'ancien PATH.
      </p>

      {!!report.tools.length && (
        <section className="flex flex-col gap-2">
          <h2 className={label}>Programmes en concurrence</h2>
          <div className="rounded-[10px] border border-border bg-surface">
            {report.tools.map((t) => (
              <div key={t.name} className="px-3 py-2 border-b border-border last:border-0">
                <span className="font-semibold">{t.name}</span>
                {t.found.map((f, i) => (
                  <div key={f} className={`font-mono text-[12.5px] truncate ${i ? "text-text-3" : "text-text"}`} title={f}>
                    {i ? "ignoré" : "gagne"} · {f}
                  </div>
                ))}
              </div>
            ))}
          </div>
        </section>
      )}

      <section className="flex flex-col gap-2">
        <div className="flex flex-wrap items-center gap-2">
          <h2 className={`flex-1 ${label}`}>Ton PATH ({draft.length})</h2>
          <button className={btn} disabled={busy} onClick={load}>
            <RefreshCw size={14} />
            Relire
          </button>
          {!!report.backups && (
            <button className={btn} disabled={busy} onClick={act(pathUserUndo, "PATH d'avant remis")}>
              <Undo2 size={14} />
              Annuler la dernière modification
            </button>
          )}
          <button className={btn} disabled={busy || !bad} onClick={() => setDraft((l) => l.filter((e) => e.exists && !e.duplicate))}>
            <Eraser size={14} />
            Retirer introuvables et doublons{bad ? ` (${bad})` : ""}
          </button>
          <button className={primary} disabled={busy || !changed} onClick={act(() => pathUserSet(draft.map((e) => e.raw)), "PATH enregistré (sauvegarde faite)")}>
            Enregistrer
          </button>
        </div>
        <div className="rounded-[10px] border border-border bg-surface overflow-hidden">
          {!draft.length && <p className="p-3 text-[13px] text-text-3">PATH utilisateur vide.</p>}
          {draft.map((e, i) => (
            <div key={`${i}-${e.raw}`} className="flex items-center gap-2 h-9 px-3 border-b border-border last:border-0 hover:bg-hover">
              <span className={`flex-1 min-w-0 truncate font-mono text-[12.5px] ${e.exists && !e.duplicate ? "" : "text-text-3"}`} title={e.expanded}>
                {e.raw}
              </span>
              <Badges e={e} />
              <button className={icon} disabled={!i} title="Monter" onClick={() => move(i, -1)}>
                <ArrowUp size={14} />
              </button>
              <button className={icon} disabled={i === draft.length - 1} title="Descendre" onClick={() => move(i, 1)}>
                <ArrowDown size={14} />
              </button>
              <button className={icon} title="Retirer" onClick={() => setDraft((l) => l.filter((x) => x !== e))}>
                <X size={14} />
              </button>
            </div>
          ))}
        </div>
      </section>

      <details className="flex flex-col gap-2">
        <summary className={`${label} cursor-pointer`}>PATH système ({report.system.length}, lecture seule)</summary>
        <div className="mt-2 rounded-[10px] border border-border bg-surface overflow-hidden">
          {report.system.map((e) => (
            <div key={e.raw} className="flex items-center gap-2 h-8 px-3 border-b border-border last:border-0">
              <span className="flex-1 min-w-0 truncate font-mono text-[12.5px] text-text-2" title={e.expanded}>
                {e.raw}
              </span>
              <Badges e={e} />
            </div>
          ))}
        </div>
      </details>
    </>
  );
}
