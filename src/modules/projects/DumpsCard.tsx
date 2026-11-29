import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { toast } from "../../lib/store";
import { dumpsClear, dumpsStart, dumpsState, dumpsStop, projectOpenAt, type Dump, type Project } from "../../lib/tauri";

const label = "text-[11px] font-semibold uppercase tracking-[.06em] text-text-3";
const small = "h-[28px] px-2.5 rounded-[7px] text-[12.5px] font-semibold border border-border bg-surface hover:bg-surface-2 disabled:opacity-60";
const time = (t: number) => new Date(t * 1000).toLocaleTimeString("fr-FR");

/** Fenêtre des dumps : les `dump()` / `dd()` du projet arrivent ici (serveur de dumps de VarDumper). */
export default function DumpsCard({ p }: { p: Project }) {
  const [listening, setListening] = useState<string | null>(null);
  const [dumps, setDumps] = useState<Dump[]>([]);
  const [busy, setBusy] = useState(false);
  const mine = listening === p.id;

  useEffect(() => {
    dumpsState().then((s) => {
      setListening(s.project);
      setDumps(s.project === p.id ? s.dumps : []);
    });
    const off = listen<{ project: string; dump: Dump }>("dump", (e) => {
      if (e.payload.project === p.id) setDumps((d) => [...d.slice(-199), e.payload.dump]);
    });
    return () => void off.then((f) => f());
  }, [p.id]);

  const start = async () => {
    setBusy(true);
    try {
      const changed = await dumpsStart(p.id);
      setListening(p.id);
      setDumps([]);
      if (changed) toast(`${changed} réglé pour envoyer les dumps à Ruche.`);
    } catch (e) {
      toast(String(e));
    }
    setBusy(false);
  };
  const stop = () => dumpsStop().then(() => setListening(null));

  return (
    <section className="bg-surface border border-border rounded-[10px]">
      <div className="flex items-center gap-2 px-4 py-2.5 border-b border-border">
        <h2 className={`flex-1 ${label}`}>Dumps</h2>
        {mine && dumps.length > 0 && (
          <button className={small} onClick={() => dumpsClear().then(() => setDumps([]))}>
            Vider
          </button>
        )}
        {mine ? (
          <button className={small} onClick={stop}>
            Arrêter l'écoute
          </button>
        ) : (
          <button className={small} disabled={busy} onClick={start}>
            {busy ? "Démarrage…" : "Écouter les dumps"}
          </button>
        )}
      </div>
      <div className="p-4 flex flex-col gap-3">
        {!mine ? (
          <p className="text-[13px] text-text-3">
            Les <code>dump()</code> et <code>dd()</code> du projet (pages, appels d'API, commandes) s'affichent ici au lieu de la page.
            {listening && " Un autre projet est écouté : il sera arrêté."}
          </p>
        ) : !dumps.length ? (
          <p className="text-[13px] text-text-3">En attente d'un dump… (serveur sur 127.0.0.1:9912)</p>
        ) : (
          [...dumps].reverse().map((d, i) => (
            <div key={`${d.time}-${dumps.length - i}`} className="border border-border rounded-[8px] overflow-hidden">
              <div className="flex items-center gap-2 px-3 py-1.5 bg-surface-2 text-[12.5px]">
                {d.file && d.line ? (
                  <button className="font-mono text-text hover:underline truncate" title={d.file} onClick={() => projectOpenAt(p.id, d.file!, d.line!).catch((e) => toast(String(e)))}>
                    {d.name ?? d.file}:{d.line}
                  </button>
                ) : (
                  <span className="font-mono text-text-2">?</span>
                )}
                {d.origin && <span className="flex-1 truncate text-text-3">{d.origin}</span>}
                <span className="ml-auto text-text-3">{time(d.time)}</span>
              </div>
              <pre className="px-3 py-2 max-h-[320px] overflow-auto font-mono text-[12px] text-text-2 whitespace-pre-wrap break-all select-text">{d.text}</pre>
            </div>
          ))
        )}
      </div>
    </section>
  );
}
