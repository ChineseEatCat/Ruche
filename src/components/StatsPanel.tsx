import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { AppWindow, Cpu, Globe, Server, Square, X } from "lucide-react";
import { getState, setState, toast, useApp, type State } from "../lib/store";
import { closeWebSpace } from "../lib/tauri";
import { webTarget } from "../modules/webspaces/targets";
import { runLabel } from "../modules/projects/projects";

interface Group {
  kind: "app" | "web" | "process" | "other";
  ids: string[];
  names: string[];
  memory: number;
  processes: number;
}
export interface AppStats {
  total: number;
  ram: number;
  groups: Group[];
}

export const appStats = () => invoke<AppStats>("app_stats");
const statsStop = (id: string) => invoke<void>("stats_stop", { id });

export const formatBytes = (n: number) =>
  n >= 1e9 ? `${(n / 1e9).toLocaleString("fr-FR", { maximumFractionDigits: 1 })} Go` : `${Math.round(n / 1e6).toLocaleString("fr-FR")} Mo`;

/** Nom d'une page web (`mail/gmail-perso`, `mcd`…). */
function pageName(s: State, key: string) {
  if (key === "mcd") return "MCD / MLD";
  const [module, ...rest] = key.split("/");
  return webTarget(s, module, rest.join("/"))?.name ?? key;
}

/** Nom d'un processus suivi : service, script de projet, Merise Studio, PHP FastCGI. */
function processName(s: State, id: string) {
  if (id === "mcd") return "Merise Studio (serveur)";
  if (id.startsWith("fcgi:")) return `PHP FastCGI :${id.slice(5)}`;
  if (id.startsWith("project:")) {
    const [, pid, script] = id.split(":");
    const p = s.projects.find((x) => x.id === pid);
    return `${p?.name ?? "Projet"} · ${runLabel(p?.kind ?? "", script ?? p?.npmScript ?? "")}`;
  }
  return s.servicesConfig?.services.find((x) => x.id === id)?.name ?? id;
}

const ICONS = { app: AppWindow, web: Globe, process: Server, other: Cpu };
const COLORS = { app: "var(--color-accent)", web: "#4cb3ff", process: "#3dd68c", other: "#8b8b93" };
const iconBtn = "w-[30px] h-[30px] rounded-[6px] grid place-items-center text-text-2 hover:bg-hover hover:text-text";
const close = () => setState({ statsPanel: false });

/** Mémoire utilisée par Ruche, par interface, pages web et processus lancés ; fermer ou arrêter ce qui pèse. */
export default function StatsPanel() {
  const s = useApp((s) => s);
  const [stats, setStats] = useState<AppStats | null>(null);

  const load = () => appStats().then(setStats, () => {});
  useEffect(() => {
    load();
    const t = setInterval(load, 3000);
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && close();
    window.addEventListener("keydown", onKey);
    return () => {
      clearInterval(t);
      window.removeEventListener("keydown", onKey);
    };
  }, []);

  const closePages = async (ids: string[]) => {
    for (const id of ids) await closeWebSpace(id).catch(() => {});
    // La vue affichée revient sur ses cartes : sa page vient d'être fermée
    const v = getState().view;
    if (ids.some((id) => id.startsWith(`${v.module}/`) || id === v.module)) setState({ view: { module: v.module === "mcd" ? "home" : v.module } });
    load();
  };
  const stop = (id: string) => statsStop(id).then(load, (e) => toast(String(e)));

  const label = (g: Group) =>
    g.kind === "app" ? "Interface de Ruche" : g.kind === "web" ? g.ids.map((id) => pageName(s, id)).join(", ") : g.kind === "process" ? processName(s, g.ids[0]) : g.names[0];
  const detail = (g: Group) =>
    `${g.kind === "web" ? "Pages web" : g.kind === "process" ? "Lancé par Ruche" : g.kind === "app" ? "Fenêtre et WebView2" : "Autre processus"} · ${g.processes} processus`;

  return (
    <>
      <div className="fixed inset-0 top-[52px] z-30" onClick={close} />
      <aside className="anim-panel fixed z-40 top-[52px] right-0 bottom-0 w-[400px] flex flex-col bg-sidebar border-l border-border">
        <header className="h-[52px] flex-none flex items-center gap-1 pl-4 pr-2 border-b border-border">
          <h2 className="flex-1 font-semibold text-[15px]">Ressources</h2>
          <button className={iconBtn} title="Fermer" onClick={close}>
            <X size={16} />
          </button>
        </header>
        {!stats ? (
          <p className="p-4 text-text-3">Mesure en cours…</p>
        ) : (
          <div className="flex-1 overflow-auto p-4 flex flex-col gap-4">
            <div>
              <div className="text-[28px] font-bold tracking-[-0.02em]">{formatBytes(stats.total)}</div>
              <div className="text-text-3 text-[13px]">
                utilisés par Ruche{stats.ram > 0 && ` · ${((stats.total / stats.ram) * 100).toFixed(1)} % des ${formatBytes(stats.ram)} du PC`}
              </div>
            </div>
            <div className="flex h-2.5 rounded-full overflow-hidden bg-surface-2">
              {stats.groups.map((g, i) => (
                <span key={i} style={{ width: `${(g.memory / Math.max(1, stats.total)) * 100}%`, background: COLORS[g.kind], opacity: 1 - Math.min(i, 6) * 0.1 }} />
              ))}
            </div>
            <div className="flex flex-col gap-1">
              {stats.groups
                .filter((g) => g.memory > 0)
                .map((g, i) => {
                  const Icon = ICONS[g.kind];
                  return (
                    <div key={`${g.kind}-${g.ids.join()}-${g.names.join()}-${i}`} className="group flex items-center gap-3 -mx-2 px-2 py-2 rounded-[8px] hover:bg-hover">
                      <Icon size={16} className="flex-none text-text-2" />
                      <div className="flex-1 min-w-0">
                        <div className="font-medium truncate" title={label(g)}>
                          {label(g)}
                        </div>
                        <div className="text-[12px] text-text-3">{detail(g)}</div>
                      </div>
                      <span className="text-[13px] font-semibold tabular-nums">{formatBytes(g.memory)}</span>
                      {g.kind === "web" && (
                        <button className={`${iconBtn} opacity-0 group-hover:opacity-100`} title="Fermer ces pages (la session reste)" onClick={() => closePages(g.ids)}>
                          <X size={15} />
                        </button>
                      )}
                      {g.kind === "process" && (
                        <button className={`${iconBtn} opacity-0 group-hover:opacity-100`} title="Arrêter" onClick={() => stop(g.ids[0])}>
                          <Square size={13} />
                        </button>
                      )}
                    </div>
                  );
                })}
            </div>
            <p className="text-[12px] text-text-3">
              Mémoire privée de chaque processus, comme le Gestionnaire des tâches. Les pages d'une même session (Discord, Drive, espaces…) partagent leurs
              processus et sont comptées ensemble.
            </p>
          </div>
        )}
      </aside>
    </>
  );
}
