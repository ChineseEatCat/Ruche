// Garde-fou du rendu des notes : il s'affiche dans la webview principale, qui a accès aux commandes Tauri.
// Lancer : npm test (node --test, aucune dépendance).
import assert from "node:assert/strict";
import { test } from "node:test";
import { renderMarkdown } from "./markdown.ts";

const ALLOWED = new Set(["h1", "h2", "h3", "h4", "h5", "h6", "p", "br", "hr", "strong", "em", "del", "mark", "code", "pre", "blockquote", "ul", "ol", "li", "input", "table", "thead", "tbody", "tr", "th", "td", "a"]);

test("aucune balise, attribut ou lien dangereux ne passe", () => {
  const html = renderMarkdown(
    [
      "<script>alert(1)</script>",
      '<img src=x onerror="alert(1)">',
      "[clic](javascript:alert(1))",
      '[[a" onclick="alert(1)]]',
      '**[x](https://a.fr/" onmouseover="alert(1))**',
      "| <b onclick=x> |\n|---|\n| `<svg onload=x>` |",
      "- [ ] <iframe src=x>",
      "> <a href=javascript:x>",
    ].join("\n\n"),
  );
  for (const [, tag] of html.matchAll(/<(\w+)/g)) assert.ok(ALLOWED.has(tag), `balise <${tag}>`);
  // Attributs réels (hors texte échappé) : seulement data-href http(s), data-note, et ceux des cases à cocher
  for (const [attr] of html.matchAll(/\s[\w-]+="[^"]*"/g)) assert.match(attr, /^\s(data-href="https?:\/\/|data-note="|style="margin-left|class="task"|type="checkbox")/, attr);
  assert.doesNotMatch(html, /\son\w+="/i);
});

test("rendu courant conservé", () => {
  assert.equal(renderMarkdown("# Titre"), "<h1>Titre</h1>");
  assert.equal(renderMarkdown("[doc](https://a.fr)"), '<p><a data-href="https://a.fr">doc</a></p>');
  assert.equal(renderMarkdown("[[Cours]]"), '<p><a data-note="Cours">Cours</a></p>');
});
