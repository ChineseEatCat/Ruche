import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Copy, Globe, Send, Webhook } from "lucide-react";
import { toast, useApp } from "../../lib/store";
import { apiSend, tunnelStop, webhooksClear, webhooksStart, webhooksState, webhooksStop, type Hook } from "../../lib/tauri";
import { profileProjects } from "../projects/projects";
import { copyLink, share } from "./tunnels";

const btn = "h-[32px] inline-flex items-center gap-2 px-3 rounded-[7px] font-medium border border-border bg-surface text-text hover:bg-surface-2 disabled:opacity-40";
const PORT = 8890;
/** En-têtes propres à la connexion reçue : recalculés par l'envoi rejoué. */
const SKIP = ["host", "content-length", "connection", "transfer-encoding", "expect", "accept-encoding"];
const when = (ms: number) => new Date(ms).toLocaleTimeString("fr-FR");
const pretty = (body: string) => {
  try {
    return JSON.stringify(JSON.parse(body), null, 2);
  } catch {
    return body;
  }
};

/** Webhooks reçus (Stripe, GitHub, PayPal…) : adresse locale, partageable sur Internet, et rejeu vers le projet. */
export default function WebhooksCard() {
  const s = useApp((s) => s);
  const [running, setRunning] = useState(false);
  const [hooks, setHooks] = useState<Hook[]>([]);
  const [selected, setSelected] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const project = profileProjects(s).find((p) => p.id === s.workingOn?.id && p.localUrl) ?? profileProjects(s).find((p) => p.localUrl);
  const [target, setTarget] = useState(project?.localUrl ?? "http://localhost");
  const tunnel = s.tunnels.find((t) => t.port === PORT && !t.projectId);

  useEffect(() => {
    webhooksState().then((st) => {
      setRunning(st.running);
      setHooks(st.hooks);
    });
    const off = listen<Hook>("webhook", (e) => setHooks((h) => [...h.slice(-99), e.payload]));
    return () => void off.then((f) => f());
  }, []);

  const toggle = () =>
    (running ? Promise.all([webhooksStop(), tunnel && tunnelStop(tunnel.id)]) : webhooksStart()).then(() => setRunning(!running), (e) => toast(String(e)));
  const hook = hooks.find((h) => h.id === selected) ?? null;

  const replay = async (h: Hook) => {
    setBusy(true);
    try {
      const r = await apiSend({
        method: h.method,
        url: target.trim().replace(/\/+$/, "") + h.path,
        headers: h.headers.filter(([k]) => !SKIP.includes(k.toLowerCase())),
        body: h.body || null,
      });
      toast(`Rejoué : ${r.status} ${r.statusText} (${r.elapsedMs} ms)`);
    } catch (e) {
      toast(String(e));
    }
    setBusy(false);
  };

  return (
    <section className="flex flex-col gap-3">
      <h2 className="text-[11px] font-semibold uppercase tracking-[.06em] text-text-3">Webhooks reçus</h2>
      <div className="flex flex-wrap items-center gap-3 p-3 rounded-[10px] border border-border bg-surface">
        <span className={`w-2 h-2 rounded-full flex-none ${running ? "bg-green" : "bg-text-3"}`} />
        <span className="flex-1 min-w-[200px]">
          Adresse locale <span className="font-mono text-[13px] text-text-2">http://127.0.0.1:{PORT}</span>
          {tunnel && (
            <button className="ml-2 inline-flex items-center gap-1 font-mono text-[13px] text-accent hover:underline" title="Copier l'adresse publique" onClick={() => copyLink(tunnel.url)}>
              {tunnel.url}
              <Copy size={12} />
            </button>
          )}
          <span className="block text-[12.5px] text-text-3">
            Chaque requête est gardée ici (en mémoire seulement) et reçoit « 200 ok ». Partage l'adresse pour la donner à Stripe, GitHub ou PayPal.
          </span>
        </span>
        {running && !tunnel && (
          <button className={btn} onClick={() => share({ port: PORT })}>
            <Globe size={14} />
            Partager sur Internet
          </button>
        )}
        <button className={btn} onClick={toggle}>
          {running ? "Arrêter" : "Démarrer"}
        </button>
      </div>

      <div className="flex gap-3 min-h-[300px] max-[900px]:flex-col">
        <div className="w-[300px] max-[900px]:w-auto flex-none flex flex-col rounded-[10px] border border-border bg-surface overflow-hidden">
          <div className="flex items-center h-9 px-3 border-b border-border">
            <span className="flex-1 text-[11px] font-semibold uppercase tracking-[.06em] text-text-3">Reçus ({hooks.length})</span>
            {!!hooks.length && (
              <button className="text-[12.5px] text-text-3 hover:text-red" onClick={() => webhooksClear().then(() => (setHooks([]), setSelected(null)))}>
                Tout effacer
              </button>
            )}
          </div>
          <div className="flex-1 overflow-auto">
            {!hooks.length ? (
              <p className="p-3 text-[13px] text-text-3">{running ? "Aucune requête pour l'instant." : "Démarre le serveur pour recevoir des webhooks."}</p>
            ) : (
              [...hooks].reverse().map((h) => (
                <button key={h.id} onClick={() => setSelected(h.id)} className={`w-full flex flex-col gap-0.5 px-3 py-2 border-b border-border text-left ${h.id === selected ? "bg-surface-2" : "hover:bg-hover"}`}>
                  <span className="font-mono text-[12.5px] truncate">
                    <b className="font-semibold">{h.method}</b> {h.path}
                  </span>
                  <span className="text-[12px] text-text-3">
                    {when(h.time)} · {h.size} octets
                  </span>
                </button>
              ))
            )}
          </div>
        </div>

        <div className="flex-1 min-w-0 flex flex-col rounded-[10px] border border-border bg-surface overflow-hidden">
          {!hook ? (
            <div className="flex-1 grid place-items-center text-text-3">
              <Webhook size={28} />
            </div>
          ) : (
            <>
              <div className="flex flex-wrap items-center gap-2 p-3 border-b border-border">
                <span className="text-[12.5px] text-text-3">Rejouer vers</span>
                <input value={target} onChange={(e) => setTarget(e.target.value)} className="flex-1 min-w-[180px] h-[30px] px-2.5 rounded-[7px] border border-border bg-bg font-mono text-[12.5px] outline-none" />
                <span className="font-mono text-[12.5px] text-text-3 truncate max-w-[200px]">{hook.path}</span>
                <button className={btn} disabled={busy} onClick={() => replay(hook)}>
                  <Send size={14} />
                  {busy ? "Envoi…" : "Rejouer"}
                </button>
              </div>
              <div className="flex-1 overflow-auto p-3 flex flex-col gap-3">
                <table className="text-[12.5px]">
                  <tbody>
                    {hook.headers.map(([k, v], i) => (
                      <tr key={i} className="align-top">
                        <td className="pr-3 py-0.5 font-mono text-text-3 whitespace-nowrap">{k}</td>
                        <td className="py-0.5 font-mono text-text-2 break-all select-text">{v}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
                {hook.body && (
                  <pre className="max-h-[360px] overflow-auto p-3 rounded-[8px] border border-border bg-bg font-mono text-[12.5px] whitespace-pre-wrap break-all select-text">{pretty(hook.body)}</pre>
                )}
              </div>
            </>
          )}
        </div>
      </div>
    </section>
  );
}
