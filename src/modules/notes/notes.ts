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

// ---------- Markdown ----------
// Rendu maison et volontairement limité : le HTML est échappé AVANT toute transformation, donc une note ne peut
// pas injecter de balise ni de script dans la webview principale (qui, elle, a accès aux commandes Tauri).
// Les liens ne sont pas de vrais href : data-href (http/https, ouvert dans le navigateur) et data-note ([[note]]).

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

function inline(raw: string): string {
  const codes: string[] = [];
  let s = esc(raw).replace(/`([^`]+)`/g, (_, c: string) => `\u0000${codes.push(c) - 1}\u0000`);
  s = s
    .replace(/!?\[\[([^\]|]+)(?:\|([^\]]+))?\]\]/g, (_, t: string, label?: string) => `<a data-note="${t.trim()}">${label ?? t}</a>`)
    .replace(/!\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (_, label: string, url: string) => (/^https?:\/\//i.test(url) ? `<a data-href="${url}">${label}</a>` : label))
    .replace(/(^|[\s(])(https?:\/\/[^\s<)]+)/g, '$1<a data-href="$2">$2</a>')
    .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
    .replace(/__([^_]+)__/g, "<strong>$1</strong>")
    .replace(/(^|[^*])\*([^*\s][^*]*)\*/g, "$1<em>$2</em>")
    .replace(/(^|\W)_([^_\s][^_]*)_(?=\W|$)/g, "$1<em>$2</em>")
    .replace(/~~([^~]+)~~/g, "<del>$1</del>")
    .replace(/==([^=]+)==/g, "<mark>$1</mark>");
  return s.replace(/\u0000(\d+)\u0000/g, (_, i: string) => `<code>${codes[Number(i)]}</code>`);
}

const cells = (line: string) => line.trim().replace(/^\||\|$/g, "").split("|").map((c) => c.trim());

/** Markdown (sous-ensemble Obsidian courant) vers HTML sûr. */
export function renderMarkdown(src: string): string {
  const lines = src.replace(/\r\n?/g, "\n").split("\n");
  const out: string[] = [];
  let i = 0;
  // Propriétés Obsidian (frontmatter YAML) : non affichées
  if (lines[0] === "---") {
    const end = lines.indexOf("---", 1);
    if (end > 0) i = end + 1;
  }
  while (i < lines.length) {
    const line = lines[i];
    let m: RegExpMatchArray | null;
    if (!line.trim()) {
      i++;
    } else if ((m = line.match(/^\s*(```|~~~)/))) {
      const body: string[] = [];
      for (i++; i < lines.length && !lines[i].trim().startsWith(m[1]); i++) body.push(lines[i]);
      i++;
      out.push(`<pre><code>${esc(body.join("\n"))}</code></pre>`);
    } else if ((m = line.match(/^(#{1,6})\s+(.*)$/))) {
      out.push(`<h${m[1].length}>${inline(m[2])}</h${m[1].length}>`);
      i++;
    } else if (/^\s*([-*_])(\s*\1){2,}\s*$/.test(line)) {
      out.push("<hr>");
      i++;
    } else if (line.startsWith(">")) {
      const body: string[] = [];
      for (; i < lines.length && lines[i].startsWith(">"); i++) body.push(lines[i].replace(/^>\s?/, ""));
      out.push(`<blockquote>${renderMarkdown(body.join("\n"))}</blockquote>`);
    } else if (line.trim().startsWith("|") && /^\s*\|?[\s:-]+\|[\s|:-]*$/.test(lines[i + 1] ?? "")) {
      const head = cells(line);
      const rows: string[][] = [];
      for (i += 2; i < lines.length && lines[i].trim().startsWith("|"); i++) rows.push(cells(lines[i]));
      out.push(
        `<table><thead><tr>${head.map((c) => `<th>${inline(c)}</th>`).join("")}</tr></thead><tbody>${rows
          .map((r) => `<tr>${r.map((c) => `<td>${inline(c)}</td>`).join("")}</tr>`)
          .join("")}</tbody></table>`,
      );
    } else if (/^\s*([-*+]|\d+[.)])\s+/.test(line)) {
      const ordered = /^\s*\d/.test(line);
      const items: string[] = [];
      for (; i < lines.length && (m = lines[i].match(/^(\s*)([-*+]|\d+[.)])\s+(\[([ xX])\]\s+)?(.*)$/)); i++) {
        if (!m[1] && /\d/.test(m[2]) !== ordered) break; // « - » puis « 1. » : deux listes
        const indent = Math.floor(m[1].replace(/\t/g, "    ").length / 2);
        const box = m[3] ? `<input type="checkbox" disabled${m[4] !== " " ? " checked" : ""}> ` : "";
        items.push(`<li${indent ? ` style="margin-left:${indent * 1.2}em"` : ""}${box ? ' class="task"' : ""}>${box}${inline(m[5])}</li>`);
      }
      out.push(ordered ? `<ol>${items.join("")}</ol>` : `<ul>${items.join("")}</ul>`);
    } else {
      const body: string[] = [];
      for (; i < lines.length && lines[i].trim() && !/^(#{1,6}\s|>|\s*```|\s*~~~|\s*([-*+]|\d+[.)])\s)/.test(lines[i]); i++) body.push(inline(lines[i]));
      if (!body.length) body.push(inline(lines[i++]));
      out.push(`<p>${body.join("<br>")}</p>`);
    }
  }
  return out.join("\n");
}
