import { useEffect, useRef, useState, type ReactNode } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  ChevronRight, Columns2, Eye, FilePlus, FileText, Folder, FolderOpen, FolderPlus, NotebookPen, Pencil, RefreshCw, Search, Trash2, X,
} from "lucide-react";
import { setState, toast, useApp } from "../../lib/store";
import { noteCreate, noteRead, noteRename, notesPickFolder, notesSearch, noteTrash, noteWrite, type NoteHit, type NoteNode, type NotesTree } from "../../lib/tauri";
import type { ModuleDef } from "../registry";
import { renderMarkdown } from "./markdown";
import { allNotes, baseName, loadNotes, parentOf, subtree } from "./notes";

const btn =
  "h-[32px] inline-flex items-center gap-1.5 px-3 rounded-[7px] font-semibold border border-border bg-surface text-text hover:bg-surface-2 disabled:opacity-40 disabled:pointer-events-none";
const primary = `${btn} border-accent bg-accent text-white hover:bg-accent hover:brightness-110`;
const iconBtn = "w-[28px] h-[28px] rounded-[6px] grid place-items-center text-text-2 hover:bg-hover hover:text-text";

type Mode = "edit" | "preview" | "split";
const MODES: { id: Mode; label: string; icon: typeof Pencil }[] = [
  { id: "edit", label: "Édition", icon: Pencil },
  { id: "preview", label: "Aperçu", icon: Eye },
  { id: "split", label: "Côte à côte", icon: Columns2 },
];

// Gardés entre deux visites de la vue
let lastMode: Mode = "split";

async function pickFolder() {
  try {
    setState({ notesTree: await notesPickFolder() });
  } catch (e) {
    toast(`Notes : ${e}`);
  }
}

export default function NotesView({ sub }: { module: ModuleDef; sub?: string }) {
  const tree = useApp((s) => s.notesTree);
  const [ready, setReady] = useState(tree !== null);
  useEffect(() => {
    loadNotes().then(() => setReady(true));
  }, []);
  if (!ready) return null;
  if (!tree) {
    return (
      <div className="h-full grid place-items-center p-8">
        <div className="max-w-[420px] flex flex-col items-center gap-3 text-center">
          <NotebookPen size={34} className="text-text-3" />
          <h1 className="text-[20px] font-bold">Choisis le dossier de tes notes</h1>
          <p className="text-text-2">
            Des fichiers Markdown (.md) dans un dossier de ton PC. Un coffre Obsidian existant convient : les deux applications
            liront les mêmes fichiers.
          </p>
          <button className={`${primary} h-[34px] mt-2`} onClick={pickFolder}>
            <FolderOpen size={15} />
            Choisir un dossier
          </button>
        </div>
      </div>
    );
  }
  return <Vault key={sub ?? ""} tree={tree} root={sub ?? ""} />;
}

function Vault({ tree, root }: { tree: NotesTree; root: string }) {
  const open = useApp((s) => s.notesOpen);
  const setOpen = (path: string | null) => setState({ notesOpen: path });
  const [content, setContent] = useState("");
  const [dirty, setDirty] = useState(false);
  const [mode, setMode] = useState<Mode>(lastMode);
  const [title, setTitle] = useState("");
  const [dir, setDir] = useState(root);
  const [openDirs, setOpenDirs] = useState<Set<string>>(new Set());
  const [creating, setCreating] = useState<{ dir: boolean; name: string } | null>(null);
  const [search, setSearch] = useState("");
  const [hits, setHits] = useState<NoteHit[] | null>(null);
  const [confirmTrash, setConfirmTrash] = useState(false);

  // Sauvegarde automatique : la dernière frappe part 700 ms plus tard, ou tout de suite au changement de note
  const loaded = useRef<string | null>(null);
  const saved = useRef("");
  const pending = useRef<{ path: string; content: string } | null>(null);
  const timer = useRef<number>(undefined);

  const flush = async () => {
    clearTimeout(timer.current);
    const p = pending.current;
    pending.current = null;
    if (!p || p.content === saved.current) return setDirty(false);
    try {
      await noteWrite(p.path, p.content);
      saved.current = p.content;
      setDirty(false);
    } catch (e) {
      toast(`Note non enregistrée : ${e}`);
    }
  };
  useEffect(() => () => void flush(), []);

  const reveal = (path: string) =>
    setOpenDirs((s) => {
      const next = new Set(s);
      for (let d = parentOf(path); d; d = parentOf(d)) next.add(d);
      return next;
    });

  const openNote = async (path: string | null) => {
    await flush();
    loaded.current = null;
    setOpen(path);
    setConfirmTrash(false);
  };

  useEffect(() => {
    if (!open) return;
    let live = true;
    setTitle(baseName(open));
    reveal(open); // aussi quand la note vient de la recherche Ctrl+K
    setDir(parentOf(open));
    noteRead(open)
      .then((c) => {
        if (!live) return;
        saved.current = c;
        loaded.current = open;
        setContent(c);
        setDirty(false);
      })
      .catch(() => {
        if (live) openNote(null); // note supprimée ou renommée hors de Ruche
      });
    return () => {
      live = false;
    };
  }, [open]);

  const edit = (v: string) => {
    setContent(v);
    if (!loaded.current) return;
    pending.current = { path: loaded.current, content: v };
    setDirty(true);
    clearTimeout(timer.current);
    timer.current = window.setTimeout(flush, 700);
  };

  useEffect(() => {
    const text = search.trim();
    if (text.length < 2) return setHits(null);
    const t = setTimeout(() => notesSearch(text).then(setHits, (e) => toast(`Recherche : ${e}`)), 250);
    return () => clearTimeout(t);
  }, [search]);

  const create = async () => {
    if (!creating?.name.trim()) return setCreating(null);
    try {
      const path = await noteCreate(dir, creating.name, creating.dir);
      setCreating(null);
      await loadNotes();
      if (creating.dir) {
        setOpenDirs((s) => new Set(s).add(path));
        setDir(path);
        reveal(path);
      } else openNote(path);
    } catch (e) {
      toast(`${e}`);
    }
  };

  const rename = async () => {
    if (!open || !title.trim() || title.trim() === baseName(open)) return setTitle(open ? baseName(open) : "");
    try {
      await flush();
      const path = await noteRename(open, title);
      await loadNotes();
      loaded.current = null;
      setOpen(path);
    } catch (e) {
      toast(`${e}`);
      setTitle(baseName(open));
    }
  };

  const trash = async () => {
    if (!open) return;
    if (!confirmTrash) return setConfirmTrash(true);
    try {
      pending.current = null;
      await noteTrash(open);
      toast("Note déplacée dans la corbeille du dossier (.trash)");
      await openNote(null);
      loadNotes();
    } catch (e) {
      toast(`${e}`);
    }
  };

  /** [[Note]] : ouvre la note de ce nom, ou la crée à côté de la note courante (comme Obsidian). */
  const follow = async (link: string) => {
    const name = link.split("#")[0].trim().toLowerCase();
    if (!name) return;
    const found = allNotes(tree.tree).find((n) => n.name.toLowerCase() === name || n.path.toLowerCase() === `${name}.md`);
    if (found) return openNote(found.path);
    try {
      const path = await noteCreate(open ? parentOf(open) : root, link.split("#")[0].trim(), false);
      await loadNotes();
      openNote(path);
    } catch (e) {
      toast(`${e}`);
    }
  };

  const onPreviewClick = (e: React.MouseEvent) => {
    const a = (e.target as HTMLElement).closest("a");
    if (a?.dataset.href) openUrl(a.dataset.href).catch(() => toast("Impossible d'ouvrir le navigateur"));
    else if (a?.dataset.note) follow(a.dataset.note);
  };

  const items = (nodes: NoteNode[], depth: number): ReactNode =>
    nodes.map((n) => {
      const isOpen = openDirs.has(n.path);
      const active = n.dir ? !open && dir === n.path : open === n.path;
      return (
        <div key={n.path}>
          <button
            onClick={() => {
              if (!n.dir) return openNote(n.path);
              setDir(n.path);
              setOpenDirs((s) => {
                const next = new Set(s);
                if (isOpen) next.delete(n.path);
                else next.add(n.path);
                return next;
              });
            }}
            style={{ paddingLeft: 8 + depth * 14 }}
            className={`w-full h-[30px] flex items-center gap-1.5 pr-2 rounded-[6px] text-left ${
              active ? "bg-surface-2 text-text" : dir === n.path && n.dir ? "text-text" : "text-text-2 hover:bg-hover hover:text-text"
            }`}
          >
            {n.dir ? (
              <ChevronRight size={14} className={`flex-none text-text-3 transition-transform ${isOpen ? "rotate-90" : ""}`} />
            ) : (
              <FileText size={14} className="flex-none text-text-3" />
            )}
            <span className="truncate">{n.name}</span>
          </button>
          {n.dir && isOpen && items(n.children, depth + 1)}
        </div>
      );
    });

  const nodes = subtree(tree.tree, root);
  const html = mode !== "edit" && loaded.current === open ? renderMarkdown(content) : "";
  const vaultName = (root ? root.split("/").pop() : tree.folder.split(/[\\/]/).pop()) || "Notes";

  return (
    <div className="h-full flex">
      {/* Arborescence */}
      <div className="w-[260px] flex-none flex flex-col border-r border-border">
        <div className="h-[46px] flex-none flex items-center gap-0.5 pl-4 pr-2 border-b border-border">
          <span className="flex-1 font-semibold truncate" title={tree.folder}>
            {vaultName}
          </span>
          <button className={iconBtn} title="Nouvelle note" onClick={() => setCreating({ dir: false, name: "" })}>
            <FilePlus size={15} />
          </button>
          <button className={iconBtn} title="Nouveau dossier" onClick={() => setCreating({ dir: true, name: "" })}>
            <FolderPlus size={15} />
          </button>
          <button className={iconBtn} title="Actualiser" onClick={loadNotes}>
            <RefreshCw size={14} />
          </button>
          <button className={iconBtn} title={`Changer de dossier (${tree.folder})`} onClick={pickFolder}>
            <FolderOpen size={15} />
          </button>
        </div>
        <div className="p-2 flex flex-col gap-2">
          <label className="h-[32px] flex items-center gap-2 px-2.5 rounded-[7px] border border-border bg-surface text-text-3 focus-within:border-border-strong">
            <Search size={14} className="flex-none" />
            <input
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Rechercher dans les notes"
              className="flex-1 min-w-0 bg-transparent outline-none text-text placeholder:text-text-3"
            />
            {search && (
              <button className="text-text-3 hover:text-text" onClick={() => setSearch("")}>
                <X size={14} />
              </button>
            )}
          </label>
          {creating && (
            <div className="flex flex-col gap-1">
              <span className="text-[12px] text-text-3 truncate">
                {creating.dir ? "Nouveau dossier" : "Nouvelle note"} dans {dir || vaultName}
              </span>
              <input
                autoFocus
                value={creating.name}
                onChange={(e) => setCreating({ ...creating, name: e.target.value })}
                onKeyDown={(e) => {
                  if (e.key === "Enter") create();
                  if (e.key === "Escape") setCreating(null);
                }}
                onBlur={() => !creating.name.trim() && setCreating(null)}
                placeholder={creating.dir ? "Nom du dossier" : "Titre de la note"}
                className="h-[30px] px-2.5 rounded-[7px] border border-accent bg-bg text-text outline-none"
              />
            </div>
          )}
        </div>
        <div className="flex-1 min-h-0 overflow-y-auto px-2 pb-3">
          {hits ? (
            hits.length ? (
              hits.map((h, i) => (
                <button
                  key={i}
                  onClick={() => openNote(h.path)}
                  className={`w-full flex flex-col items-start px-2 py-1.5 rounded-[6px] text-left hover:bg-hover ${open === h.path ? "bg-surface-2" : ""}`}
                >
                  <span className="w-full truncate font-medium">{h.name}</span>
                  {h.line > 0 && <span className="w-full truncate text-[12.5px] text-text-3">{h.text}</span>}
                </button>
              ))
            ) : (
              <p className="px-2 text-text-3">Aucun résultat.</p>
            )
          ) : nodes.length ? (
            items(nodes, 0)
          ) : (
            <p className="px-2 text-text-3">Dossier vide. Crée une première note avec le bouton +.</p>
          )}
        </div>
      </div>

      {/* Note */}
      {open ? (
        <div className="flex-1 min-w-0 flex flex-col">
          <div className="h-[46px] flex-none flex items-center gap-2 px-4 border-b border-border">
            <input
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              onBlur={rename}
              onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
              title="Renommer la note"
              className="flex-1 min-w-0 h-[30px] px-2 -ml-2 rounded-[6px] bg-transparent font-semibold text-[15px] outline-none hover:bg-hover focus:bg-surface"
            />
            <span className="text-[12px] text-text-3 whitespace-nowrap">{dirty ? "Modifications…" : "Enregistré"}</span>
            <div className="flex rounded-[7px] border border-border overflow-hidden">
              {MODES.map((m) => (
                <button
                  key={m.id}
                  title={m.label}
                  onClick={() => {
                    lastMode = m.id;
                    setMode(m.id);
                  }}
                  className={`h-[30px] w-[34px] grid place-items-center ${mode === m.id ? "bg-surface-2 text-text" : "text-text-2 hover:bg-hover"}`}
                >
                  <m.icon size={15} />
                </button>
              ))}
            </div>
            <button
              className={confirmTrash ? `${btn} h-[30px] border-red text-red` : iconBtn}
              title="Mettre à la corbeille"
              onClick={trash}
              onBlur={() => setConfirmTrash(false)}
            >
              <Trash2 size={15} />
              {confirmTrash && "Confirmer"}
            </button>
          </div>
          <div className={`flex-1 min-h-0 grid ${mode === "split" ? "grid-cols-2" : "grid-cols-1"}`}>
            {mode !== "preview" && (
              <textarea
                value={content}
                onChange={(e) => edit(e.target.value)}
                onKeyDown={(e) => {
                  if (e.ctrlKey && e.key === "s") {
                    e.preventDefault();
                    flush();
                  }
                }}
                disabled={loaded.current !== open}
                spellCheck
                lang="fr"
                className={`h-full resize-none bg-transparent outline-none px-7 py-6 text-[14.5px] leading-[1.7] text-text ${
                  mode === "split" ? "border-r border-border" : ""
                }`}
              />
            )}
            {mode !== "edit" && (
              <div className="h-full overflow-y-auto px-7 py-6">
                <div className="md max-w-[760px]" onClick={onPreviewClick} dangerouslySetInnerHTML={{ __html: html }} />
              </div>
            )}
          </div>
        </div>
      ) : (
        <div className="flex-1 grid place-items-center text-text-3">
          <div className="flex flex-col items-center gap-2">
            <Folder size={28} />
            Choisis une note, ou crée-en une.
          </div>
        </div>
      )}
    </div>
  );
}
