import { useEffect, useRef } from "react";
import { Plus, SquareTerminal, X } from "lucide-react";
import { setState, useApp } from "../../lib/store";
import type { ModuleDef } from "../registry";
import { closeTerminal, openTerminal, views } from "./terminals";

const newBtn = "h-[28px] flex flex-none items-center gap-1.5 px-2.5 rounded-[6px] text-[13px] font-medium text-text-2 hover:bg-hover hover:text-text";

/** Terminal intégré (§11.3) : onglets, PowerShell par défaut. */
export default function TerminalView(_: { module: ModuleDef; sub?: string }) {
  const tabs = useApp((s) => s.terminals);
  const active = useApp((s) => s.activeTerminal);
  const box = useRef<HTMLDivElement>(null);

  // Rattache le terminal actif à la vue ; détaché, il continue de recevoir la sortie
  useEffect(() => {
    const v = active !== null ? views.get(active) : undefined;
    const container = box.current;
    if (!v || !container) return;
    container.appendChild(v.el);
    if (!v.opened) {
      v.term.open(v.el);
      v.opened = true;
    }
    const fit = () => {
      try {
        v.fit.fit();
      } catch {
        // vue cachée : pas de taille à mesurer
      }
    };
    fit();
    v.term.focus();
    const ro = new ResizeObserver(fit);
    ro.observe(container);
    return () => {
      ro.disconnect();
      v.el.remove();
    };
  }, [active, tabs.length > 0]);

  return (
    <div className="h-full flex flex-col">
      <div className="h-[40px] flex-none flex items-center gap-1 px-2 border-b border-border overflow-x-auto">
        {tabs.map((t) => (
          <div
            key={t.id}
            onClick={() => setState({ activeTerminal: t.id })}
            className={`h-[30px] flex flex-none items-center gap-2 pl-3 pr-1 rounded-[7px] cursor-pointer whitespace-nowrap ${
              t.id === active ? "bg-surface-2 text-text" : "text-text-2 hover:bg-hover hover:text-text"
            }`}
          >
            <SquareTerminal size={14} className={t.exited ? "text-text-3" : "text-green"} />
            <span className="font-medium">{t.title}</span>
            <button
              title="Fermer"
              onClick={(e) => {
                e.stopPropagation();
                closeTerminal(t.id);
              }}
              className="w-[22px] h-[22px] grid place-items-center rounded-[5px] text-text-3 hover:bg-hover hover:text-text"
            >
              <X size={13} />
            </button>
          </div>
        ))}
        <button className={newBtn} title="Nouveau terminal PowerShell" onClick={() => openTerminal("powershell")}>
          <Plus size={14} />
          PowerShell
        </button>
        <button className={newBtn} title="Nouvelle invite de commandes" onClick={() => openTerminal("cmd")}>
          <Plus size={14} />
          Invite de commandes
        </button>
      </div>
      {tabs.length ? (
        <div ref={box} className="flex-1 min-h-0 p-2 pl-3 bg-bg" />
      ) : (
        <div className="flex-1 grid place-items-center text-text-3">
          <div className="flex flex-col items-center gap-3">
            <SquareTerminal size={30} />
            Aucun terminal ouvert.
            <button
              className="h-[34px] inline-flex items-center gap-2 px-3.5 rounded-[8px] font-semibold border border-accent bg-accent text-white hover:brightness-110"
              onClick={() => openTerminal("powershell")}
            >
              <Plus size={15} />
              Ouvrir PowerShell
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
