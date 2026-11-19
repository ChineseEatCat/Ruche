import { useState } from "react";
import { Download } from "lucide-react";
import { setState, toast, useApp } from "../../lib/store";
import { nodeDownload, projectGitSync, projectUpdate, type NodeCheck, type Project } from "../../lib/tauri";
import { DownloadProgress, NODE_SOURCES, useDownloadProgress } from "../services/ServiceCards";
import { launchProject, projectFields } from "./projects";

const btn =
  "h-[34px] inline-flex items-center gap-2 px-3.5 rounded-[8px] font-semibold border border-border bg-surface text-text hover:bg-surface-2 disabled:opacity-40";
const primary = `${btn} border-accent bg-accent text-white hover:bg-accent hover:brightness-110`;
const input = "h-[34px] px-3 rounded-[8px] border border-border bg-bg text-text outline-none focus:border-border-strong";

const close = () => setState({ nodePrompt: null });

function Dialog({ project: p, check }: { project: Project; check: NodeCheck }) {
  const [picked, setPicked] = useState(check.installed[0]?.version ?? "");
  const [progress, setProgress] = useDownloadProgress("node");

  const download = () => {
    setProgress({ received: 0, total: 1 });
    nodeDownload(check.candidate!)
      .then(() => {
        close();
        launchProject(p);
      })
      .catch((e) => {
        setProgress(null);
        toast(String(e));
      });
  };

  // Version choisie retenue pour ce projet (fiche projet > Node.js)
  const use = () =>
    projectUpdate(p.id, { ...projectFields(p), nodeVersion: picked })
      .then((projects) => {
        setState({ projects, nodePrompt: null });
        launchProject(projects.find((x) => x.id === p.id) ?? p);
      })
      .catch((e) => toast(String(e)));

  return (
    <div className="fixed inset-0 z-40 grid place-items-center bg-black/50 anim-overlay" onMouseDown={(e) => e.target === e.currentTarget && !progress && close()}>
      <div role="dialog" aria-label="Version de Node.js" className="w-[460px] flex flex-col gap-4 p-5 bg-surface border border-border rounded-[10px]">
        <div>
          <h2 className="text-[17px] font-semibold">Version de Node.js</h2>
          <p className="mt-1.5 text-text-2">
            {check.spec ? (
              <>
                « {p.name} » demande Node <span className="font-semibold text-text">{check.spec}</span> ({check.source}), mais aucune version
                installée ne correspond.
              </>
            ) : (
              <>« {p.name} » a besoin de Node.js, mais aucune version n'est installée.</>
            )}
          </p>
        </div>

        {progress ? (
          <DownloadProgress kind="node" progress={progress} />
        ) : check.candidate ? (
          <button className={`${primary} self-start`} onClick={download}>
            <Download size={15} />
            Télécharger Node {check.candidate}
          </button>
        ) : (
          <p className="text-[13px] text-text-3">Aucune version téléchargeable trouvée (pas de connexion ?).</p>
        )}

        {!progress && check.installed.length > 0 && (
          <div className="flex flex-col gap-1.5">
            <span className="text-[13px] text-text-2">Ou utiliser une version déjà installée pour ce projet :</span>
            <div className="flex gap-1.5">
              <select className={`${input} flex-1`} value={picked} onChange={(e) => setPicked(e.target.value)} aria-label="Version installée">
                {check.installed.map((n) => (
                  <option key={n.version} value={n.version}>
                    {n.version} · {NODE_SOURCES[n.source]}
                  </option>
                ))}
              </select>
              <button className={btn} onClick={use}>
                Utiliser
              </button>
            </div>
          </div>
        )}

        {!progress && (
          <button className="self-end text-[13px] font-semibold text-text-2 hover:text-text" onClick={close}>
            Annuler
          </button>
        )}
      </div>
    </div>
  );
}

/** Lancement d'un projet dont la version de Node.js n'est pas installée : télécharger, ou en choisir une autre. */
/** Avant de lancer : le dépôt distant a de nouveaux commits. */
export function PullPrompt() {
  const prompt = useApp((s) => s.pullPrompt);
  const [busy, setBusy] = useState(false);
  if (!prompt) return null;
  const { project: p, behind } = prompt;
  const close = () => setState({ pullPrompt: null });
  const go = (pull: boolean) => async () => {
    if (pull) {
      setBusy(true);
      try {
        toast(await projectGitSync(p.id, "pull"));
      } catch (e) {
        // Pull impossible (modifications locales, historique divergent) : on reste ici, « Lancer sans pull » reste possible
        setBusy(false);
        return toast(`Pull impossible : ${e}`);
      }
      setBusy(false);
    }
    close();
    launchProject(p, true);
  };
  return (
    <div className="fixed inset-0 z-50 grid place-items-center bg-black/50 anim-overlay" onClick={close}>
      <div className="w-[440px] max-w-[92vw] flex flex-col gap-4 p-5 rounded-[12px] border border-border bg-sidebar" onClick={(e) => e.stopPropagation()}>
        <div>
          <h2 className="font-semibold text-[16px]">{p.name} n'est pas à jour</h2>
          <p className="text-[13px] text-text-2 mt-1">
            Le dépôt distant a {behind} commit{behind > 1 ? "s" : ""} que tu n'as pas encore récupéré{behind > 1 ? "s" : ""}.
          </p>
        </div>
        <div className="flex justify-end gap-2">
          <button className={btn} onClick={close}>
            Annuler
          </button>
          <button className={btn} disabled={busy} onClick={go(false)}>
            Lancer sans pull
          </button>
          <button className={primary} disabled={busy} onClick={go(true)}>
            {busy ? "Pull…" : "Pull puis lancer"}
          </button>
        </div>
      </div>
    </div>
  );
}

export default function NodePrompt() {
  const prompt = useApp((s) => s.nodePrompt);
  return prompt ? <Dialog key={prompt.project.id} {...prompt} /> : null;
}
