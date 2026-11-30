import { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle, Bug, Download, CheckCircle2, Presentation, ShieldCheck, XCircle, CalendarClock, Camera, Code2, Database, FileArchive, History, FileText, FolderGit2, Globe, FolderOpen, GitBranch, Lock, Play, Plus, RefreshCw, RotateCw, Square, SquareTerminal, Trash2,
} from "lucide-react";
import { getState, navigate, setState, toast, useApp } from "../../lib/store";
import { projectRucheWrite, projectLogs, projectLogTail, dockerContainers, nodeInstalls, javaInstalls, type Jdk, projectInspect, projectRemove, projectRelocate, projectUpdate, serviceInstalls, vhostsApply, httpsStatus, httpsEnable, httpsDisable, type Install, type NodeInstall, type Project, type ProjectFields, type ProjectInfo } from "../../lib/tauri";
import {
  addProject, ago, installedEditors, projectFields as fields, KIND_LABELS, launchProject, npmKey, npmRunning, runLabel, isJavaScript, restartProject, stopProject, openEditor, openFolder, profileProjects,
} from "./projects";
import { NODE_SOURCES } from "../services/ServiceCards";
import { loadLogs } from "../services/services";
import { DRIVERS, profileConnections } from "../databases/databases";
import { openTerminal as openTerminalTab } from "../terminal/terminals";
import EnvCard from "./EnvCard";
import { endWork, loadProjects } from "./projects";
import { projectEnvDb, type DbConnection } from "../../lib/tauri";
import { loadDatabases } from "../databases/databases";
import { openUrl } from "@tauri-apps/plugin-opener";
import { projectSetLinks } from "../../lib/tauri";
import GitPanel from "./GitPanel";
import GitTools from "./GitTools";
import DumpsCard from "./DumpsCard";
import SqlLogCard from "./SqlLogCard";
import RoutesCard from "./RoutesCard";
import { ROUTE_KINDS } from "./routes";
import TestsCard from "./TestsCard";
import { copyLink, share } from "../services/tunnels";
import { tunnelStop } from "../../lib/tauri";
import { allNotes, baseName, loadNotes, openNote, parentOf, subtree } from "../notes/notes";
import { deadlines, dueIn } from "../agenda/agenda";
import { noteCreate } from "../../lib/tauri";
import { dbSnapshot, dbSnapshotDelete, dbSnapshotRestore, dbSnapshots, projectExportZip, projectOpenAt, projectPrecheck, projectHttpCheck, projectScreenshots, projectSiteCheck, type PageReport, dbTest, type DbSnapshot, type PrecheckFinding } from "../../lib/tauri";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { elapsed, endPresentation, startPresentation } from "./presentation";
import InstallDialog from "./InstallDialog";
import SupabaseCard from "./SupabaseCard";
import DeployCard from "./DeployCard";
import ContributorsCard from "./ContributorsCard";

const btn =
  "h-[34px] inline-flex items-center gap-2 px-3.5 rounded-[8px] font-semibold border border-border bg-surface text-text hover:bg-surface-2 disabled:opacity-40 disabled:pointer-events-none";
const primary = `${btn} border-accent bg-accent text-white hover:bg-accent hover:brightness-110`;
const input = "h-[34px] px-3 rounded-[8px] border border-border bg-bg text-text outline-none focus:border-border-strong";
const label = "text-[11px] font-semibold uppercase tracking-[.06em] text-text-3";
const PHP_KINDS = ["php", "symfony", "laravel"];

function Card({ title, action, children }: { title: string; action?: React.ReactNode; children: React.ReactNode }) {
  return (
    <section className="bg-surface border border-border rounded-[10px]">
      <div className="flex items-center px-4 py-2.5 border-b border-border">
        <h2 className={`flex-1 ${label}`}>{title}</h2>
        {action}
      </div>
      <div className="p-4">{children}</div>
    </section>
  );
}

/** Base décrite dans le .env (DATABASE_URL ou DB_*) : connexion Databases créée en un clic, mot de passe rangé par Rust. */
function EnvDbCard({ p }: { p: Project }) {
  const [c, setC] = useState<DbConnection | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    projectEnvDb(p.id, false).then(setC, () => {});
  }, [p.id]);
  if (!c) return null;
  const where = c.driver === "sqlite" ? c.file : `${c.user ? `${c.user}@` : ""}${c.host}:${c.port}/${c.database ?? ""}`;
  const create = () => {
    setBusy(true);
    projectEnvDb(p.id, true)
      .then(async (conn) => {
        await Promise.all([loadDatabases(), loadProjects()]);
        if (conn) toast(`Connexion « ${conn.name} » créée`);
      }, (e) => toast(String(e)))
      .finally(() => setBusy(false));
  };
  return (
    <section className="bg-surface border border-border rounded-[10px] flex items-center gap-3 px-4 py-3">
      <Database size={16} className="text-text-2 flex-none" />
      <div className="flex-1 min-w-0">
        <div className="font-medium">Base trouvée dans le .env</div>
        <div className="text-[12.5px] text-text-3 truncate" title={where ?? ""}>
          {DRIVERS[c.driver].name} · {where}
          {c.hasPassword && " · mot de passe rangé dans le Gestionnaire d'identification"}
          {c.readOnly && " · lecture seule (distante)"}
        </div>
      </div>
      <button className={primary} disabled={busy} onClick={create}>
        Créer la connexion
      </button>
    </section>
  );
}

/** Ouvre un fichier du projet (chemin relatif avec `/`) à une ligne dans l'éditeur. */
const openAt = (p: Project, file: string, line: number) =>
  projectOpenAt(p.id, `${p.path.replace(/[\\/]$/, "")}\\${file.replace(/\//g, "\\")}`, line).catch((e) => toast(String(e)));

/** Préparer le rendu : vérification (debug oublié, secrets, README, Git, composer) puis zip prêt à déposer. */
function DeliveryCard({ p, hasDb }: { p: Project; hasDb: boolean }) {
  const [findings, setFindings] = useState<PrecheckFinding[] | null>(null);
  const [busy, setBusy] = useState<"check" | "zip" | null>(null);
  const [withDb, setWithDb] = useState(false);
  const errors = findings?.filter((f) => f.level === "error").length ?? 0;

  const check = async () => {
    setBusy("check");
    const list = await projectPrecheck(p.id).catch((e) => (toast(String(e)), null));
    setFindings(list);
    setBusy(null);
    return list;
  };
  const zip = async () => {
    // Première fois : on vérifie d'abord ; s'il y a des erreurs, le bouton devient « Créer le zip quand même »
    if (!findings) {
      const list = await check();
      if (!list || list.some((f) => f.level === "error")) return;
    }
    setBusy("zip");
    try {
      const path = await projectExportZip(p.id, hasDb && withDb);
      if (path) {
        toast("Zip du rendu créé");
        revealItemInDir(path);
      }
    } catch (e) {
      toast(String(e));
    }
    setBusy(null);
  };

  return (
    <Card title="Préparer le rendu">
      <div className="flex flex-wrap items-center gap-2">
        <button className={btn} disabled={!!busy} onClick={check}>
          <ShieldCheck size={15} />
          {busy === "check" ? "Vérification…" : "Vérifier"}
        </button>
        <button className={btn} disabled={!!busy} onClick={zip} title="Fichiers du projet sans node_modules, vendor, caches ni .env">
          <FileArchive size={15} />
          {busy === "zip" ? "Création du zip…" : errors ? "Créer le zip quand même" : "Zip du rendu"}
        </button>
        {hasDb && (
          <label className="flex items-center gap-1.5 text-[13px] text-text-2 cursor-pointer">
            <input type="checkbox" checked={withDb} onChange={(e) => setWithDb(e.target.checked)} />
            avec la base
          </label>
        )}
      </div>
      {findings === null ? (
        <p className="mt-3 text-text-3">Avant de rendre : debug oublié (dd, var_dump, console.log), mot de passe ou clé dans le code, README, travail non poussé, composer.json.</p>
      ) : !findings.length ? (
        <p className="mt-3 flex items-center gap-2 text-green">
          <CheckCircle2 size={15} />
          Rien à signaler.
        </p>
      ) : (
        <div className="mt-3 flex flex-col">
          {findings.map((f, i) => {
            const Icon = f.level === "error" ? XCircle : AlertTriangle;
            const body = (
              <>
                <Icon size={14} className={`flex-none mt-[3px] ${f.level === "error" ? "text-red" : "text-yellow"}`} />
                <span className="flex-1 min-w-0">
                  <span className="block">{f.title}</span>
                  {f.file && (
                    <span className="block text-[12.5px] text-text-3 truncate">
                      {f.file}
                      {f.line ? `:${f.line}` : ""}
                    </span>
                  )}
                </span>
              </>
            );
            return f.file ? (
              <button key={i} className="flex items-start gap-3 py-1 px-2 -mx-2 rounded-[6px] text-left hover:bg-hover" title="Ouvrir dans l'éditeur" onClick={() => openAt(p, f.file!, f.line ?? 1)}>
                {body}
              </button>
            ) : (
              <div key={i} className="flex items-start gap-3 py-1">
                {body}
              </div>
            );
          })}
        </div>
      )}
    </Card>
  );
}

type Check = { label: string; ok: boolean | null; detail?: string };

/** Soutenance : vérifie que tout répond, remet une base de démo, puis présente le projet sans être dérangé. */
function PresentationCard({ p, hasDb }: { p: Project; hasDb: boolean }) {
  const presentation = useApp((s) => s.presentation);
  const config = useApp((s) => s.servicesConfig);
  const [checks, setChecks] = useState<Check[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [snapshots, setSnapshots] = useState<DbSnapshot[]>([]);
  const [demo, setDemo] = useState("");
  const [, tick] = useState(0);
  const active = presentation?.projectId === p.id;
  useEffect(() => {
    if (!active) return;
    const t = setInterval(() => tick((x) => x + 1), 1000);
    return () => clearInterval(t);
  }, [active]);

  const verify = async () => {
    const s = getState();
    const list: Check[] = p.services.map((id) => ({
      label: config?.services.find((c) => c.id === id)?.name ?? id,
      ok: s.serviceStatus.some((x) => x.id === id && x.state === "running"),
    }));
    if (hasDb) list.push(await dbTest(p.database!).then(() => ({ label: "Base de données", ok: true }), (e) => ({ label: "Base de données", ok: false, detail: String(e) })));
    if (p.localUrl)
      list.push(
        await projectHttpCheck(p.id).then(
          (code) => ({ label: p.localUrl!, ok: code < 400, detail: code < 400 ? undefined : `erreur ${code}` }),
          (e) => ({ label: p.localUrl!, ok: false, detail: String(e) }),
        ),
      );
    setChecks(list);
  };
  const prepare = async () => {
    setBusy(true);
    if (getState().workingOn?.id !== p.id) await launchProject(p);
    if (hasDb) dbSnapshots(p.database!).then(setSnapshots, () => {});
    // Les services mettent quelques secondes à démarrer
    if (getState().workingOn?.id === p.id) {
      await new Promise((r) => setTimeout(r, 2500));
      await verify();
    }
    setBusy(false);
  };
  const begin = async () => {
    if (demo) {
      setBusy(true);
      const ok = await dbSnapshotRestore(p.database!, demo).then(() => true, (e) => (toast(String(e)), false));
      setBusy(false);
      if (!ok) return;
    }
    startPresentation(p);
    setChecks(null);
  };

  if (active)
    return (
      <Card title="Soutenance">
        <div className="flex items-center gap-4">
          <span className="text-[26px] font-bold tabular-nums">{elapsed(presentation.start)}</span>
          <span className="flex-1 text-text-3">« Ne pas déranger » est actif. Alt+F4 ferme la fenêtre plein écran.</span>
          <button className={primary} onClick={endPresentation}>
            Terminer la soutenance
          </button>
        </div>
      </Card>
    );

  return (
    <Card title="Soutenance">
      {!checks ? (
        <div className="flex items-center gap-3">
          <p className="flex-1 text-text-3">Lance le projet, vérifie que les services, la base et l'adresse répondent, puis l'affiche en plein écran sans notifications.</p>
          <button className={btn} disabled={busy} onClick={prepare}>
            <Presentation size={15} />
            {busy ? "Préparation…" : "Préparer la soutenance"}
          </button>
        </div>
      ) : (
        <div className="flex flex-col gap-3">
          <div className="flex flex-col">
            {checks.map((c) => (
              <div key={c.label} className="flex items-center gap-2.5 h-7">
                {c.ok ? <CheckCircle2 size={15} className="text-green flex-none" /> : <XCircle size={15} className="text-red flex-none" />}
                <span className="truncate">{c.label}</span>
                {c.detail && <span className="text-[12.5px] text-text-3 truncate">{c.detail}</span>}
              </div>
            ))}
          </div>
          <div className="flex flex-wrap items-center gap-2">
            {hasDb && snapshots.length > 0 && (
              <select className={input} value={demo} onChange={(e) => setDemo(e.target.value)}>
                <option value="">Base dans son état actuel</option>
                {snapshots.map((s) => (
                  <option key={s.name} value={s.name}>
                    Remettre l'instantané du {new Date(s.time * 1000).toLocaleString("fr-FR", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" })}
                  </option>
                ))}
              </select>
            )}
            <div className="flex-1" />
            <button className={btn} disabled={busy} onClick={() => verify()}>
              <RefreshCw size={15} />
              Revérifier
            </button>
            <button className={primary} disabled={busy} onClick={begin}>
              <Presentation size={15} />
              {busy ? "Restauration…" : "Commencer"}
            </button>
          </div>
        </div>
      )}
    </Card>
  );
}

const size = (n: number) => (n < 1024 * 1024 ? `${Math.max(1, Math.round(n / 1024))} Ko` : `${(n / 1024 / 1024).toFixed(1)} Mo`);

/** Instantanés de la base liée : avant une migration ou un test risqué, restaurés en un clic. */
function SnapshotsCard({ db }: { db: string }) {
  const [list, setList] = useState<DbSnapshot[] | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<string | null>(null);
  useEffect(() => {
    dbSnapshots(db).then(setList, () => setList([]));
  }, [db]);
  const act = (key: string, fn: () => Promise<DbSnapshot[] | void>, done: string) => {
    setBusy(key);
    setConfirm(null);
    fn()
      .then((l) => {
        if (l) setList(l);
        else dbSnapshots(db).then(setList);
        toast(done);
      })
      .catch((e) => toast(String(e)))
      .finally(() => setBusy(null));
  };
  return (
    <Card
      title="Instantanés de la base"
      action={
        <button className="inline-flex items-center gap-1.5 text-[13px] text-text-2 hover:text-text disabled:opacity-40" disabled={!!busy} onClick={() => act("new", () => dbSnapshot(db), "Instantané pris")}>
          <Camera size={14} />
          {busy === "new" ? "Sauvegarde…" : "Prendre un instantané"}
        </button>
      }
    >
      {!list?.length ? (
        <p className="text-text-3">Avant une migration ou un test risqué, prends un instantané : tu pourras remettre la base dans cet état en un clic. Les 10 derniers sont gardés.</p>
      ) : (
        <div className="flex flex-col">
          {list.map((s) => (
            <div key={s.name} className="group flex items-center gap-3 h-8">
              <History size={14} className="text-text-3 flex-none" />
              <span className="flex-1">{new Date(s.time * 1000).toLocaleString("fr-FR", { weekday: "short", day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" })}</span>
              <span className="text-[12.5px] text-text-3">{size(s.size)}</span>
              {confirm === s.name ? (
                <span className="flex items-center gap-3 text-[13px]">
                  <span className="text-text-2">Remplacer la base ? L'état actuel est sauvegardé avant.</span>
                  <button className="font-semibold text-red hover:underline" onClick={() => act(s.name, () => dbSnapshotRestore(db, s.name), "Base restaurée")}>
                    Restaurer
                  </button>
                  <button className="text-text-2 hover:underline" onClick={() => setConfirm(null)}>
                    Annuler
                  </button>
                </span>
              ) : busy === s.name ? (
                <span className="text-[13px] text-text-2">Restauration…</span>
              ) : (
                <>
                  <button className="text-[13px] text-text-2 hover:text-text disabled:opacity-40" disabled={!!busy} onClick={() => setConfirm(s.name)}>
                    Restaurer
                  </button>
                  <button className="text-text-3 hover:text-red opacity-0 group-hover:opacity-100" title="Supprimer" disabled={!!busy} onClick={() => act(s.name, () => dbSnapshotDelete(db, s.name), "Instantané supprimé")}>
                    <Trash2 size={14} />
                  </button>
                </>
              )}
            </div>
          ))}
        </div>
      )}
    </Card>
  );
}

/** Erreurs PHP relevées pendant que le projet est en cours : clic pour ouvrir le fichier à la ligne. */
function ErrorsCard({ p }: { p: Project }) {
  const all = useApp((s) => s.phpErrors);
  const working = useApp((s) => s.workingOn?.id === p.id);
  const errors = useMemo(() => all.filter((e) => e.projectId === p.id), [all, p.id]);
  return (
    <Card
      title="Erreurs PHP"
      action={
        !!errors.length && (
          <button className="text-[13px] text-text-2 hover:text-text" onClick={() => setState((s) => ({ phpErrors: s.phpErrors.filter((e) => e.projectId !== p.id) }))}>
            Effacer
          </button>
        )
      }
    >
      {!errors.length ? (
        <p className="text-text-3">
          {working ? "Aucune erreur pour l'instant. " : "Suivies quand le projet est en cours (« Lancer »). "}
          Les journaux du projet, d'Apache et de PHP sont lus : une erreur fatale t'envoie une notification.
        </p>
      ) : (
        <div className="flex flex-col">
          {errors.map((e) => {
            const rel = e.file.slice(p.path.length).replace(/^[\\/]/, "");
            return (
              <button key={e.id} className="flex items-start gap-3 py-1.5 px-2 -mx-2 rounded-[6px] text-left hover:bg-hover" title="Ouvrir dans l'éditeur à cette ligne" onClick={() => projectOpenAt(p.id, e.file, e.line).catch((x) => toast(String(x)))}>
                <Bug size={14} className="text-red flex-none mt-[3px]" />
                <span className="flex-1 min-w-0">
                  <span className="block truncate">{e.message}</span>
                  <span className="block text-[12.5px] text-text-3 truncate">
                    {rel}:{e.line}
                  </span>
                </span>
                <span className="text-[12.5px] text-text-3">{new Date(e.time).toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" })}</span>
              </button>
            );
          })}
        </div>
      )}
    </Card>
  );
}

/** Rendus du projet : événements de l'agenda liés au projet, avec compte à rebours. */
function DeadlinesCard({ p }: { p: Project }) {
  const agendaEvents = useApp((s) => s.agendaEvents);
  const list = useMemo(() => deadlines({ agenda: null, agendaEvents }, 120, p.id), [agendaEvents, p.id]);
  return (
    <Card
      title="Rendus"
      action={
        <button className="text-[13px] text-text-2 hover:text-text" onClick={() => navigate({ module: "agenda", sub: `rendu:${p.id}` })}>
          Ajouter un rendu
        </button>
      }
    >
      {!list.length ? (
        <p className="text-text-3">Aucun rendu prévu. Une date liée au projet s'affiche ici et dans « Aujourd'hui ».</p>
      ) : (
        <div className="flex flex-col">
          {list.slice(0, 6).map(({ slot }) => {
            const soon = +slot.start - Date.now() < 3 * 864e5;
            return (
              <button key={slot.key} className="flex items-center gap-3 h-8 px-2 -mx-2 rounded-[6px] text-left hover:bg-hover" onClick={() => navigate({ module: "agenda", sub: slot.start.toLocaleDateString("sv-SE") })}>
                <CalendarClock size={14} className={soon ? "text-yellow flex-none" : "text-text-3 flex-none"} />
                <span className="flex-1 truncate">{slot.title}</span>
                <span className="text-[12.5px] text-text-3">{slot.start.toLocaleDateString("fr-FR", { weekday: "short", day: "numeric", month: "short" })}</span>
                <span className={`text-[12.5px] w-[100px] text-right ${soon ? "text-yellow font-medium" : "text-text-2"}`}>{dueIn(slot.start)}</span>
              </button>
            );
          })}
        </div>
      )}
    </Card>
  );
}

/** Notes du projet : dossier `Projets/<nom>` du dossier des notes (compatible Obsidian). */
function ProjectNotesCard({ p }: { p: Project }) {
  const tree = useApp((s) => s.notesTree);
  const [busy, setBusy] = useState(false);
  const dir = `Projets/${p.name.replace(/[\\/:*?"<>|]/g, "-").replace(/^[.\s]+|[.\s]+$/g, "") || p.id}`;
  const notes = tree ? allNotes(subtree(tree.tree, dir)) : [];
  const create = async () => {
    if (!tree) return;
    setBusy(true);
    try {
      // Dossiers créés au besoin (note_create ajouterait « (2) » s'ils existaient déjà)
      if (!tree.tree.some((n) => n.dir && n.path === "Projets")) await noteCreate("", "Projets", true);
      if (!subtree(tree.tree, "Projets").some((n) => n.dir && n.path === dir)) await noteCreate("Projets", dir.slice(9), true);
      const path = await noteCreate(dir, `Notes ${new Date().toLocaleDateString("fr-FR").replace(/\//g, "-")}`, false);
      await loadNotes();
      openNote(path);
    } catch (e) {
      toast(String(e));
    }
    setBusy(false);
  };
  return (
    <Card
      title="Notes du projet"
      action={
        tree && (
          <button className="text-[13px] text-text-2 hover:text-text disabled:opacity-40" disabled={busy} onClick={create}>
            Nouvelle note
          </button>
        )
      }
    >
      {!tree ? (
        <p className="text-text-3">
          Choisis d'abord un dossier de notes dans{" "}
          <button className="text-accent hover:underline" onClick={() => navigate({ module: "notes" })}>
            Notes
          </button>
          .
        </p>
      ) : !notes.length ? (
        <p className="text-text-3">TODO, décisions, liens utiles : rangés dans {dir}, avec tes autres notes.</p>
      ) : (
        <div className="flex flex-col">
          {notes.slice(0, 8).map((n) => (
            <button key={n.path} className="flex items-center gap-2 h-8 px-2 -mx-2 rounded-[6px] text-left hover:bg-hover" onClick={() => openNote(n.path)}>
              <FileText size={14} className="text-text-3 flex-none" />
              <span className="truncate">{baseName(n.path)}</span>
              {parentOf(n.path) !== dir && <span className="text-[12px] text-text-3 truncate">{parentOf(n.path).slice(dir.length + 1)}</span>}
            </button>
          ))}
        </div>
      )}
    </Card>
  );
}

/** HTTPS des adresses locales : une autorité de Ruche (limitée à .test / .local) acceptée une fois par Windows. */
function HttpsLine({ host }: { host: string }) {
  const [st, setSt] = useState<{ enabled: boolean; available: boolean } | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirm, setConfirm] = useState(false);
  useEffect(() => {
    httpsStatus().then(setSt, () => {});
  }, []);
  const act = (f: () => Promise<void>, ok: string) => {
    setBusy(true);
    f()
      .then(() => (toast(ok), httpsStatus().then(setSt)))
      .catch((e) => toast(String(e)))
      .finally(() => (setBusy(false), setConfirm(false)));
  };
  if (!st) return <span />;
  if (st.enabled)
    return (
      <div className="flex items-center gap-2 text-[13px] text-text-3">
        <Lock size={13} className="text-green" />
        <button className="text-accent hover:underline" onClick={() => openUrl(`https://${host}`)}>
          https://{host}
        </button>
        <span>aussi disponible</span>
        <button className="ml-auto text-text-3 hover:text-red disabled:opacity-40" disabled={busy} onClick={() => act(httpsDisable, "HTTPS désactivé, autorité retirée de Windows")}>
          Désactiver HTTPS
        </button>
      </div>
    );
  if (!st.available) return <span className="text-[13px] text-text-3">HTTPS : openssl.exe introuvable à côté d'Apache (XAMPP, WAMP, Laragon).</span>;
  return (
    <div className="flex items-center gap-2 text-[13px] text-text-3">
      {confirm ? (
        <>
          <span>Windows va demander d'accepter l'autorité « Ruche local CA », limitée aux adresses .test et .local.</span>
          <button className="font-semibold text-accent hover:underline disabled:opacity-40" disabled={busy} onClick={() => act(httpsEnable, `https://${host} est prêt`)}>
            {busy ? "En cours…" : "Continuer"}
          </button>
        </>
      ) : (
        <button className="inline-flex items-center gap-1.5 text-text-2 hover:text-text" onClick={() => setConfirm(true)}>
          <Lock size={13} />
          Activer HTTPS pour les adresses locales
        </button>
      )}
    </div>
  );
}

/** Parcourt le site local et liste les pages en erreur, erreurs JavaScript, images cassées et images sans `alt`. */
function SiteCheckCard({ p }: { p: Project }) {
  const [busy, setBusy] = useState(false);
  const [pages, setPages] = useState<PageReport[] | null>(null);
  const run = () => {
    setBusy(true);
    projectSiteCheck(p.id)
      .then(setPages, (e) => toast(String(e)))
      .finally(() => setBusy(false));
  };
  const bad = (r: PageReport) => r.status >= 400 || r.errors.length > 0 || r.brokenImages.length > 0;
  const problems = pages?.filter((r) => bad(r) || r.missingAlt > 0) ?? [];
  const slow = pages?.filter((r) => r.ms > 2000) ?? [];
  return (
    <Card title="Vérifier le site">
      <div className="flex items-center gap-3">
        <p className="flex-1 text-[13px] text-text-3">
          {pages
            ? `${pages.length} page${pages.length > 1 ? "s" : ""} parcourue${pages.length > 1 ? "s" : ""}, ${pages.filter(bad).length} en erreur${slow.length ? `, ${slow.length} lente${slow.length > 1 ? "s" : ""} (plus de 2 s)` : ""}.`
            : `Parcourt les liens à partir de ${p.localUrl} (30 pages au plus) sans suivre les liens de suppression ou de déconnexion.`}
        </p>
        <button className={primary} disabled={busy} onClick={run}>
          {busy ? "Vérification…" : pages ? "Revérifier" : "Vérifier"}
        </button>
      </div>
      {problems.length > 0 && (
        <div className="mt-3 flex flex-col divide-y divide-border border-t border-border">
          {problems.map((r) => (
            <div key={r.path} className="py-2.5 text-[13px]">
              <div className="flex items-center gap-2">
                <span className={`font-mono font-semibold ${bad(r) ? "text-red" : "text-yellow"}`}>{r.status || "?"}</span>
                <button className="font-mono text-text hover:underline truncate" onClick={() => openUrl(`${p.localUrl!.replace(/\/$/, "")}${r.path}`)}>
                  {r.path}
                </button>
                <span className="text-text-3">{r.ms} ms</span>
                {r.linkedFrom.length > 0 && <span className="text-text-3 truncate">lien depuis {r.linkedFrom.join(", ")}</span>}
              </div>
              {r.errors.map((e) => (
                <p key={e} className="mt-1 font-mono text-[12px] text-text-2 break-all">
                  {e}
                </p>
              ))}
              {r.brokenImages.map((src) => (
                <p key={src} className="mt-1 text-[12px] text-text-2 break-all">
                  Image introuvable : {src}
                </p>
              ))}
              {r.missingAlt > 0 && (
                <p className="mt-1 text-[12px] text-text-3">
                  {r.missingAlt} image{r.missingAlt > 1 ? "s" : ""} sans texte alternatif (alt)
                </p>
              )}
            </div>
          ))}
        </div>
      )}
      {pages && problems.length === 0 && <p className="mt-2 text-[13px] text-green">Aucun problème trouvé.</p>}
    </Card>
  );
}

/** Captures d'écran des pages du projet dans `docs/captures` (README, dossier écrit, zip du rendu). */
function CapturesCard({ p }: { p: Project }) {
  const key = `ruche.captures.${p.id}`;
  const [pages, setPages] = useState(() => {
    try {
      return localStorage.getItem(key) ?? "/";
    } catch {
      return "/";
    }
  });
  const [mobile, setMobile] = useState(true);
  const [busy, setBusy] = useState(false);
  const [files, setFiles] = useState<string[]>([]);
  const run = async () => {
    const list = pages.split("\n").map((l) => l.trim()).filter(Boolean).map((l) => (l.startsWith("/") ? l : `/${l}`));
    try {
      localStorage.setItem(key, list.join("\n"));
    } catch {}
    setBusy(true);
    try {
      setFiles(await projectScreenshots(p.id, list, mobile));
    } catch (e) {
      toast(String(e));
    }
    setBusy(false);
  };
  return (
    <Card
      title="Captures"
      action={
        files.length > 0 && (
          <button className="text-[13px] text-text-2 hover:text-text" onClick={() => revealItemInDir(`${p.path}\\${files[0]}`)}>
            Afficher dans l'Explorateur
          </button>
        )
      }
    >
      <div className="flex gap-4 max-[800px]:flex-col">
        <textarea
          className="flex-1 min-h-[84px] p-2.5 rounded-[8px] border border-border bg-bg text-text font-mono text-[12.5px] outline-none focus:border-border-strong resize-y"
          spellCheck={false}
          value={pages}
          onChange={(e) => setPages(e.target.value)}
          placeholder={"/\n/login\n/produits"}
        />
        <div className="flex-1 flex flex-col gap-2.5">
          <p className="text-[13px] text-text-3">
            Une page par ligne, à partir de {p.localUrl}. Images dans <code>docs/captures</code>, prêtes pour le README ou le rendu.
          </p>
          <label className="flex items-center gap-2 cursor-pointer">
            <input type="checkbox" checked={mobile} onChange={(e) => setMobile(e.target.checked)} />
            Version téléphone aussi (390 px)
          </label>
          <div className="flex items-center gap-3">
            <button className={primary} disabled={busy || !pages.trim()} onClick={run}>
              {busy ? "Captures…" : "Prendre les captures"}
            </button>
            {files.length > 0 && <span className="text-[13px] text-text-3">{files.length} image{files.length > 1 ? "s" : ""}</span>}
          </div>
        </div>
      </div>
    </Card>
  );
}

/** Liens rapides du projet : maquette, tableau de tâches, doc, recette… */
function LinksCard({ p }: { p: Project }) {
  const [adding, setAdding] = useState(false);
  const [name, setName] = useState("");
  const [url, setUrl] = useState("");
  const save = (links: Project["links"]) =>
    projectSetLinks(p.id, links).then(
      (np) => setState((s) => ({ projects: s.projects.map((x) => (x.id === np.id ? np : x)) })),
      (e) => toast(String(e)),
    );
  const add = () => {
    const u = /^https?:\/\//i.test(url.trim()) ? url.trim() : `https://${url.trim()}`;
    const n = name.trim() || new URL(u).hostname.replace(/^www\./, "");
    save([...p.links, { name: n, url: u }]).then(() => (setName(""), setUrl(""), setAdding(false)));
  };
  return (
    <Card
      title="Liens rapides"
      action={
        <button className="text-[13px] text-text-2 hover:text-text" onClick={() => setAdding(!adding)}>
          {adding ? "Annuler" : "Ajouter"}
        </button>
      }
    >
      {!p.links.length && !adding && <p className="text-text-3">Maquette Figma, tableau de tâches, doc, serveur de recette : tout ce qu'on ouvre souvent pour ce projet.</p>}
      <div className="flex flex-wrap gap-2">
        {p.links.map((l, i) => (
          <span key={i} className="group inline-flex items-center h-[32px] rounded-[7px] border border-border bg-bg">
            <button className="h-full px-3 hover:text-accent" title={l.url} onClick={() => openUrl(l.url)}>
              {l.name}
            </button>
            <button className="h-full pr-2 text-text-3 hover:text-red hidden group-hover:block" title="Retirer" onClick={() => save(p.links.filter((_, j) => j !== i))}>
              ×
            </button>
          </span>
        ))}
      </div>
      {adding && (
        <form
          className="flex gap-2 mt-3"
          onSubmit={(e) => {
            e.preventDefault();
            add();
          }}
        >
          <input className={`${input} w-[160px]`} placeholder="Nom" maxLength={60} value={name} onChange={(e) => setName(e.target.value)} />
          <input className={`${input} flex-1`} placeholder="https://…" autoFocus value={url} onChange={(e) => setUrl(e.target.value)} />
          <button className={primary} disabled={!url.trim()}>
            Ajouter
          </button>
        </form>
      )}
    </Card>
  );
}

const KindBadge = ({ kind }: { kind: string }) => (
  <span className="px-1.5 py-0.5 rounded-[5px] bg-surface-2 text-[12px] font-medium text-text-2">{KIND_LABELS[kind] ?? kind}</span>
);

// ---------- Liste ----------

function ProjectCard({ p }: { p: Project }) {
  const running = useApp((s) => npmRunning(s, p.id));
  const agendaEvents = useApp((s) => s.agendaEvents);
  const next = useMemo(() => deadlines({ agenda: null, agendaEvents }, 14, p.id)[0], [agendaEvents, p.id]);
  return (
    <div
      onClick={() => navigate({ module: "projects", sub: p.id })}
      className="group flex flex-col gap-2 p-4 rounded-[10px] border border-border bg-surface hover:bg-surface-2 hover:border-border-strong cursor-pointer"
    >
      <div className="flex items-center gap-2">
        <FolderGit2 size={18} className="text-text-2 flex-none" />
        <span className="flex-1 font-semibold truncate">{p.name}</span>
        {next && (
          <span className="px-1.5 rounded-[4px] text-[11px] font-semibold bg-yellow/15 text-yellow" title={next.slot.title}>
            Rendu {dueIn(next.slot.start)}
          </span>
        )}
        <KindBadge kind={p.kind} />
      </div>
      <div className="text-[12.5px] text-text-3 truncate" title={p.path}>
        {p.path}
      </div>
      <div className="flex items-center gap-2 mt-1">
        <span className="flex-1 flex items-center gap-1.5 text-[12.5px] text-text-3">
          {running && <span className="w-2 h-2 rounded-full bg-green" />}
          {running ? "En marche" : p.lastOpened ? `Lancé ${ago(p.lastOpened)}` : "Jamais lancé"}
        </span>
        <button
          className={running ? `${btn} h-[30px] px-3` : `${primary} h-[30px] px-3`}
          onClick={(e) => {
            e.stopPropagation();
            if (running) stopProject(p.id);
            else launchProject(p);
          }}
        >
          {running ? <Square size={12} /> : <Play size={13} />}
          {running ? "Arrêter" : "Lancer"}
        </button>
      </div>
    </div>
  );
}

function ProjectList() {
  const s = useApp((s) => s);
  const projects = profileProjects(s);
  const [installing, setInstalling] = useState(false);
  return (
    <div className="flex flex-col gap-5">
      {installing && <InstallDialog onClose={() => setInstalling(false)} />}
      <div className="flex items-center gap-2">
        <h1 className="flex-1 text-[26px] font-bold tracking-[-0.02em]">Projets</h1>
        <button className={btn} onClick={() => setInstalling(true)} title="Depuis un dépôt Git, une archive ZIP ou un dossier : .env, dépendances, base et migrations">
          <Download size={15} />
          Installer un projet
        </button>
        <button className={primary} onClick={addProject}>
          <Plus size={15} />
          Ajouter un projet
        </button>
      </div>
      {projects.length ? (
        <div className="grid gap-3 grid-cols-[repeat(auto-fill,minmax(280px,1fr))]">
          {projects.map((p) => (
            <ProjectCard key={p.id} p={p} />
          ))}
        </div>
      ) : (
        <p className="text-text-3">Aucun projet dans ce profil. Ajoute un dossier pour le relier à Ruche.</p>
      )}
    </div>
  );
}

// ---------- Fiche projet ----------

function GitCard({ info, reload }: { info: ProjectInfo | null; reload: () => void }) {
  const git = info?.git;
  return (
    <Card
      title="Git"
      action={
        <button title="Actualiser" onClick={reload} className="text-text-3 hover:text-text">
          <RefreshCw size={14} />
        </button>
      }
    >
      {!info ? (
        <p className="text-text-3">Chargement…</p>
      ) : !git ? (
        <p className="text-text-3">Pas de dépôt Git dans ce dossier.</p>
      ) : (
        <div className="flex flex-col gap-2.5">
          <div className="flex items-center gap-2">
            <GitBranch size={15} className="text-text-2" />
            <span className="font-semibold">{git.branch}</span>
            {git.tracking && <span className="text-[12.5px] text-text-3">{git.tracking}</span>}
          </div>
          <div className={git.changes ? "text-yellow" : "text-text-2"}>
            {git.changes ? `${git.changes} fichier${git.changes > 1 ? "s" : ""} modifié${git.changes > 1 ? "s" : ""}` : "Aucune modification"}
          </div>
          {git.lastCommit && (
            <div className="text-[13px]">
              <span className="font-mono text-text-3">{git.lastCommit.hash}</span>{" "}
              <span className="text-text">{git.lastCommit.subject}</span>
              <div className="text-[12.5px] text-text-3">
                {git.lastCommit.author} · {ago(git.lastCommit.time)}
              </div>
            </div>
          )}
          {git.remote && <div className="text-[12.5px] text-text-3 truncate select-text" title={git.remote}>{git.remote}</div>}
        </div>
      )}
    </Card>
  );
}

function ConfigCard({ p, info }: { p: Project; info: ProjectInfo | null }) {
  const scripts = info?.scripts ?? [];
  const [nodes, setNodes] = useState<NodeInstall[]>([]);
  const [phps, setPhps] = useState<Install[]>([]);
  const [jdks, setJdks] = useState<Jdk[]>([]);
  const services = useApp((s) => s.servicesConfig?.services) ?? [];
  const profiles = useApp((s) => s.profiles);
  const s = useApp((s) => s);
  const connections = profileConnections(s);
  const [draft, setDraft] = useState(fields(p));
  const [editors, setEditors] = useState<{ id: string; name: string }[]>([]);
  const dirty = JSON.stringify(draft) !== JSON.stringify(fields(p));
  const set = (patch: Partial<ProjectFields>) => setDraft((d) => ({ ...d, ...patch }));
  const toggle = (list: string[], id: string) => (list.includes(id) ? list.filter((x) => x !== id) : [...list, id]);

  useEffect(() => {
    installedEditors().then(setEditors).catch(() => {});
    nodeInstalls().then(setNodes).catch(() => {});
    serviceInstalls("php").then(setPhps).catch(() => {});
    javaInstalls().then(setJdks).catch(() => {});
  }, []);
  // Lignes Node.js / PHP / Java seulement si le projet (ou son front / back) s'en sert
  const usesJava = p.kind === "java" || scripts.some(isJavaScript);
  const usesNode = p.kind === "node" || scripts.some((sc) => !isJavaScript(sc));
  const usesPhp =
    ["php", "symfony", "laravel"].includes(p.kind) || !!draft.php || services.some((x) => draft.services.includes(x.id) && (x.kind === "apache" || x.kind === "php"));

  const apachePort = services.find((x) => x.kind === "apache")?.port ?? 80;
  const urlFor = (host: string) => `http://${host}${apachePort === 80 ? "" : `:${apachePort}`}`;
  // L'URL locale suit l'adresse tant qu'elle est vide ou qu'elle pointait sur l'ancienne
  const setHost = (value: string) => {
    const host = value.trim().toLowerCase() || null;
    const follow = !draft.localUrl || (draft.host && draft.localUrl === urlFor(draft.host));
    set({ host, ...(follow ? { localUrl: host ? urlFor(host) : null } : {}) });
  };

  const save = async () => {
    try {
      setState({ projects: await projectUpdate(p.id, draft) });
      toast("Projet enregistré");
    } catch (e) {
      return toast(String(e));
    }
    if (draft.host !== (p.host ?? null) || draft.php !== (p.php ?? null) || draft.proxyPort !== (p.proxyPort ?? null)) {
      vhostsApply().then(
        () => draft.host && toast(`${draft.host} est prêt (Apache lancé depuis Ruche)`),
        (e) => toast(`Adresse locale : ${e}`),
      );
    }
  };

  const chip = (on: boolean) =>
    `h-[30px] px-3 rounded-[7px] border text-[13px] font-medium ${on ? "border-accent bg-accent-soft text-text" : "border-border text-text-2 hover:bg-surface-2"}`;

  return (
    <Card
      title="Configuration"
      action={
        dirty ? (
          <div className="flex gap-3 text-[13px] font-semibold">
            <button className="text-text-2 hover:text-text" onClick={() => setDraft(fields(p))}>
              Annuler
            </button>
            <button className="text-accent hover:underline" onClick={save}>
              Enregistrer
            </button>
          </div>
        ) : (
          <button
            className="text-[13px] font-semibold text-text-2 hover:text-text"
            title="Écrit services, versions de PHP et Node, adresse et nom de base dans ruche.json : à commiter, Ruche le suit à l'installation chez les autres"
            onClick={() => projectRucheWrite(p.id).then((f) => { toast(`${f} écrit : à commiter.`); window.dispatchEvent(new Event("ruche-git")); }, (e) => toast(String(e)))}
          >
            Écrire ruche.json
          </button>
        )
      }
    >
      <div className="grid grid-cols-[130px_1fr] items-center gap-x-4 gap-y-3">
        <span className="text-text-2">Nom</span>
        <input className={input} value={draft.name} maxLength={80} onChange={(e) => set({ name: e.target.value })} />

        <span className="text-text-2">Éditeur</span>
        <select className={input} value={draft.editor ?? ""} onChange={(e) => set({ editor: e.target.value || null })}>
          <option value="">Aucun</option>
          {editors.map((e) => (
            <option key={e.id} value={e.id}>
              {e.name}
            </option>
          ))}
          {draft.editor && !editors.some((e) => e.id === draft.editor) && (
            <option value={draft.editor}>{draft.editor} (introuvable)</option>
          )}
        </select>

        <span className="text-text-2">Adresse locale</span>
        <input
          className={input}
          placeholder="mon-projet.test ou mon-projet.local"
          title="Servie par Apache lancé depuis Ruche. Windows demande l'autorisation de modifier le fichier hosts."
          value={draft.host ?? ""}
          onChange={(e) => setHost(e.target.value)}
        />
        {draft.host && (
          <>
            <span className="text-text-2">Vers le port</span>
            <input
              className={input}
              inputMode="numeric"
              placeholder="vide : Apache sert le dossier · 5173 pour Vite, 3000 pour Next…"
              title="Serveur du projet lancé par npm (Vite, Next, Nuxt…) : l'adresse locale y renvoie, rechargement à chaud compris"
              value={draft.proxyPort ?? ""}
              onChange={(e) => {
                const n = Number(e.target.value.replace(/\D/g, ""));
                set({ proxyPort: n > 0 && n < 65536 ? n : null });
              }}
            />
          </>
        )}
        {p.host && p.host === draft.host && (
          <>
            <span />
            <HttpsLine host={p.host} />
          </>
        )}

        <span className="text-text-2">URL locale</span>
        <input
          className={input}
          placeholder="http://localhost/mon-projet"
          value={draft.localUrl ?? ""}
          onChange={(e) => set({ localUrl: e.target.value || null })}
        />

        <span className="text-text-2">{usesJava ? "Lancement" : "Commande npm"}</span>
        <select className={input} value={draft.npmScript ?? ""} onChange={(e) => set({ npmScript: e.target.value || null, extraScripts: draft.extraScripts.filter((x) => x !== e.target.value) })}>
          <option value="">{scripts.length ? "Aucune" : usesJava ? "Aucune (ni Spring Boot ni JavaFX)" : "Aucune (pas de package.json)"}</option>
          {scripts.map((sc) => (
            <option key={sc} value={sc}>
              {runLabel(sc)}
            </option>
          ))}
          {draft.npmScript && !scripts.includes(draft.npmScript) && <option value={draft.npmScript}>{runLabel(draft.npmScript)} (introuvable)</option>}
        </select>

        {scripts.some((sc) => sc !== draft.npmScript) && (
          <>
            <span className="text-text-2 self-start mt-1.5">En plus</span>
            <div className="flex flex-wrap gap-1.5">
              {scripts
                .filter((sc) => sc !== draft.npmScript)
                .map((sc) => (
                  <button
                    key={sc}
                    title="Script lancé en même temps, avec « Lancer le projet »"
                    className={chip(draft.extraScripts.includes(sc))}
                    onClick={() => set({ extraScripts: toggle(draft.extraScripts, sc) })}
                  >
                    {runLabel(sc)}
                  </button>
                ))}
            </div>
          </>
        )}

        {usesNode && (
          <>
            <span className="text-text-2">Node.js</span>
            <select className={input} value={draft.nodeVersion ?? ""} onChange={(e) => set({ nodeVersion: e.target.value || null })}>
              <option value="">Automatique{info?.nodeSpec ? ` (${info.nodeSpec} demandé par ${info.nodeSource})` : ""}</option>
              {nodes.map((n) => (
                <option key={n.version} value={n.version}>
                  {n.version} · {NODE_SOURCES[n.source]}
                </option>
              ))}
              {draft.nodeVersion && !nodes.some((n) => n.version === draft.nodeVersion) && (
                <option value={draft.nodeVersion}>{draft.nodeVersion} (introuvable)</option>
              )}
            </select>
          </>
        )}

        {usesJava && (
          <>
            <span className="text-text-2">Java</span>
            <select className={input} value={draft.java ?? ""} onChange={(e) => set({ java: e.target.value || null })}>
              <option value="">Automatique{info?.javaSpec ? ` (Java ${info.javaSpec} demandé par le projet)` : " (JAVA_HOME de Windows)"}</option>
              {jdks.map((j) => (
                <option key={j.home} value={j.home}>
                  {j.version} · {j.home}
                </option>
              ))}
              {draft.java && !jdks.some((j) => j.home === draft.java) && <option value={draft.java}>{draft.java} (introuvable)</option>}
            </select>
          </>
        )}

        {usesPhp && (phps.length > 0 || draft.php) && (
          <>
            <span className="text-text-2">PHP</span>
            <select className={input} value={draft.php ?? ""} onChange={(e) => set({ php: e.target.value || null })}>
              <option value="">Celle du service PHP</option>
              {phps.map((i) => (
                <option key={i.binary} value={i.binary}>
                  {i.label}
                </option>
              ))}
              {draft.php && !phps.some((i) => i.binary === draft.php) && <option value={draft.php}>{draft.php} (introuvable)</option>}
            </select>
          </>
        )}

        <span className="text-text-2">Base de données</span>
        <div className="flex gap-1.5 min-w-0">
          <select className={`${input} flex-1 min-w-0`} value={draft.database ?? ""} onChange={(e) => set({ database: e.target.value || null })}>
            <option value="">Aucune</option>
            {connections.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))}
            {draft.database && !connections.some((c) => c.id === draft.database) && <option value={draft.database}>Connexion introuvable</option>}
          </select>
          {p.database && connections.some((c) => c.id === p.database) && (
            <button className={btn} onClick={() => navigate({ module: "databases", sub: p.database! })}>
              Ouvrir
            </button>
          )}
        </div>

        <span className="text-text-2 self-start mt-1.5">Services</span>
        <div className="flex flex-wrap gap-1.5">
          {services.length ? (
            services.map((svc) => (
              <button key={svc.id} className={chip(draft.services.includes(svc.id))} onClick={() => set({ services: toggle(draft.services, svc.id) })}>
                {svc.name}
              </button>
            ))
          ) : (
            <span className="text-text-3 mt-1.5">Aucun service configuré.</span>
          )}
        </div>

        <span className="text-text-2 self-start mt-1.5">Docker</span>
        <ContainerPicker value={draft.containers} onChange={(containers) => set({ containers })} chip={chip} />

        <span className="text-text-2 self-start mt-1.5">Profils</span>
        <div className="flex flex-wrap gap-1.5">
          {profiles.map((pr) => (
            <button key={pr.id} className={chip(draft.profileIds.includes(pr.id))} onClick={() => set({ profileIds: toggle(draft.profileIds, pr.id) })}>
              <span className="inline-block w-2 h-2 rounded-full mr-1.5" style={{ background: pr.color }} />
              {pr.name}
            </button>
          ))}
        </div>
      </div>
    </Card>
  );
}

/** Conteneurs Docker démarrés avec le projet : ceux du moteur, plus ceux déjà choisis s'il est éteint. */
function ContainerPicker({ value, onChange, chip }: { value: string[]; onChange: (v: string[]) => void; chip: (on: boolean) => string }) {
  const [names, setNames] = useState<string[] | null>(null);
  useEffect(() => {
    dockerContainers().then((l) => setNames(l.map((c) => c.name)), () => setNames(null));
  }, []);
  const all = [...new Set([...(names ?? []), ...value])];
  return (
    <div className="flex flex-wrap gap-1.5">
      {all.length ? (
        all.map((n) => (
          <button key={n} className={chip(value.includes(n))} onClick={() => onChange(value.includes(n) ? value.filter((x) => x !== n) : [...value, n])}>
            {n}
          </button>
        ))
      ) : (
        <span className="text-text-3 mt-1.5">{names ? "Aucun conteneur." : "Docker Desktop n'est pas lancé."}</span>
      )}
    </div>
  );
}

/** Lancer, ou Arrêter / Redémarrer quand le script npm tourne. */
/** Partage sur Internet de l'URL locale du projet (fournisseur choisi dans Services). */
function ShareButton({ p }: { p: Project }) {
  const shared = useApp((s) => s.tunnels.find((t) => t.projectId === p.id));
  const [busy, setBusy] = useState(false);
  if (shared) {
    return (
      <div className="flex items-center gap-2">
        <button className={btn} title={shared.url} onClick={() => copyLink(shared.url)}>
          <Globe size={14} className="text-green" />
          Copier le lien public
        </button>
        <button className={btn} onClick={() => tunnelStop(shared.id)}>
          Arrêter le partage
        </button>
      </div>
    );
  }
  return (
    <button
      className={btn}
      disabled={!p.localUrl || busy}
      title={p.localUrl ? "Donne une adresse publique à l'URL locale (Services > Partage sur Internet)" : "Renseigne l'URL locale du projet pour le partager"}
      onClick={async () => {
        setBusy(true);
        await share({ project: p.id });
        setBusy(false);
      }}
    >
      <Globe size={14} />
      {busy ? "Ouverture…" : "Partager"}
    </button>
  );
}

function RunControls({ p }: { p: Project }) {
  const running = useApp((s) => npmRunning(s, p.id));
  const working = useApp((s) => s.workingOn?.id === p.id);
  const end = working && (
    <button className={btn} title="Arrête ce que le lancement a démarré (services, script, conteneurs)" onClick={() => endWork()}>
      <Square size={13} />
      Terminer
    </button>
  );
  if (!running) {
    return (
      <div className="flex items-center gap-2">
        <button className={primary} onClick={() => launchProject(p)}>
          <Play size={14} />
          {working ? "Relancer" : "Lancer le projet"}
        </button>
        {end}
      </div>
    );
  }
  return (
    <div className="flex items-center gap-2">
      <span className="flex items-center gap-1.5 mr-1 text-[13px] text-text-2">
        <span className="w-2 h-2 rounded-full bg-green" />
        En marche
      </span>
      <button className={btn} onClick={() => restartProject(p.id)}>
        <RotateCw size={14} />
        Redémarrer
      </button>
      <button className={btn} onClick={() => stopProject(p.id)}>
        <Square size={13} />
        Arrêter
      </button>
      {end}
    </div>
  );
}

const NO_LINES: string[] = [];

/** Sortie de `npm run <script>`, en direct. */
function LogsCard({ p }: { p: Project }) {
  const key = npmKey(p.id);
  const lines = useApp((s) => s.serviceLogs[key]) ?? NO_LINES;
  const error = useApp((s) => s.serviceStatus.find((x) => x.id === key)?.message);
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => {
    loadLogs(key).catch(() => {});
  }, [key]);

  // Défile la zone de logs seulement (pas la page)
  useEffect(() => {
    if (box.current) box.current.scrollTop = box.current.scrollHeight;
  }, [lines.length]);

  return (
    <Card title={`Logs · ${runLabel(p.npmScript ?? "")}`} action={error && <span className="text-[12.5px] text-red">{error}</span>}>
      <div ref={box} className="-m-4 px-4 py-3 h-[260px] overflow-auto font-mono text-[12.5px] leading-relaxed text-text-2 select-text whitespace-pre-wrap">
        {lines.length ? lines.map((l, i) => <div key={i}>{l}</div>) : <span className="text-text-3">Pas encore lancé.</span>}
      </div>
    </Card>
  );
}

/** Lignes gardées à l'écran. */
const MAX_LINES = 2000;
/** Couleur d'une ligne de log : erreurs en rouge, avertissements en jaune. */
const lineClass = (l: string) =>
  /\b(ERROR|CRITICAL|ALERT|EMERGENCY|FATAL|Exception|Fatal error|Uncaught)\b/i.test(l) ? "text-red" : /\b(WARNING|WARN|Deprecated)\b/i.test(l) ? "text-yellow" : "";

/** Fichiers de logs du projet (Laravel, Symfony…), suivis en direct. */
function FileLogsCard({ p }: { p: Project }) {
  const [files, setFiles] = useState<string[]>([]);
  const [file, setFile] = useState<string | null>(null);
  const [lines, setLines] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [onlyErrors, setOnlyErrors] = useState(false);
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => {
    projectLogs(p.id).then((f) => {
      setFiles(f);
      setFile((cur) => (cur && f.includes(cur) ? cur : (f[0] ?? null)));
    }, () => {});
  }, [p.id]);

  // Lecture de la fin du fichier puis de la suite, toutes les 1,5 s
  useEffect(() => {
    if (!file) return;
    let pos: number | null = null;
    let live = true;
    const tick = () =>
      projectLogTail(p.id, file, pos).then(
        (c) => {
          if (!live) return;
          setError(null);
          if (!c.reset && pos === c.size) return;
          pos = c.size;
          const fresh = c.text.split(/\r?\n/).filter((l) => l !== "");
          setLines((prev) => (c.reset ? fresh : [...prev, ...fresh]).slice(-MAX_LINES));
        },
        (e) => live && setError(String(e)),
      );
    tick();
    const t = setInterval(tick, 1500);
    return () => {
      live = false;
      clearInterval(t);
    };
  }, [p.id, file]);

  const shown = onlyErrors ? lines.filter((l) => lineClass(l) === "text-red") : lines;
  useEffect(() => {
    if (box.current) box.current.scrollTop = box.current.scrollHeight;
  }, [shown.length]);

  if (!files.length) return null;
  return (
    <Card
      title="Logs du projet"
      action={
        <div className="flex items-center gap-3 text-[12.5px]">
          {error && <span className="text-red">{error}</span>}
          <label className="flex items-center gap-1.5 text-text-2 cursor-pointer">
            <input type="checkbox" checked={onlyErrors} onChange={(e) => setOnlyErrors(e.target.checked)} />
            Erreurs seulement
          </label>
          <select className="h-[28px] px-2 rounded-[7px] border border-border bg-bg text-text" value={file ?? ""} onChange={(e) => setFile(e.target.value)}>
            {files.map((f) => (
              <option key={f}>{f}</option>
            ))}
          </select>
        </div>
      }
    >
      <div ref={box} className="-m-4 px-4 py-3 h-[300px] overflow-auto font-mono text-[12.5px] leading-relaxed text-text-2 select-text whitespace-pre-wrap">
        {shown.length ? shown.map((l, i) => <div key={i} className={lineClass(l)}>{l}</div>) : <span className="text-text-3">{onlyErrors ? "Aucune erreur." : "Fichier vide."}</span>}
      </div>
    </Card>
  );
}

function ProjectDetail({ p }: { p: Project }) {
  const [info, setInfo] = useState<ProjectInfo | null>(null);
  const [confirm, setConfirm] = useState(false);
  const hasDb = useApp((s) => !!p.database && s.dbConnections.some((c) => c.id === p.database));
  const dbDriver = useApp((s) => s.dbConnections.find((c) => c.id === p.database)?.driver);
  const inspect = () => projectInspect(p.id).then(setInfo).catch((e) => toast(String(e)));

  useEffect(() => {
    inspect();
  }, [p.id]);

  // Seulement pour ce PC : les autres PC synchronisés gardent leur dossier
  const relocate = () =>
    projectRelocate(p.id)
      .then((np) => np && setState((s) => ({ projects: s.projects.map((x) => (x.id === np.id ? np : x)) })))
      .then(inspect)
      .catch((e) => toast(String(e)));

  const remove = () =>
    projectRemove(p.id)
      .then((projects) => {
        setState({ projects });
        navigate({ module: "projects" });
      })
      .catch((e) => toast(String(e)));

  return (
    <div className="flex flex-col gap-5">
      <div className="flex items-start gap-4">
        <div className="flex-1 min-w-0">
          <div className="flex items-center gap-2.5">
            <h1 className="text-[26px] font-bold tracking-[-0.02em] truncate">{p.name}</h1>
            <KindBadge kind={info?.kind ?? p.kind} />
          </div>
          <div className="text-[13px] text-text-3 truncate select-text" title={p.path}>
            {p.path}
          </div>
        </div>
        <ShareButton p={p} />
        <RunControls p={p} />
      </div>

      <div className="flex flex-wrap gap-2">
        <button className={btn} disabled={!p.editor} onClick={() => openEditor(p.id)}>
          <Code2 size={15} />
          Ouvrir dans l'éditeur
        </button>
        <button className={btn} onClick={() => openFolder(p.id)}>
          <FolderOpen size={15} />
          Explorateur
        </button>
        <button className={btn} onClick={() => openTerminalTab("cmd", p.id)}>
          <SquareTerminal size={15} />
          Invite de commandes
        </button>
        <div className="flex-1" />
        {confirm ? (
          <div className="flex items-center gap-3 text-[13px]">
            <span className="text-text-2">Retirer de Ruche ? Le dossier n'est pas supprimé.</span>
            <button className="font-semibold text-red hover:underline" onClick={remove}>
              Retirer
            </button>
            <button className="text-text-2 hover:underline" onClick={() => setConfirm(false)}>
              Annuler
            </button>
          </div>
        ) : (
          <button className={btn} onClick={() => setConfirm(true)}>
            <Trash2 size={15} />
            Retirer
          </button>
        )}
      </div>

      {info?.exists === false && (
        <div className="flex items-center gap-2 text-yellow">
          <AlertTriangle size={15} />
          Dossier introuvable sur ce PC : déplacé, supprimé, ou projet venu d'un autre PC.
          <button className="font-semibold text-accent hover:underline" onClick={relocate}>
            Choisir son dossier sur ce PC
          </button>
        </div>
      )}

      <div className="grid gap-4 grid-cols-[minmax(0,1fr)_minmax(0,1.4fr)] max-[1100px]:grid-cols-1">
        <GitCard info={info} reload={inspect} />
        <ConfigCard key={`config-${p.id}`} p={p} info={info} />
      </div>

      <div className="grid gap-4 grid-cols-2 max-[1100px]:grid-cols-1">
        <LinksCard key={`links-${p.id}`} p={p} />
        <ProjectNotesCard p={p} />
      </div>

      <DeadlinesCard p={p} />

      {info?.git && <ContributorsCard key={`contributors-${p.id}`} p={p} />}
      <TestsCard key={`tests-${p.id}`} p={p} />
      {ROUTE_KINDS.includes(info?.kind ?? p.kind) && <RoutesCard key={`routes-${p.id}`} p={p} />}
      {["symfony", "laravel"].includes(info?.kind ?? p.kind) && <DumpsCard key={`dumps-${p.id}`} p={p} />}
      {p.database && dbDriver === "mysql" && <SqlLogCard key={`sqllog-${p.id}`} p={p} />}

      <div className="grid gap-4 grid-cols-2 max-[1100px]:grid-cols-1">
        <DeliveryCard key={`delivery-${p.id}`} p={p} hasDb={hasDb} />
        <PresentationCard key={`presentation-${p.id}`} p={p} hasDb={hasDb} />
      </div>

      <SupabaseCard key={`supabase-${p.id}`} p={p} />

      <DeployCard key={`deploy-${p.id}`} p={p} />

      {p.localUrl && <CapturesCard key={`captures-${p.id}`} p={p} />}
{p.localUrl && <SiteCheckCard key={`sitecheck-${p.id}`} p={p} />}

      {(PHP_KINDS.includes(p.kind) || hasDb) && (
        <div className={`grid gap-4 ${PHP_KINDS.includes(p.kind) && hasDb ? "grid-cols-2 max-[1100px]:grid-cols-1" : ""}`}>
          {PHP_KINDS.includes(p.kind) && <ErrorsCard p={p} />}
          {hasDb && <SnapshotsCard key={p.database!} db={p.database!} />}
        </div>
      )}

      {info?.git && <GitPanel key={`git-${p.id}`} p={p} reload={inspect} />}
      {info?.git && <GitTools key={`gittools-${p.id}`} p={p} reload={inspect} />}

      {!!info?.envFiles.length && !hasDb && <EnvDbCard key={`envdb-${p.id}`} p={p} />}

      {!!info?.envFiles.length && <EnvCard key={`env-${p.id}`} p={p} files={info.envFiles} reload={inspect} />}

      {p.npmScript && <LogsCard p={p} />}
      <FileLogsCard key={`filelogs-${p.id}`} p={p} />

      {info?.readme && (
        <Card title="README">
          <pre className="max-h-[420px] overflow-auto whitespace-pre-wrap font-[inherit] text-[13.5px] leading-relaxed text-text-2 select-text">
            {info.readme}
          </pre>
        </Card>
      )}
    </div>
  );
}

/** Projets (§6.12) : liste, fiche projet, « Lancer le projet ». */
export default function ProjectsView({ sub }: { sub?: string }) {
  const project = useApp((s) => s.projects.find((p) => p.id === sub));
  return project ? <ProjectDetail p={project} /> : <ProjectList />;
}
