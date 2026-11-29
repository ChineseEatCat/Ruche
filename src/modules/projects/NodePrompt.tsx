import { useState } from "react";
import { Download } from "lucide-react";
import { setState, toast, useApp } from "../../lib/store";
import { killPortOwner, nodeDownload, projectEnvComplete, projectGitSync, projectInstallDeps, projectUpdate, type NodeCheck, type Project } from "../../lib/tauri";
import { DownloadProgress, NODE_SOURCES, useDownloadProgress } from "../services/ServiceCards";
import { launchProject, projectFields } from "./projects";
import { testsAfterPull } from "./tests";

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
const TOOLS: Record<string, string> = { composer: "composer.lock", npm: "package-lock.json" };
/** `client/npm` → `client/package-lock.json` (sous-dossier front ou back). */
const lockOf = (d: string) => d.replace(/[^/]+$/, (t) => TOOLS[t] ?? t);

/** Avant de lancer : commits distants à récupérer, dépendances à réinstaller, .env incomplet, ou port déjà pris. */
export function LaunchCheck() {
  const check = useApp((s) => s.launchCheck);
  const [busy, setBusy] = useState<string | null>(null);
  if (!check) return null;
  const p = check.project;
  const close = () => setState({ launchCheck: null });
  // Chaque étape relance le lancement en sautant ce qui est déjà vérifié
  const order = ["pull", "deps", "env", "ports"] as const;
  const skip = Object.fromEntries(order.slice(0, order.indexOf(check.kind) + 1).map((k) => [k, true]));
  const go = () => {
    close();
    launchProject(p, skip);
  };
  const act = (label: string, run: () => Promise<unknown>) => async () => {
    setBusy(label);
    try {
      await run();
    } catch (e) {
      // On reste dans la fenêtre : « … quand même » reste possible
      setBusy(null);
      return toast(String(e));
    }
    setBusy(null);
    go();
  };

  let title: string, body: React.ReactNode, skipLabel: string, action: { label: string; busy: string; run: () => Promise<unknown> };
  if (check.kind === "pull") {
    title = `${p.name} n'est pas à jour`;
    body = `Le dépôt distant a ${check.behind} commit${check.behind > 1 ? "s" : ""} que tu n'as pas encore récupéré${check.behind > 1 ? "s" : ""}.`;
    skipLabel = "Lancer sans pull";
    action = { label: "Pull puis lancer", busy: "Pull…", run: () => projectGitSync(p.id, "pull").then((r) => (toast(r), void testsAfterPull(p))) };
  } else if (check.kind === "deps") {
    title = "Dépendances à mettre à jour";
    body = (
      <>
        {check.deps.map(lockOf).join(" et ")} {check.deps.length > 1 ? "ont" : "a"} changé depuis la dernière installation (un pull, un changement de branche…).
        Sans réinstaller, le projet risque de ne pas démarrer.
      </>
    );
    skipLabel = "Lancer sans installer";
    action = {
      label: "Installer puis lancer",
      busy: `${check.deps.join(" et ")} install…`,
      run: async () => {
        for (const d of check.deps) await projectInstallDeps(p.id, d);
      },
    };
  } else if (check.kind === "env") {
    title = ".env incomplet";
    body = (
      <div className="flex flex-col gap-1">
        <span>
          {check.vars.length > 1 ? `${check.vars.length} variables du modèle manquent` : "Une variable du modèle manque"} dans le .env :
        </span>
        <span className="font-mono text-[12.5px] text-text break-all">{check.vars.join(", ")}</span>
        <span className="text-text-3 text-[12.5px] mt-1">
          Elles seront ajoutées avec la valeur du modèle, dans {p.kind === "symfony" ? ".env.local" : ".env"}. Pense à remplir celles qui sont vides.
        </span>
      </div>
    );
    skipLabel = "Lancer quand même";
    action = { label: "Ajouter puis lancer", busy: "Ajout…", run: () => projectEnvComplete(p.id).then((v) => toast(`${v.length} variable${v.length > 1 ? "s" : ""} ajoutée${v.length > 1 ? "s" : ""}.`)) };
  } else {
    title = check.ports.length > 1 ? "Ports déjà pris" : "Port déjà pris";
    body = (
      <div className="flex flex-col gap-1">
        {check.ports.map((x) => (
          <span key={x.port}>
            Port <b className="font-semibold text-text">{x.port}</b> ({x.service}) : {x.name}, PID {x.pid}
          </span>
        ))}
        <span className="text-text-3 text-[12.5px] mt-1">Souvent XAMPP, Laragon ou un autre MySQL resté ouvert. Arrêter ces programmes ferme aussi leurs fenêtres.</span>
      </div>
    );
    skipLabel = "Lancer quand même";
    action = {
      label: "Arrêter et lancer",
      busy: "Arrêt…",
      run: async () => {
        for (const x of check.ports) await killPortOwner(x.port, x.pid);
      },
    };
  }

  return (
    <div className="fixed inset-0 z-50 grid place-items-center bg-black/50 anim-overlay" onClick={() => !busy && close()}>
      <div className="w-[460px] max-w-[92vw] flex flex-col gap-4 p-5 rounded-[12px] border border-border bg-sidebar" onClick={(e) => e.stopPropagation()}>
        <div>
          <h2 className="font-semibold text-[16px]">{title}</h2>
          <div className="text-[13px] text-text-2 mt-1">{body}</div>
        </div>
        <div className="flex justify-end gap-2">
          <button className={btn} disabled={!!busy} onClick={close}>
            Annuler
          </button>
          <button className={btn} disabled={!!busy} onClick={go}>
            {skipLabel}
          </button>
          <button className={primary} disabled={!!busy} onClick={act(action.busy, action.run)}>
            {busy ?? action.label}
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
