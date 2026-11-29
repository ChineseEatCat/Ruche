// Outils texte : comparaison, JSON vers YAML, JSON et CSV. Lancer : npm test.
import assert from "node:assert/strict";
import { test } from "node:test";
import { diffLines, fromCsv, guessSep, toCsv, toYaml } from "./text.ts";

test("compare deux textes ligne à ligne", () => {
  const d = diffLines("a\nb\nc\nd", "a\nB\nc\nd\ne")!;
  assert.deepEqual(
    d.map((l) => l.kind + l.text),
    [" a", "+B", "-b", " c", " d", "+e"],
  );
  assert.equal(d.find((l) => l.text === "e")?.b, 5);
  assert.ok(diffLines("x", "x")!.every((l) => l.kind === " "));
});

test("écrit du YAML", () => {
  const y = toYaml({ name: "Ruche", version: "1.0", tags: ["a", { k: 1, l: [] }], empty: {}, n: null, yes: "yes", s: "a: b" });
  assert.equal(y, 'name: Ruche\nversion: "1.0"\ntags:\n  - a\n  - k: 1\n    l: []\nempty: {}\n"n": null\n"yes": "yes"\ns: "a: b"\n');
  assert.equal(toYaml([[1, 2]]), "- - 1\n  - 2\n");
});

test("convertit JSON et CSV dans les deux sens", () => {
  const csv = toCsv([{ id: 1, nom: "Dupont; Jean" }, { id: 2, ville: 'Le "Mans"' }], ";");
  assert.equal(csv, 'id;nom;ville\r\n1;"Dupont; Jean";\r\n2;;"Le ""Mans"""\r\n');
  assert.equal(guessSep(csv), ";");
  assert.deepEqual(fromCsv(csv, ";"), [
    { id: 1, nom: "Dupont; Jean", ville: "" },
    { id: 2, nom: "", ville: 'Le "Mans"' },
  ]);
  assert.deepEqual(fromCsv('a,b\n"x\ny",007\n', ","), [{ a: "x\ny", b: "007" }]);
});
