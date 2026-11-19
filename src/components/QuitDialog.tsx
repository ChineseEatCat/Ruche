import { useEffect } from "react";
import { listen } from "@tauri-apps/api/event";
import { GitBranch } from "lucide-react";
import { getState, navigate, setState, useApp } from "../lib/store";
import { appQuit, projectsPending, quitCancel } from "../lib/tauri";

/** Quitter : rappel des projets avec du travail non commité ou non poussé, sinon fermeture directe. */
export async function requestQuit() {
  if (!getState().closeCheck) return appQuit();
  const pending = await projectsPending().catch(() => []);
  if (!pending.length) return appQuit();
  setState({ quitCheck: pending });
}

const cancel = () => {
  setState({ quitCheck: null });
  quitCancel().catch(() => {});
};

const btn = "h-[34px] inline-flex items-center gap-2 px-3.5 rounded-[8px] font-semibold border border-border bg-surface text-text hover:bg-surface-2";
const plural = (n: number, word: string) => `${n} ${word}${n > 1 ? "s" : ""}`;

export default function QuitDialog() {
  const pending = useApp((s) => s.quitCheck);
  // Sélecteurs sans nouveau tableau : useSyncExternalStore boucle si l'instantané change à chaque lecture
  const config = useApp((s) => s.servicesConfig);
  const status = useApp((s) => s.serviceStatus);
  const projects = useApp((s) => s.projects);
  const terminals = useApp((s) => s.terminals.filter((t) => !t.exited).length);
  // Ce qui s'arrête avec Ruche : services et scripts lancés par elle (sauf « laisser tourner »), terminaux
  const stops = config?.keepRunning
    ? []
    : status
        .filter((x) => x.state === "running")
        .map((x) => config?.services.find((c) => c.id === x.id)?.name ?? projects.find((p) => x.id.startsWith(`project:${p.id}`))?.name ?? x.id);

  useEffect(() => {
    // ✕, Alt+F4 ou « Quitter » du menu de la zone de notification
    const off = listen("quit-requested", () => requestQuit());
    return () => void off.then((f) => f());
  }, []);
  if (!pending) return null;

  return (
    <div className="fixed inset-0 z-50 grid place-items-center bg-black/50 anim-overlay" onClick={cancel}>
      <div className="w-[480px] max-w-[92vw] flex flex-col gap-4 p-5 rounded-[12px] border border-border bg-sidebar" onClick={(e) => e.stopPropagation()}>
        <div>
          <h2 className="font-semibold text-[16px]">Avant de fermer</h2>
          <p className="text-[13px] text-text-3 mt-1">Ces projets ont du travail pas encore poussé sur Git.</p>
        </div>
        <div className="flex flex-col gap-1 max-h-[45vh] overflow-auto">
          {pending.map((p) => (
            <button
              key={p.id}
              className="flex items-center gap-3 px-3 py-2 rounded-[8px] text-left hover:bg-hover"
              title="Ouvrir le projet"
              onClick={() => {
                cancel();
                navigate({ module: "projects", sub: p.id });
              }}
            >
              <GitBranch size={15} className="text-text-2 flex-none" />
              <span className="flex-1 font-medium truncate">{p.name}</span>
              <span className="text-[12.5px] text-text-3">
                {[p.changes && plural(p.changes, "fichier") + " modifié" + (p.changes > 1 ? "s" : ""), p.ahead && plural(p.ahead, "commit") + " à pousser"].filter(Boolean).join(" · ")}
              </span>
            </button>
          ))}
        </div>
        {(stops.length > 0 || terminals > 0) && (
          <p className="text-[12.5px] text-text-3">
            En fermant : {[stops.length && `${stops.join(", ")} s'arrête${stops.length > 1 ? "nt" : ""}`, terminals && `${plural(terminals, "terminal")} se ferme${terminals > 1 ? "nt" : ""}`].filter(Boolean).join(" ; ")}.
          </p>
        )}
        <div className="flex items-center gap-2">
          <label className="flex-1 flex items-center gap-2 text-[12.5px] text-text-3 cursor-pointer">
            <input type="checkbox" onChange={(e) => setState({ closeCheck: !e.target.checked })} />
            Ne plus vérifier
          </label>
          <button className={btn} onClick={cancel}>
            Annuler
          </button>
          <button className={`${btn} hover:bg-[#c42b1c] hover:border-[#c42b1c] hover:text-white`} onClick={() => appQuit()}>
            Fermer quand même
          </button>
        </div>
      </div>
    </div>
  );
}
