// Disposition du schéma relationnel. Lancer : npm test.
import assert from "node:assert/strict";
import { test } from "node:test";
import { BOX_W, layout, levels } from "./schema.ts";

const table = (name: string, n = 2) => ({ name, columns: Array.from({ length: n }, (_, i) => ({ name: `c${i}`, kind: "int", pk: i === 0 })) });
const link = (from: string, to: string) => ({ from, fromCol: `${to}_id`, to, toCol: "id" });

test("parents à gauche, cycles et auto-références sans boucle infinie", () => {
  const r = {
    tables: [table("client"), table("commande"), table("ligne"), table("categorie"), table("seule")],
    links: [link("commande", "client"), link("ligne", "commande"), link("ligne", "client"), link("categorie", "categorie")],
  };
  const lv = levels(r);
  assert.deepEqual([lv.get("client"), lv.get("commande"), lv.get("ligne"), lv.get("categorie")], [0, 1, 2, 0]);
  const { boxes, width } = layout(r);
  assert.ok(boxes.get("client")!.x < boxes.get("commande")!.x);
  // Table sans lien : colonne à part, après la plus profonde
  assert.ok(boxes.get("seule")!.x > boxes.get("ligne")!.x);
  assert.equal(width, boxes.get("seule")!.x + BOX_W);
  // Deux tables de même niveau : l'une sous l'autre
  assert.ok(boxes.get("categorie")!.y > boxes.get("client")!.y);

  const cycle = levels({ tables: [table("a"), table("b")], links: [link("a", "b"), link("b", "a")] });
  assert.equal(cycle.size, 2);
});
