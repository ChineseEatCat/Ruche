import { useMemo, useState } from "react";
import { CheckCircle2, Circle, FileArchive, FolderOpen, GitBranch, LayoutTemplate, Loader2, MinusCircle, X, XCircle } from "lucide-react";
import { getState, navigate, toast, useApp } from "../../lib/store";
import {
  dbCreateDatabase, dbFill, dbFillTables, projectAdd, projectEnvDb, projectEnvInit, projectImportGit, projectImportZip, projectInstallDeps, projectMigrate,
  projectMissingDeps, projectDepsStatus, projectCreate, projectGitInit, projectRucheApply, projectUpdate, vhostsApply, type Project, type ProjectTemplate,
} from "../../lib/tauri";
import { isLocal, loadDatabases, profileConnections } from "../databases/databases";
import { loadProjects, projectFields } from "./projects";

const btn = "h-[34px] inline-flex items-center gap-2 px-3.5 rounded-[8px] font-semibold border border-border bg-surface text-text hover:bg-surface-2 disabled:opacity-40";
const primary = `${btn} border-accent bg-accent text-white hover:bg-accent hover:brightness-110`;
const input = "h-[34px] px-3 rounded-[8px] border border-border bg-bg text-text outline-none focus:border-border-strong min-w-0";
const seg = (on: boolean) => `flex-1 h-[34px] inline-flex items-center justify-center gap-2 rounded-[8px] border text-[13.5px] ${on ? "border-accent bg-accent-soft text-text" : "border-border text-text-2 hover:text-text"}`;

type Source = "template" | "git" | "zip" | "folder";

const TEMPLATES: { id: ProjectTemplate; name: string; detail: string; php: boolean }[] = [
  { id: "symfony", name: "Symfony", detail: "webapp : Twig, Doctrine, formulaires", php: true },
  { id: "laravel", name: "Laravel", detail: "avec ses migrations de départ", php: true },
  { id: "react", name: "React", detail: "Vite + TypeScript", php: false },
  { id: "vue", name: "Vue", detail: "Vite + TypeScript", php: false },
  { id: "php", name: "PHP simple", detail: "public/index.php", php: true },
];
type Status = "wait" | "run" | "ok" | "skip" | "error";
interface Step {
  id: string;
  label: string;
  status: Status;
  detail?: string;
}

const STEPS: { id: string; label: string }[] = [
  { id: "get", label: "Récupérer le projet" },
  { id: "conf", label: "ruche.json" },
  { id: "env", label: "Fichier .env" },
  { id: "deps", label: "Dépendances" },
  { id: "db", label: "Base de données" },
  { id: "migrate", label: "Migrations" },
  { id: "fill", label: "Données de test" },
  { id: "host", label: "Adresse locale" },
  { id: "repo", label: "Dépôt Git" },
];

const ICONS: Record<Status, React.ReactNode> = {
  wait: <Circle size={16} className="text-text-3" />,
  run: <Loader2 size={16} className="text-accent animate-spin" />,
  ok: <CheckCircle2 size={16} className="text-green" />,
  skip: <MinusCircle size={16} className="text-text-3" />,
  error: <XCircle size={16} className="text-red" />,
};

/** Installer un projet en une fois : récupération (Git, ZIP, dossier), .env, dépendances, base, migrations, données de test. */
export default function InstallDialog({ onClose }: { onClose: () => void }) {
  const s = useApp((s) => s);
  const all = profileConnections(s);
  const servers = useMemo(() => all.filter((c) => c.driver !== "sqlite" && !c.ssh && !c.readOnly && isLocal(c.host)), [all]);
  const [source, setSource] = useState<Source>("git");
  const [url, setUrl] = useState("");
  const [server, setServer] = useState<string>(() => servers[0]?.id ?? "");
  const [deps, setDeps] = useState(true);
  const [migrate, setMigrate] = useState(true);
  const [fill, setFill] = useState(false);
  const [template, setTemplate] = useState<ProjectTemplate>("symfony");
  const [name, setName] = useState("");
  const [host, setHost] = useState(true);
  const [repo, setRepo] = useState(true);
  const tpl = TEMPLATES.find((t) => t.id === template)!;
  const validName = /^[a-z0-9][a-z0-9._-]*$/.test(name);
  const [steps, setSteps] = useState<Step[] | null>(null);
  const [project, setProject] = useState<Project | null>(null);
  const running = !!steps && steps.some((x) => x.status === "run");

  const set = (id: string, status: Status, detail?: string) => setSteps((list) => list && list.map((x) => (x.id === id ? { ...x, status, detail } : x)));

  const run = async () => {
    setSteps(STEPS.filter((x) => source === "template" || (x.id !== "host" && x.id !== "repo")).map((x) => ({ ...x, status: "wait" })));
    set("get", "run");
    let p: Project | null;
    try {
      const profile = getState().activeProfile;
      if (source === "template") set("get", "run", `Création du projet ${tpl.name} (peut prendre quelques minutes)…`);
      p =
        source === "template"
          ? await projectCreate(profile, template, name)
          : source === "git"
            ? await projectImportGit(profile, url)
            : source === "zip"
              ? await projectImportZip(profile)
              : await projectAdd(profile);
    } catch (e) {
      set("get", "error", String(e));
      return;
    }
    if (!p) return setSteps(null);
    setProject(p);
    await loadProjects();
    set("get", "ok", p.path);

    set("conf", "run");
    try {
      const r = await projectRucheApply(p.id);
      await loadProjects();
      if (r?.host) await vhostsApply().catch((e) => r.messages.push(`Adresse : ${e}`));
      set("conf", r ? "ok" : "skip", r ? r.messages.join(" · ") || "Rien à régler" : "Pas de ruche.json dans le projet");
    } catch (e) {
      set("conf", "error", String(e));
    }

    set("env", "run");
    try {
      const r = await projectEnvInit(p.id, server || null);
      const parts = [r.created ? `.env créé depuis ${r.created}` : null, r.changed.length ? `${r.changed.join(", ")} dans ${r.file}` : null].filter(Boolean);
      set("env", parts.length ? "ok" : "skip", parts.join(" · ") || "Rien à faire (déjà présent ou aucun modèle)");
    } catch (e) {
      set("env", "error", String(e));
    }

    if (deps) {
      set("deps", "run");
      try {
        const tools = [...new Set([...(await projectMissingDeps(p.id)), ...(await projectDepsStatus(p.id))])];
        for (const t of tools) {
          set("deps", "run", `${t} install…`);
          await projectInstallDeps(p.id, t);
        }
        set("deps", tools.length ? "ok" : "skip", tools.length ? tools.map((t) => `${t} install`).join(", ") : "Déjà à jour");
      } catch (e) {
        set("deps", "error", String(e));
      }
    } else set("deps", "skip", "Non demandé");

    let conn: string | null = null;
    set("db", "run");
    try {
      const c = await projectEnvDb(p.id, true);
      if (c) {
        conn = c.id;
        await dbCreateDatabase(c.id);
        set("db", "ok", `${c.name} : prête`);
      } else set("db", "skip", "Aucune base décrite dans le .env");
      await loadDatabases();
      await loadProjects();
    } catch (e) {
      set("db", "error", String(e));
    }

    if (migrate && conn) {
      set("migrate", "run");
      try {
        set("migrate", "ok", (await projectMigrate(p.id)) || "Terminé");
      } catch (e) {
        set("migrate", "error", String(e));
      }
    } else set("migrate", "skip", conn ? "Non demandé" : "Pas de base");

    if (fill && conn) {
      set("fill", "run");
      try {
        const tables = (await dbFillTables(conn, null)).filter((t) => !t.system).map((t) => t.name);
        const r = tables.length ? await dbFill(conn, null, tables, 20) : [];
        const errors = r.filter((x) => x.error);
        set("fill", errors.length ? "error" : tables.length ? "ok" : "skip", tables.length ? `${r.reduce((n, x) => n + x.inserted, 0)} lignes${errors.length ? ` · ${errors.map((x) => `${x.table} : ${x.error}`).join(" · ")}` : ""}` : "Aucune table");
      } catch (e) {
        set("fill", "error", String(e));
      }
    } else set("fill", "skip", fill ? "Pas de base" : "Non demandé");
    if (source !== "template") return;

    if (host) {
      set("host", "run");
      try {
        const fresh = getState().projects.find((x) => x.id === p.id) ?? p;
        const port = getState().servicesConfig?.services.find((x) => x.kind === "apache")?.port ?? 80;
        const address = `${name.replace(/[._]/g, "-")}.test`;
        // Vite : l'adresse renvoie vers son serveur (port 5173)
        await projectUpdate(p.id, { ...projectFields(fresh), host: address, proxyPort: tpl.php ? null : 5173, localUrl: `http://${address}${port === 80 ? "" : `:${port}`}` });
        await loadProjects();
        await vhostsApply();
        set("host", "ok", address);
      } catch (e) {
        set("host", "error", String(e));
      }
    } else set("host", "skip", "Non demandé");

    if (repo) {
      set("repo", "run");
      try {
        set("repo", "ok", await projectGitInit(p.id));
      } catch (e) {
        set("repo", "error", String(e));
      }
    } else set("repo", "skip", "Non demandé");
  };

  const done = !!steps && !running && !!project;
  const open = () => {
    if (project) navigate({ module: "projects", sub: project.id });
    onClose();
  };

  return (
    <div className="fixed inset-0 z-50 grid place-items-center bg-black/50 anim-overlay" onClick={() => !running && onClose()}>
      <div className="w-[560px] max-w-[92vw] flex flex-col gap-4 p-5 rounded-[12px] border border-border bg-sidebar" onClick={(e) => e.stopPropagation()}>
        <div className="flex items-center">
          <h2 className="flex-1 font-semibold text-[16px]">Installer un projet</h2>
          <button className="w-[30px] h-[30px] grid place-items-center rounded-[6px] text-text-2 hover:bg-hover disabled:opacity-40" disabled={running} onClick={onClose} title="Fermer">
            <X size={16} />
          </button>
        </div>

        {!steps ? (
          <>
            <div className="flex gap-2">
              <button className={seg(source === "template")} onClick={() => setSource("template")}>
                <LayoutTemplate size={15} />
                Nouveau
              </button>
              <button className={seg(source === "git")} onClick={() => setSource("git")}>
                <GitBranch size={15} />
                Dépôt Git
              </button>
              <button className={seg(source === "zip")} onClick={() => setSource("zip")}>
                <FileArchive size={15} />
                Archive ZIP
              </button>
              <button className={seg(source === "folder")} onClick={() => setSource("folder")}>
                <FolderOpen size={15} />
                Dossier
              </button>
            </div>
            {source === "template" ? (
              <>
                <div className="grid grid-cols-5 gap-1.5">
                  {TEMPLATES.map((t) => (
                    <button key={t.id} className={`${seg(template === t.id)} h-auto py-2 flex-col gap-0.5`} title={t.detail} onClick={() => setTemplate(t.id)}>
                      <span className="font-semibold">{t.name}</span>
                    </button>
                  ))}
                </div>
                <label className="flex items-center gap-2.5">
                  <span className="w-[130px] text-[13px] text-text-2">Nom du dossier</span>
                  <input className={`${input} flex-1`} autoFocus placeholder="mon-projet" value={name} onChange={(e) => setName(e.target.value.toLowerCase())} />
                </label>
                <p className="text-[12.5px] text-text-3">
                  {tpl.name} : {tpl.detail}. Ensuite, choisis le dossier parent.{name && !validName && " Nom : minuscules, chiffres, . _ - seulement."}
                </p>
              </>
            ) : source === "git" ? (
              <input className={input} autoFocus placeholder="https://github.com/compte/projet.git" value={url} onChange={(e) => setUrl(e.target.value)} />
            ) : (
              <p className="text-[13px] text-text-3">{source === "zip" ? "Choisis l'archive, puis le dossier où l'extraire." : "Choisis le dossier du projet (déjà sur le PC)."}</p>
            )}

            <div className="flex flex-col gap-2.5 p-3 rounded-[10px] border border-border bg-surface">
              <p className="text-[13px] text-text-2">
                <code>.env</code> créé depuis <code>.env.example</code> s'il manque (commentaires gardés), clés APP_KEY / APP_SECRET générées si vides.
              </p>
              <label className="flex items-center gap-2.5">
                <span className="w-[130px] text-[13px] text-text-2">Base de données</span>
                <select className={`${input} flex-1`} value={server} onChange={(e) => setServer(e.target.value)}>
                  <option value="">Celle du .env, sans la changer</option>
                  {servers.map((c) => (
                    <option key={c.id} value={c.id}>
                      Sur {c.name} ({c.user}@{c.host}:{c.port})
                    </option>
                  ))}
                </select>
              </label>
              {!servers.length && <p className="text-[12.5px] text-text-3">Ajoute une connexion MySQL ou PostgreSQL locale dans Databases pour que Ruche règle le .env sur ton serveur.</p>}
              <label className="flex items-center gap-2.5 cursor-pointer">
                <input type="checkbox" checked={deps} onChange={(e) => setDeps(e.target.checked)} />
                <span>Installer les dépendances (composer, npm)</span>
              </label>
              <label className="flex items-center gap-2.5 cursor-pointer">
                <input type="checkbox" checked={migrate} onChange={(e) => setMigrate(e.target.checked)} />
                <span>Lancer les migrations (Symfony, Laravel)</span>
              </label>
              <label className="flex items-center gap-2.5 cursor-pointer">
                <input type="checkbox" checked={fill} onChange={(e) => setFill(e.target.checked)} />
                <span>Remplir la base de données de test (20 lignes par table)</span>
              </label>
              {source === "template" && (
                <label className="flex items-center gap-2.5 cursor-pointer">
                  <input type="checkbox" checked={host} onChange={(e) => setHost(e.target.checked)} />
                  <span>Adresse {name ? `${name.replace(/[._]/g, "-")}.test` : "nom.test"} (fenêtre administrateur pour le fichier hosts)</span>
                </label>
              )}
              {source === "template" && (
                <label className="flex items-center gap-2.5 cursor-pointer">
                  <input type="checkbox" checked={repo} onChange={(e) => setRepo(e.target.checked)} />
                  <span>Dépôt Git et premier commit</span>
                </label>
              )}
            </div>
            <div className="flex justify-end gap-2">
              <button className={btn} onClick={onClose}>
                Annuler
              </button>
              <button className={primary} disabled={(source === "git" && !url.trim()) || (source === "template" && !validName)} onClick={() => run().catch((e) => toast(String(e)))}>
                {source === "template" ? "Créer" : "Installer"}
              </button>
            </div>
          </>
        ) : (
          <>
            <ol className="flex flex-col gap-1">
              {steps.map((x) => (
                <li key={x.id} className="flex items-start gap-3 px-3 py-2 rounded-[8px] bg-surface border border-border">
                  <span className="mt-0.5 flex-none">{ICONS[x.status]}</span>
                  <div className="flex-1 min-w-0">
                    <div className="font-medium">{x.label}</div>
                    {x.detail && <div className={`text-[12.5px] break-words select-text ${x.status === "error" ? "text-red" : "text-text-3"}`}>{x.detail}</div>}
                  </div>
                </li>
              ))}
            </ol>
            <div className="flex justify-end gap-2">
              <button className={primary} disabled={!done} onClick={open}>
                Ouvrir la fiche du projet
              </button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}
