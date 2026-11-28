import { Fragment, useEffect, useState, type ReactNode } from "react";
import {
  ArrowUp, ChevronRight, CircleCheck, Cloud, File, FileArchive, FileCode, FileImage, FileSpreadsheet, FileText, FileVideo, Folder, FolderOpen, RefreshCw, Search, X,
} from "lucide-react";
import { toast } from "../../lib/store";
import { driveList, driveOpen, driveReveal, driveSearch, type DriveEntry, type DriveRoot } from "../../lib/tauri";
import { parentOf } from "../notes/notes";

/** Statut OneDrive, avec les mêmes repères que l'Explorateur. */
function SyncIcon({ sync }: { sync: DriveEntry["sync"] }) {
  if (!sync) return null;
  const [Icon, cls, label] =
    sync === "cloud"
      ? [Cloud, "text-text-3", "En ligne uniquement : téléchargé à l'ouverture"]
      : sync === "pinned"
        ? [CircleCheck, "text-bg fill-green", "Toujours conservé sur cet appareil"]
        : [CircleCheck, "text-green", "Disponible sur cet appareil"];
  return (
    <span className="w-[18px] flex-none grid place-items-center" title={label} aria-label={label}>
      <Icon size={14} className={cls} />
    </span>
  );
}

const toolBtn = "w-[30px] h-[30px] rounded-[6px] grid place-items-center text-text-2 hover:bg-hover hover:text-text disabled:opacity-40 disabled:pointer-events-none";

const ICONS: [RegExp, typeof File][] = [
  [/\.(png|jpe?g|gif|webp|svg|bmp|ico|heic)$/i, FileImage],
  [/\.(xlsx?|csv|ods)$/i, FileSpreadsheet],
  [/\.(zip|rar|7z|tar|gz)$/i, FileArchive],
  [/\.(mp4|mkv|avi|mov|webm)$/i, FileVideo],
  [/\.(js|ts|tsx|php|py|rs|java|c|cpp|cs|html|css|json|sql|sh)$/i, FileCode],
  [/\.(txt|md|pdf|docx?|odt|pptx?|rtf)$/i, FileText],
];
const iconFor = (e: DriveEntry) => (e.dir ? Folder : (ICONS.find(([re]) => re.test(e.name))?.[1] ?? File));

const size = (n: number) =>
  n < 1024 ? `${n} o` : n < 1024 ** 2 ? `${(n / 1024).toFixed(0)} Ko` : n < 1024 ** 3 ? `${(n / 1024 ** 2).toFixed(1)} Mo` : `${(n / 1024 ** 3).toFixed(1)} Go`;
const date = (s: number) =>
  s ? new Date(s * 1000).toLocaleString("fr-FR", { day: "2-digit", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit" }) : "";

// Dossier courant gardé entre deux visites
let last: { root: string; path: string } | null = null;

/** Drive > OneDrive (§6.9) : explorateur des dossiers synchronisés par Windows. */
export default function LocalDriveView({ roots, extra }: { roots: DriveRoot[]; extra?: ReactNode }) {
  const known = roots.some((r) => r.id === last?.root);
  const [root, setRoot] = useState(known ? last!.root : roots[0].id);
  const [path, setPath] = useState(known ? last!.path : "");
  const [entries, setEntries] = useState<DriveEntry[] | null>(null);
  const [search, setSearch] = useState("");
  const [found, setFound] = useState<DriveEntry[] | null>(null);
  const [reload, setReload] = useState(0);

  useEffect(() => {
    if (!root) return;
    last = { root, path };
    setEntries(null);
    driveList(root, path).then(setEntries, (e) => {
      toast(`Drive : ${e}`);
      if (path) setPath("");
    });
  }, [root, path, reload]);

  useEffect(() => {
    const text = search.trim();
    if (text.length < 2 || !root) return setFound(null);
    const t = setTimeout(() => driveSearch(root, text).then(setFound, (e) => toast(`Recherche : ${e}`)), 300);
    return () => clearTimeout(t);
  }, [search, root]);

  const current = roots.find((r) => r.id === root) ?? roots[0];
  const crumbs = path ? path.split("/") : [];
  const open = (e: DriveEntry) => {
    if (e.dir) {
      setSearch("");
      setPath(e.path);
    } else driveOpen(root, e.path).catch((err) => toast(`${err}`));
  };
  const reveal = (p: string) => driveReveal(root, p).catch((err) => toast(`${err}`));
  const list = found ?? entries;

  return (
    <div className="h-full flex flex-col">
      {roots.length > 1 && (
        <div className="flex-none flex gap-1 px-3 pt-2 border-b border-border">
          {roots.map((r) => (
            <button
              key={r.id}
              title={r.path}
              onClick={() => {
                setRoot(r.id);
                setPath("");
                setSearch("");
              }}
              className={`h-[34px] px-3 -mb-px rounded-t-[7px] border font-medium ${
                r.id === root ? "bg-surface-2 border-border border-b-surface-2 text-text" : "border-transparent text-text-2 hover:text-text"
              }`}
            >
              {r.name}
            </button>
          ))}
        </div>
      )}
      <div className="h-[46px] flex-none flex items-center gap-1 px-3 border-b border-border">
        <button className={toolBtn} title="Dossier parent" disabled={!path} onClick={() => setPath(parentOf(path))}>
          <ArrowUp size={16} />
        </button>
        <button className={toolBtn} title="Actualiser" onClick={() => setReload((n) => n + 1)}>
          <RefreshCw size={15} />
        </button>
        <div className="flex-1 min-w-0 flex items-center gap-1 mx-2 text-[14px] text-text-2 overflow-hidden whitespace-nowrap">
          <button className="rounded-[5px] px-1 hover:text-text hover:bg-hover" onClick={() => setPath("")} title={current.path}>
            {current.name}
          </button>
          {crumbs.map((c, i) => (
            <Fragment key={i}>
              <ChevronRight size={14} className="flex-none text-text-3" />
              <button
                className={`rounded-[5px] px-1 truncate hover:bg-hover ${i === crumbs.length - 1 ? "text-text font-semibold" : "hover:text-text"}`}
                onClick={() => setPath(crumbs.slice(0, i + 1).join("/"))}
              >
                {c}
              </button>
            </Fragment>
          ))}
        </div>
        <label className="w-[240px] h-[30px] flex items-center gap-2 px-2.5 rounded-[7px] border border-border bg-surface text-text-3 focus-within:border-border-strong">
          <Search size={14} className="flex-none" />
          <input
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder={`Rechercher dans ${current.name}`}
            className="flex-1 min-w-0 bg-transparent outline-none text-text placeholder:text-text-3"
          />
          {search && (
            <button className="text-text-3 hover:text-text" onClick={() => setSearch("")}>
              <X size={14} />
            </button>
          )}
        </label>
        <button
          className="h-[30px] flex items-center gap-2 px-3 rounded-[7px] text-text-2 hover:bg-hover hover:text-text font-medium"
          onClick={() => reveal(path)}
        >
          <FolderOpen size={14} />
          Afficher dans l'Explorateur
        </button>
        {extra}
      </div>

      <div className="flex-1 min-h-0 overflow-y-auto px-3 py-2">
        {list === null ? (
          <p className="px-2 py-1 text-text-3">{found === null && search.trim().length >= 2 ? "Recherche…" : "Chargement…"}</p>
        ) : list.length ? (
          list.map((e) => {
            const Icon = iconFor(e);
            return (
              <div
                key={e.path}
                onDoubleClick={() => open(e)}
                onClick={() => e.dir && open(e)}
                className="group h-[36px] flex items-center gap-3 px-2 rounded-[7px] hover:bg-hover cursor-default"
                title={e.dir ? undefined : "Double-clic pour ouvrir"}
              >
                <Icon size={17} className={`flex-none ${e.dir ? "text-accent" : "text-text-3"}`} />
                <span className="flex-1 min-w-0 truncate">
                  {e.name}
                  {found && parentOf(e.path) && <span className="ml-2 text-[12.5px] text-text-3">{parentOf(e.path)}</span>}
                </span>
                <button
                  className="opacity-0 group-hover:opacity-100 text-[12.5px] text-text-2 hover:text-text px-1.5"
                  onClick={(ev) => {
                    ev.stopPropagation();
                    reveal(e.path);
                  }}
                >
                  Afficher dans l'Explorateur
                </button>
                <SyncIcon sync={e.sync} />
                <span className="w-[150px] flex-none text-right text-[12.5px] text-text-3">{date(e.modified)}</span>
                <span className="w-[70px] flex-none text-right text-[12.5px] text-text-3">{e.dir ? "" : size(e.size)}</span>
              </div>
            );
          })
        ) : (
          <p className="px-2 py-1 text-text-3">{found ? "Aucun résultat." : "Dossier vide."}</p>
        )}
      </div>
    </div>
  );
}
