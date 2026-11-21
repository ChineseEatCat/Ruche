import { useEffect, useRef, useState } from "react";
import { AlertTriangle, Play, RotateCw, Settings, Square } from "lucide-react";
import { navigate, toast, useApp } from "../../lib/store";
import { killPortOwner, portOwner, type ProcessInfo, type ServiceConfig } from "../../lib/tauri";
import { loadLogs, restart, start, statusOf, stop } from "./services";
import TunnelCard from "./TunnelCard";
import DevMailCard from "./DevMailCard";

export const DOT = { running: "bg-green", stopped: "bg-text-3", error: "bg-red" };
const LABEL = { running: "En marche", stopped: "Arrêté", error: "Erreur" };

const btn =
  "h-[30px] inline-flex items-center gap-1.5 px-3 rounded-[7px] font-semibold border border-border bg-surface hover:bg-surface-2 disabled:opacity-40 disabled:pointer-events-none";

function ServiceRow({ svc, selected, onSelect }: { svc: ServiceConfig; selected: boolean; onSelect: () => void }) {
  const s = useApp((s) => s);
  const state = statusOf(s, svc.id);
  const status = s.serviceStatus.find((x) => x.id === svc.id);
  const [owner, setOwner] = useState<ProcessInfo | null>(null);
  const [confirm, setConfirm] = useState(false);

  const checkPort = () => portOwner(svc.port).then(setOwner).catch(() => setOwner(null));

  // Conflit de port : vérifié quand le service est arrêté (sinon c'est lui qui occupe le port),
  // et revérifié toutes les 2 s : le port se libère un peu après l'arrêt, ou par un autre programme
  useEffect(() => {
    setConfirm(false);
    if (state === "running") {
      setOwner(null);
      return;
    }
    checkPort();
    const timer = setInterval(checkPort, 2000);
    return () => clearInterval(timer);
  }, [state, svc.port]);

  const kill = async () => {
    setConfirm(false);
    try {
      await killPortOwner(svc.port, owner!.pid);
      toast(`${owner!.name} arrêté, port ${svc.port} libéré`);
    } catch (e) {
      toast(String(e));
    }
    checkPort();
  };

  return (
    <div
      onClick={onSelect}
      className={`flex items-center gap-4 px-4 py-3 rounded-[10px] border cursor-pointer ${
        selected ? "bg-surface-2 border-border-strong" : "bg-surface border-border hover:bg-surface-2"
      }`}
    >
      <span className={`w-2.5 h-2.5 rounded-full flex-none ${DOT[state]}`} title={LABEL[state]} />
      <div className="flex-1 min-w-0">
        <div className="flex items-center gap-2">
          <span className="font-semibold">{svc.name}</span>
          <span className="text-[12.5px] text-text-3">port {svc.port}</span>
          <span className="text-[12.5px] text-text-3">· {LABEL[state]}{status?.pid ? ` (PID ${status.pid})` : ""}</span>
        </div>
        <div className="text-[12.5px] text-text-3 truncate" title={svc.binary ?? undefined}>
          {svc.binary ?? "Programme non configuré"}
        </div>
        {status?.message && <div className="text-[12.5px] text-red mt-0.5">{status.message}</div>}
        {owner && (
          <div className="flex items-center gap-1.5 text-[12.5px] text-yellow mt-0.5" onClick={(e) => e.stopPropagation()}>
            <AlertTriangle size={13} />
            Port {svc.port} déjà utilisé par {owner.name} (PID {owner.pid})
            {confirm ? (
              <>
                <span className="ml-2 text-text-2">Arrêter {owner.name} ?</span>
                <button className="font-semibold text-red hover:underline" onClick={kill}>
                  Oui
                </button>
                <button className="text-text-2 hover:underline" onClick={() => setConfirm(false)}>
                  Annuler
                </button>
              </>
            ) : (
              <button className="ml-2 font-semibold underline-offset-2 hover:underline" onClick={() => setConfirm(true)}>
                Arrêter ce processus
              </button>
            )}
          </div>
        )}
      </div>
      <div className="flex gap-1.5" onClick={(e) => e.stopPropagation()}>
        {state === "running" ? (
          <>
            <button className={btn} onClick={() => stop(svc.id)}>
              <Square size={13} />
              Arrêter
            </button>
            <button className={btn} onClick={() => restart(svc.id)} title="Redémarrer">
              <RotateCw size={13} />
            </button>
          </>
        ) : (
          <button className={btn} disabled={!svc.binary} onClick={() => start(svc.id)}>
            <Play size={13} />
            Démarrer
          </button>
        )}
      </div>
    </div>
  );
}

/** Services (§6.11) : statuts, démarrer / arrêter / redémarrer, logs en direct. */
export default function ServicesView() {
  const config = useApp((s) => s.servicesConfig);
  const logs = useApp((s) => s.serviceLogs);
  const [picked, setPicked] = useState("apache");
  // Service retiré : on retombe sur le premier
  const selected = config?.services.some((s) => s.id === picked) ? picked : (config?.services[0]?.id ?? "");
  const logEnd = useRef<HTMLDivElement>(null);
  const lines = logs[selected] ?? [];

  useEffect(() => {
    loadLogs(selected).catch(() => {});
  }, [selected]);

  // Accolades : scrollIntoView renvoie une Promise dans les Chromium récents, un effet ne doit rien retourner
  useEffect(() => {
    logEnd.current?.scrollIntoView({ block: "end" });
  }, [lines.length, selected]);

  if (!config) return <p className="text-text-3">Chargement des services…</p>;
  const name = config.services.find((s) => s.id === selected)?.name;

  return (
    <div className="h-full flex flex-col gap-5">
      <div className="flex items-center">
        <h1 className="flex-1 text-[26px] font-bold tracking-[-0.02em]">Services</h1>
        <button className={btn} onClick={() => navigate({ module: "settings" })}>
          <Settings size={14} />
          Configurer
        </button>
      </div>

      <div className="flex flex-col gap-2">
        {config.services.map((svc) => (
          <ServiceRow key={svc.id} svc={svc} selected={svc.id === selected} onSelect={() => setPicked(svc.id)} />
        ))}
      </div>

      <TunnelCard />

      <section className="flex-1 min-h-[240px] flex flex-col bg-surface border border-border rounded-[10px]">
        <h2 className="px-4 py-2.5 border-b border-border text-[11px] font-semibold uppercase tracking-[.06em] text-text-3">
          Logs · {name}
        </h2>
        <div className="flex-1 overflow-auto px-4 py-3 font-mono text-[12.5px] leading-relaxed text-text-2 select-text whitespace-pre-wrap">
          {lines.length ? lines.map((l, i) => <div key={i}>{l}</div>) : <span className="text-text-3">Aucun log.</span>}
          <div ref={logEnd} />
        </div>
      </section>

      <DevMailCard />
    </div>
  );
}
