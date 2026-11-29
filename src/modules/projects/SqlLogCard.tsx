import { useEffect, useState } from "react";
import { toast } from "../../lib/store";
import { sqlLogStart, sqlLogState, sqlLogStop, type Project, type SqlLogState, type SqlQuery } from "../../lib/tauri";

const label = "text-[11px] font-semibold uppercase tracking-[.06em] text-text-3";
const small = "h-[28px] px-2.5 rounded-[7px] text-[12.5px] font-semibold border border-border bg-surface hover:bg-surface-2 disabled:opacity-60";
const ms = (v: number) => (v >= 100 ? `${Math.round(v)} ms` : `${v.toFixed(v >= 10 ? 1 : 2)} ms`);

/** Requêtes SQL envoyées par le projet à sa base locale (journal du serveur MySQL / MariaDB), par connexion = par page. */
export default function SqlLogCard({ p }: { p: Project }) {
  const [state, setState] = useState<SqlLogState | null>(null);
  const [busy, setBusy] = useState(false);
  const mine = state?.project === p.id;

  useEffect(() => {
    let alive = true;
    const tick = () =>
      sqlLogState().then((s) => {
        if (!alive) return;
        setState(s);
        if (s.error) toast(s.error);
      });
    tick();
    const t = setInterval(tick, 2000);
    return () => {
      alive = false;
      clearInterval(t);
    };
  }, [p.id]);

  const toggle = async () => {
    setBusy(true);
    try {
      await (mine ? sqlLogStop() : sqlLogStart(p.id));
      setState(await sqlLogState());
    } catch (e) {
      toast(String(e));
    }
    setBusy(false);
  };

  // Une connexion = une page ou une commande ; la plus récente d'abord
  const groups: [number, SqlQuery[]][] = [];
  for (const q of mine ? state!.queries : []) {
    const last = groups[groups.length - 1];
    if (last && last[0] === q.thread) last[1].push(q);
    else groups.push([q.thread, [q]]);
  }
  groups.reverse();
  const repeated = mine ? state!.repeated : [];

  return (
    <section className="bg-surface border border-border rounded-[10px]">
      <div className="flex items-center gap-2 px-4 py-2.5 border-b border-border">
        <h2 className={`flex-1 ${label}`}>Requêtes SQL</h2>
        <button className={small} disabled={busy} onClick={toggle}>
          {busy ? "…" : mine ? "Arrêter" : "Suivre les requêtes"}
        </button>
      </div>
      <div className="p-4 flex flex-col gap-3 text-[13px]">
        {!mine ? (
          <p className="text-text-3">
            Chaque requête envoyée à la base locale du projet, avec sa durée et ses lignes, page par page. Les requêtes répétées dans une boucle (N+1) sont signalées.
            {state?.project && " Un autre projet est suivi : il sera arrêté."}
          </p>
        ) : !groups.length ? (
          <p className="text-text-3">En attente de requêtes… (ouvre une page du projet)</p>
        ) : null}
        {repeated.map((r) => (
          <div key={`${r.thread}-${r.example}`} className="px-3 py-2 rounded-[8px] border border-yellow/40 bg-yellow/10">
            <p className="font-semibold text-yellow">
              Répétée {r.count} fois dans la même page (connexion {r.thread}) : une requête dans une boucle ?
            </p>
            <p className="mt-1 font-mono text-[12px] text-text-2 truncate">{r.example}</p>
          </div>
        ))}
        {groups.slice(0, 15).map(([thread, qs], i) => (
          <details key={`${thread}-${i}`} open={i === 0} className="border border-border rounded-[8px] overflow-hidden">
            <summary className="flex items-center gap-2 px-3 py-1.5 bg-surface-2 cursor-pointer text-[12.5px]">
              <span className="font-semibold">Connexion {thread}</span>
              <span className="text-text-3">
                {qs.length} requête{qs.length > 1 ? "s" : ""} · {ms(qs.reduce((n, q) => n + q.ms, 0))}
              </span>
              <span className="ml-auto text-text-3">{qs[0].time}</span>
            </summary>
            <div className="divide-y divide-border">
              {qs.map((q, j) => (
                <div key={j} className="flex gap-3 px-3 py-1.5">
                  <span className={`w-[64px] shrink-0 text-right font-mono text-[12px] ${q.ms > 100 ? "text-red" : "text-text-3"}`}>{ms(q.ms)}</span>
                  <span className="w-[56px] shrink-0 text-right text-[12px] text-text-3">{q.rows} l.</span>
                  <pre className="flex-1 min-w-0 font-mono text-[12px] text-text-2 whitespace-pre-wrap break-all select-text">{q.sql}</pre>
                </div>
              ))}
            </div>
          </details>
        ))}
      </div>
    </section>
  );
}
