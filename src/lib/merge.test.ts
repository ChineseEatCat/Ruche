// Fusion de la synchronisation entre PC. Lancer : npm test.
import assert from "node:assert/strict";
import { test } from "node:test";
import { merge3 } from "./merge.ts";

test("fusion à trois", () => {
  const a = { id: "a", name: "A" };
  const b = { id: "b", name: "B" };
  const c = { id: "c", name: "C" };
  // Ajout de chaque côté, suppression d'un côté
  assert.deepEqual(merge3([a, b], [a, b, c], [b, { id: "d" }]), [b, c, { id: "d" }]);
  // Modifications de champs différents du même élément
  assert.deepEqual(merge3([a], [{ id: "a", name: "A2" }], [{ id: "a", name: "A", color: "red" }]), [{ id: "a", name: "A2", color: "red" }]);
  // Supprimé ici, modifié là-bas : gardé avec la modification
  assert.deepEqual(merge3([a], [], [{ id: "a", name: "A3" }]), [{ id: "a", name: "A3" }]);
  // Première synchronisation : union, ce PC l'emporte en cas de conflit
  assert.deepEqual(merge3(undefined, { x: 1, list: [a] }, { x: 2, y: 3, list: [b] }), { x: 1, y: 3, list: [a, b] });
  // Clé supprimée d'un côté
  assert.deepEqual(merge3({ x: 1, y: 2 }, { x: 1 }, { x: 1, y: 2 }), { x: 1 });
});
