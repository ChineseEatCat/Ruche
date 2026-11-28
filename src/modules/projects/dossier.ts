import { projectContributors, type Project, type ProjectInfo } from "../../lib/tauri";
import { renderMarkdown } from "../notes/markdown";
import { KIND_LABELS } from "./projects";

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
const date = (unix: number) => new Date(unix * 1000).toLocaleDateString("fr-FR", { day: "numeric", month: "long", year: "numeric" });

const STYLE = `@page { size: A4; margin: 18mm 16mm 20mm }
body { font: 11pt/1.55 "Segoe UI", Inter, sans-serif; color: #1c1c1f }
.cover { height: 240mm; display: flex; flex-direction: column; justify-content: center; page-break-after: always }
.cover h1 { font-size: 34pt; margin: 0 0 6mm; letter-spacing: -.02em }
.cover p { margin: 1.5mm 0; color: #55555c; font-size: 13pt }
h2 { font-size: 17pt; margin: 10mm 0 4mm; padding-bottom: 2mm; border-bottom: 2px solid #7c6cff }
h3, h4 { margin: 6mm 0 2mm }
table { border-collapse: collapse; width: 100%; margin: 3mm 0 }
th, td { text-align: left; padding: 1.8mm 2.5mm; border-bottom: 1px solid #ddd; vertical-align: top }
th { color: #55555c; font-weight: 600 }
code { font-family: Consolas, monospace; font-size: 9.5pt; background: #f2f2f4; padding: 0 1mm; border-radius: 3px }
pre { background: #f2f2f4; padding: 3mm; border-radius: 4px; white-space: pre-wrap; font-size: 9pt }
pre code { background: none; padding: 0 }
.md h1 { font-size: 15pt } .md h2 { font-size: 13pt; border: 0; margin-top: 6mm }
.captures { page-break-before: always }
figure { margin: 0 0 8mm; page-break-inside: avoid; text-align: center }
figure img { max-width: 100%; max-height: 225mm; border: 1px solid #ddd }
figure.phone img { max-width: 45% }
figcaption { font-size: 9pt; color: #6b6b73; margin-top: 1.5mm }`;

/** Dossier écrit du projet en HTML imprimable : page de garde, README, informations techniques, part de chacun ;
 * `<!--captures-->` est remplacé côté Rust par les images de `docs/captures`. */
export async function dossierHtml(p: Project, info: ProjectInfo | null, author: string): Promise<string> {
  const people = info?.git ? await projectContributors(p.id, null).catch(() => []) : [];
  const total = people.reduce((n, c) => n + c.added + c.removed, 0);
  const authors = people.length ? people.map((c) => c.name).join(", ") : author;
  const git = info?.git;
  const rows: [string, string | null | undefined][] = [
    ["Type", KIND_LABELS[info?.kind ?? p.kind] ?? p.kind],
    ["Adresse locale", p.localUrl],
    ["Dépôt Git", git?.remote],
    ["Branche", git?.branch],
    ["Dernier commit", git?.lastCommit && `${git.lastCommit.subject} (${git.lastCommit.author}, ${date(git.lastCommit.time)})`],
  ];
  const tech = rows
    .filter(([, v]) => v)
    .map(([k, v]) => `<tr><th>${k}</th><td>${esc(v!)}</td></tr>`)
    .join("");
  const team =
    people.length > 1
      ? `<h2>Répartition du travail</h2><table><tr><th>Auteur</th><th>Commits</th><th>Lignes + / −</th><th>Fichiers</th><th>Part</th></tr>${people
          .map((c) => `<tr><td>${esc(c.name)}</td><td>${c.commits}</td><td>+${c.added} / −${c.removed}</td><td>${c.files}</td><td>${total ? Math.round(((c.added + c.removed) / total) * 100) : 0} %</td></tr>`)
          .join("")}</table>`
      : "";
  return `<!doctype html><html lang="fr"><head><meta charset="utf-8"><title>${esc(p.name)}</title><style>${STYLE}</style></head><body>
<div class="cover"><h1>${esc(p.name)}</h1><p>${esc(authors)}</p><p>${date(Date.now() / 1000)}</p></div>
${info?.readme ? `<h2>Présentation</h2><div class="md">${renderMarkdown(info.readme)}</div>` : ""}
${tech ? `<h2>Informations techniques</h2><table>${tech}</table>` : ""}
${team}
<!--captures-->
</body></html>`;
}
