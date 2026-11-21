import { useEffect, useMemo, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Bell, Gauge, Lock, Minus, Square, WifiOff, X } from "lucide-react";
import { endWork } from "../modules/projects/projects";
import { elapsed, endPresentation } from "../modules/projects/presentation";
import { navigate, setState, useApp } from "../lib/store";
import Breadcrumbs from "./Breadcrumbs";
import SearchBar from "./SearchBar";
import { appStats, formatBytes } from "./StatsPanel";

const appWindow = getCurrentWindow();

const winBtn = "w-[46px] h-full grid place-items-center text-text-2 hover:bg-hover";

export default function TitleBar() {
  const history = useApp((s) => s.notificationHistory);
  const profile = useApp((s) => s.activeProfile);
  const panel = useApp((s) => s.notificationPanel);
  const unread = useMemo(() => history.filter((n) => !n.read && n.profileId === profile).length, [history, profile]);
  const online = useApp((s) => s.online);
  const stats = useApp((s) => s.statsPanel);
  const canLock = useApp((s) => s.lock.enabled && s.unlocked);
  const work = useApp((s) => s.projects.find((p) => p.id === s.workingOn?.id));
  // Mémoire totale, relue toutes les 10 s
  const [memory, setMemory] = useState<number | null>(null);
  useEffect(() => {
    const load = () => appStats().then((x) => setMemory(x.total), () => {});
    load();
    const t = setInterval(load, 10_000);
    return () => clearInterval(t);
  }, []);

  return (
    <header data-tauri-drag-region className="h-[52px] flex-none flex items-center gap-4 pl-5 border-b border-border">
      <Breadcrumbs />
      <SearchBar />

      {!online && (
        <span
          className="h-[26px] flex items-center gap-1.5 px-2.5 rounded-full bg-yellow/10 border border-yellow/25 text-yellow text-[12.5px] font-semibold"
          title="Pas de connexion Internet : GitHub, l'agenda et les pages web reprennent au retour de la connexion"
        >
          <WifiOff size={13} />
          Hors ligne
        </span>
      )}

      <PresentationChip />

      {work && (
        <div className="flex items-center h-[30px] rounded-[6px] border border-border text-[12.5px] text-text-2">
          <button className="h-full flex items-center gap-1.5 pl-2 pr-2.5 max-w-[170px] hover:text-text" title="Projet en cours" onClick={() => navigate({ module: "projects", sub: work.id })}>
            <span className="w-1.5 h-1.5 rounded-full bg-green flex-none" />
            <span className="truncate">{work.name}</span>
          </button>
          <button className="h-full px-2 border-l border-border text-text-3 hover:text-text" title="Terminer : arrête ce que le lancement a démarré" onClick={() => endWork()}>
            <Square size={10} />
          </button>
        </div>
      )}

      {canLock && (
        <button className="w-[30px] h-[30px] rounded-[6px] grid place-items-center text-text-2 hover:bg-hover hover:text-text" title="Verrouiller maintenant" onClick={() => setState({ unlocked: false })}>
          <Lock size={15} />
        </button>
      )}

      <button
        className={`h-[30px] flex items-center gap-1.5 px-2 rounded-[6px] text-[12.5px] tabular-nums hover:bg-hover hover:text-text ${
          stats ? "bg-surface-2 text-text" : "text-text-3"
        }`}
        title="Mémoire utilisée par Ruche"
        aria-expanded={stats}
        onClick={() => setState({ statsPanel: !stats, notificationPanel: false })}
      >
        <Gauge size={15} />
        {memory !== null && formatBytes(memory)}
      </button>

      <button
        className={`relative w-[30px] h-[30px] rounded-[6px] grid place-items-center hover:bg-hover hover:text-text ${
          panel ? "bg-surface-2 text-text" : "text-text-2"
        }`}
        title="Notifications"
        aria-expanded={panel}
        onClick={() => setState({ notificationPanel: !panel, statsPanel: false })}
      >
        <Bell size={16} />
        {unread > 0 && (
          <span className="absolute -top-0.5 -right-0.5 min-w-4 h-4 px-1 rounded-full bg-red text-white text-[10px] font-bold grid place-items-center">
            {unread}
          </span>
        )}
      </button>

      <div className="flex h-full">
        <button className={winBtn} title="Réduire" onClick={() => appWindow.minimize()}>
          <Minus size={15} />
        </button>
        <button className={winBtn} title="Agrandir" onClick={() => appWindow.toggleMaximize()}>
          <Square size={13} />
        </button>
        <button className={`${winBtn} hover:bg-[#c42b1c] hover:text-white`} title="Fermer" onClick={() => appWindow.close()}>
          <X size={15} />
        </button>
      </div>
    </header>
  );
}

/** Chrono de la soutenance en cours, avec le bouton pour la terminer. */
function PresentationChip() {
  const presentation = useApp((s) => s.presentation);
  const [, tick] = useState(0);
  useEffect(() => {
    if (!presentation) return;
    const t = setInterval(() => tick((x) => x + 1), 1000);
    return () => clearInterval(t);
  }, [presentation]);
  if (!presentation) return null;
  return (
    <div className="flex items-center h-[30px] rounded-[6px] border border-accent/40 bg-accent-soft text-[12.5px] text-text">
      <button className="h-full flex items-center gap-1.5 pl-2 pr-2.5 tabular-nums" title="Soutenance en cours" onClick={() => navigate({ module: "projects", sub: presentation.projectId })}>
        Soutenance {elapsed(presentation.start)}
      </button>
      <button className="h-full px-2 border-l border-accent/40 text-text-2 hover:text-text" title="Terminer la soutenance" onClick={endPresentation}>
        <Square size={10} />
      </button>
    </div>
  );
}
