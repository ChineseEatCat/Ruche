import { Play, Square } from "lucide-react";
import Empty from "../../components/Empty";
import { navigate, useApp } from "../../lib/store";
import { start, statusOf, stop } from "./services";
import { DOT } from "./ServicesView";

/** Services en marche et arrêtés, avec démarrer / arrêter. */
export function ServicesWidget() {
  const s = useApp((s) => s);
  const services = s.servicesConfig?.services ?? [];
  if (!services.length) {
    return <Empty action={{ label: "Ouvrir Services", run: () => navigate({ module: "services" }) }}>Aucun service configuré.</Empty>;
  }
  return (
    <div className="flex flex-col -mx-2">
      {services.map((svc) => {
        const state = statusOf(s, svc.id);
        const running = state === "running";
        return (
          <div key={svc.id} className="h-10 flex items-center gap-3 px-2 rounded-[7px] hover:bg-hover">
            <span className={`w-2 h-2 rounded-full flex-none ${DOT[state]}`} />
            <button className="flex-1 text-left font-medium truncate" onClick={() => navigate({ module: "services" })}>
              {svc.name}
            </button>
            <span className="text-[12.5px] text-text-3">:{svc.port}</span>
            <button
              disabled={!svc.binary}
              title={running ? `Arrêter ${svc.name}` : `Démarrer ${svc.name}`}
              onClick={() => (running ? stop(svc.id) : start(svc.id))}
              className="w-7 h-7 rounded-[6px] grid place-items-center text-text-2 hover:bg-surface-2 hover:text-text disabled:opacity-40"
            >
              {running ? <Square size={13} /> : <Play size={13} />}
            </button>
          </div>
        );
      })}
    </div>
  );
}
