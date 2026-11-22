import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { AppWindow, CalendarDays, Database, FileText, FolderGit2, FileQuestion, X, type LucideIcon } from "lucide-react";
import { getState, navigate, toast, useApp } from "../lib/store";
import { dropApply, type DropItem } from "../lib/features";
import { loadProjects } from "../modules/projects/projects";
import { loadAgenda } from "../modules/agenda/agenda";
import { loadApps, toggleFavorite } from "../modules/apps/apps";
import { loadNotes } from "../modules/notes/notes";
import { dbImport, dbSchemas, type Project } from "../lib/tauri";
import { isLocal, profileConnections } from "../modules/databases/databases";

/** Ce que Ruche peut faire de chaque type de fichier déposé. */
const ACTIONS: Record<DropItem["kind"], { action: string; label: string; icon: LucideIcon } | null> = {
  folder: { action: "project", label: "Ajouter comme projet", icon: FolderGit2 },
  ics: { action: "agenda", label: "Importer dans l'agenda", icon: CalendarDays },
  md: { action: "note", label: "Copier dans Notes", icon: FileText },
  exe: { action: "app", label: "Ajouter aux applications favorites", icon: AppWindow },
  sql: { action: "sql", label: "Importer dans une base locale (instantané pris avant)", icon: Database },
  other: null,
};

const btn = "h-[34px] inline-flex items-center gap-2 px-3.5 rounded-[8px] font-semibold border border-border bg-surface text-text hover:bg-surface-2 disabled:opacity-40";
const sel = "flex-1 min-w-0 h-[34px] px-3 rounded-[8px] border border-border bg-bg text-text outline-none focus:border-border-strong disabled:opacity-40";
const primary = `${btn} border-accent bg-accent text-white hover:bg-accent hover:brightness-110`;

/** Fichiers déposés sur la fenêtre : on propose de les ranger, rien n'est fait sans confirmation. */
export default function DropDialog() {
  const [items, setItems] = useState<DropItem[] | null>(null);
  const [skip, setSkip] = useState<Set<number>>(new Set());
  const [busy, setBusy] = useState(false);
  // Base cible des .sql : connexion locale hors lecture seule, puis base
  const conns = profileConnections(useApp((s) => s)).filter((c) => !c.readOnly && !c.ssh && (c.driver === "sqlite" || isLocal(c.host)));
  const [conn, setConn] = useState("");
  const [schemas, setSchemas] = useState<string[]>([]);
  const [schema, setSchema] = useState("");
  const hasSql = !!items?.some((i) => i.kind === "sql");

  useEffect(() => {
    setSchemas([]);
    setSchema("");
    if (conn)
      dbSchemas(conn).then((l) => {
        setSchemas(l);
        setSchema(l[0] ?? "");
      }, (e) => toast(String(e)));
  }, [conn]);

  useEffect(() => {
    const un = listen<DropItem[]>("files-dropped", ({ payload }) => {
      setSkip(new Set());
      setItems(payload);
    });
    return () => void un.then((f) => f());
  }, []);
  if (!items) return null;
  const close = () => setItems(null);
  const todo = items.filter((i) => ACTIONS[i.kind] && !skip.has(i.index));
  const sqlReady = !todo.some((i) => i.kind === "sql") || (!!conn && !!schema);

  const apply = async () => {
    setBusy(true);
    const profile = getState().activeProfile;
    let last: (() => void) | null = null;
    for (const i of todo) {
      const a = ACTIONS[i.kind]!;
      try {
        const r = await dropApply(i.index, a.action, profile);
        if (a.action === "project") {
          await loadProjects();
          const id = (r as Project).id;
          last = () => navigate({ module: "projects", sub: id });
        } else if (a.action === "agenda") {
          await loadAgenda();
          last = () => navigate({ module: "agenda" });
        } else if (a.action === "app") {
          await loadApps();
          toggleFavorite((r as { id: string }).id, true);
        } else if (a.action === "sql") {
          if ((await dbImport(conn, schema, i.index)) !== null) toast(`${i.name} importé dans ${schema}`);
          last = () => navigate({ module: "databases", sub: conn });
        } else if (a.action === "note") {
          await loadNotes();
          last = () => navigate({ module: "notes" });
        }
      } catch (e) {
        toast(`${i.name} : ${e}`);
      }
    }
    setBusy(false);
    close();
    last?.();
  };

  return (
    <div className="fixed inset-0 z-50 grid place-items-center bg-black/50 anim-overlay" onClick={close}>
      <div className="w-[520px] max-w-[92vw] flex flex-col gap-4 p-5 rounded-[12px] border border-border bg-sidebar" onClick={(e) => e.stopPropagation()}>
        <div className="flex items-center">
          <h2 className="flex-1 font-semibold text-[16px]">Ranger {items.length > 1 ? `${items.length} fichiers` : "le fichier"}</h2>
          <button className="w-[30px] h-[30px] grid place-items-center rounded-[6px] text-text-2 hover:bg-hover" onClick={close} title="Fermer">
            <X size={16} />
          </button>
        </div>
        <div className="flex flex-col gap-1 max-h-[50vh] overflow-auto">
          {items.map((i) => {
            const a = ACTIONS[i.kind];
            const Icon = a?.icon ?? FileQuestion;
            return (
              <label key={i.index} className={`flex items-center gap-3 px-3 py-2 rounded-[8px] ${a ? "hover:bg-hover cursor-pointer" : "opacity-60"}`}>
                <input type="checkbox" disabled={!a} checked={!!a && !skip.has(i.index)} onChange={() => setSkip((s) => (s.has(i.index) ? new Set([...s].filter((x) => x !== i.index)) : new Set([...s, i.index])))} />
                <Icon size={16} className="flex-none text-text-2" />
                <div className="flex-1 min-w-0">
                  <div className="font-medium truncate">{i.name}</div>
                  <div className="text-[12.5px] text-text-3">{a ? a.label : "Ruche ne sait rien faire de ce type de fichier"}</div>
                </div>
              </label>
            );
          })}
        </div>
        {hasSql && (
          <div className="flex gap-2">
            <select className={sel} value={conn} onChange={(e) => setConn(e.target.value)}>
              <option value="">{conns.length ? "Connexion…" : "Aucune base locale dans Databases"}</option>
              {conns.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name}
                </option>
              ))}
            </select>
            <select className={sel} value={schema} disabled={!schemas.length} onChange={(e) => setSchema(e.target.value)}>
              {schemas.map((s) => (
                <option key={s}>{s}</option>
              ))}
            </select>
          </div>
        )}
        <p className="text-[12.5px] text-text-3">Les fichiers ne sont ni déplacés ni modifiés : un dossier est relié, un .ics ou un .md est copié.</p>
        <div className="flex justify-end gap-2">
          <button className={btn} onClick={close}>
            Annuler
          </button>
          <button className={primary} disabled={busy || !todo.length || !sqlReady} onClick={apply}>
            {busy ? "En cours…" : "Ranger"}
          </button>
        </div>
      </div>
    </div>
  );
}
