import { getState, navigate, setState, toast } from "../../lib/store";
import { noteCreate, notesTree, noteWrite, type NoteNode } from "../../lib/tauri";

export async function loadNotes() {
  try {
    setState({ notesTree: await notesTree() });
  } catch (e) {
    toast(`Notes : ${e}`);
  }
}

/** Ouvre une note depuis ailleurs (recherche) : arbre complet du dossier des notes. */
export function openNote(path: string) {
  setState({ notesOpen: path });
  navigate({ module: "notes" });
}

/** Nom de fichier ou de dossier valide pour Notes (caractères interdits par Windows remplacés). */
export const safeName = (s: string) => s.replace(/[\\/:*?"<>|]/g, "-").replace(/^[.\s]+|[.\s]+$/g, "").slice(0, 100);

/** Ouvre la note `dir/name.md`, créée au besoin avec `content` (dossiers compris). `dir` : segments déjà valides. */
export async function openOrCreateNote(dir: string, name: string, content: string) {
  const tree = getState().notesTree?.tree;
  if (!tree) {
    toast("Choisis d'abord un dossier de notes");
    return navigate({ module: "notes" });
  }
  let parent = "";
  for (const part of dir.split("/")) {
    const path = parent ? `${parent}/${part}` : part;
    // note_create ajouterait « (2) » à un dossier existant
    if (!subtree(tree, parent).some((n) => n.dir && n.path.toLowerCase() === path.toLowerCase())) await noteCreate(parent, part, true);
    parent = path;
  }
  let path = allNotes(subtree(tree, dir)).find((n) => n.path.toLowerCase() === `${dir}/${name}.md`.toLowerCase())?.path;
  if (!path) {
    path = await noteCreate(dir, name, false);
    await noteWrite(path, content);
  }
  await loadNotes();
  openNote(path);
}

/** Sous-arbre d'un dossier (`""` = racine). */
export function subtree(tree: NoteNode[], dir: string): NoteNode[] {
  if (!dir) return tree;
  for (const n of tree) {
    if (!n.dir) continue;
    if (n.path === dir) return n.children;
    if (dir.startsWith(`${n.path}/`)) return subtree(n.children, dir);
  }
  return [];
}

/** Toutes les notes, à plat (liens `[[…]]`). */
export const allNotes = (tree: NoteNode[]): NoteNode[] => tree.flatMap((n) => (n.dir ? allNotes(n.children) : [n]));

export const parentOf = (path: string) => path.slice(0, Math.max(0, path.lastIndexOf("/")));
export const baseName = (path: string) => path.slice(path.lastIndexOf("/") + 1).replace(/\.md$/i, "");
