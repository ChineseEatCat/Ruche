import { useEffect, useState } from "react";
import { AlertTriangle, CheckCircle2, RefreshCw, XCircle } from "lucide-react";
import { toast } from "../../lib/store";
import { envDoctor, phpEnableExtension, type DoctorCheck } from "../../lib/tauri";

const btn = "h-[30px] inline-flex items-center gap-2 px-3 rounded-[7px] font-medium border border-border bg-surface text-text hover:bg-surface-2 disabled:opacity-40";
const ICON = {
  ok: <CheckCircle2 size={15} className="text-green" />,
  warn: <AlertTriangle size={15} className="text-yellow" />,
  error: <XCircle size={15} className="text-red" />,
};

/** Ce qui peut empêcher un projet de tourner : PHP et ses extensions, Composer, Node, Git, services et ports. */
export default function DoctorTool() {
  const [checks, setChecks] = useState<DoctorCheck[] | null>(null);
  const [busy, setBusy] = useState(false);
  const run = () => {
    setBusy(true);
    envDoctor()
      .then(setChecks, (e) => toast(String(e)))
      .finally(() => setBusy(false));
  };
  useEffect(run, []);

  const enable = (ext: string) =>
    phpEnableExtension(ext).then(
      (ini) => {
        toast(`${ext} activée dans ${ini} : redémarre Apache`);
        run();
      },
      (e) => toast(String(e)),
    );

  const groups = [...new Set((checks ?? []).map((c) => c.group))];
  const problems = (checks ?? []).filter((c) => c.level !== "ok").length;

  return (
    <>
      <div className="flex items-center gap-3">
        <p className="flex-1 text-[13px] text-text-2">
          {!checks ? "Vérification…" : problems ? `${problems} point${problems > 1 ? "s" : ""} à regarder` : "Tout est prêt."}
        </p>
        <button className={btn} disabled={busy} onClick={run}>
          <RefreshCw size={14} className={busy ? "animate-spin" : ""} />
          Relancer
        </button>
      </div>
      {groups.map((g) => (
        <section key={g} className="rounded-[10px] border border-border bg-surface overflow-hidden">
          <h2 className="px-3 py-2 border-b border-border text-[11px] font-semibold uppercase tracking-[.06em] text-text-3">{g}</h2>
          {checks!
            .filter((c) => c.group === g)
            .map((c, i) => (
              <div key={i} className="flex items-start gap-3 px-3 py-2 border-b border-border last:border-0">
                <span className="mt-0.5 flex-none">{ICON[c.level]}</span>
                <div className="flex-1 min-w-0">
                  <div className="font-medium">{c.title}</div>
                  <div className="text-[12.5px] text-text-3 break-words select-text">{c.detail}</div>
                </div>
                {c.fix && (
                  <button className={btn} onClick={() => enable(c.fix!)} title="Retire le ; devant la ligne dans php.ini (copie de sauvegarde gardée)">
                    Activer
                  </button>
                )}
              </div>
            ))}
        </section>
      ))}
    </>
  );
}
