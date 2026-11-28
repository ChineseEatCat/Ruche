// Test de fumée : chaque page de module s'affiche sans planter (imports circulaires, erreur au premier rendu).
// Tauri est simulé (src/test/tauri-mock.ts) : les effets ne tournent pas, seul le premier affichage est vérifié.
// Lancer : npm test.
import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { createElement } from "react";
import { prerenderToNodeStream } from "react-dom/static";
import { createServer } from "vite";

const mock = fileURLToPath(new URL("./test/tauri-mock.ts", import.meta.url));

test("chaque page s'affiche", async () => {
  // Assez de navigateur pour les modules qui lisent window / document au chargement
  Object.assign(globalThis, { window: globalThis, localStorage: { getItem: () => null, setItem() {}, removeItem() {} } });
  const vite = await createServer({
    configFile: false,
    logLevel: "error",
    server: { middlewareMode: true, hmr: false, ws: false },
    appType: "custom",
    resolve: { alias: [{ find: /^@tauri-apps\/.*/, replacement: mock }] },
  });
  try {
    const { modules } = await vite.ssrLoadModule("/src/modules/registry.ts");
    const failed: string[] = [];
    for (const m of modules) {
      const errors: unknown[] = [];
      try {
        const { prelude } = await prerenderToNodeStream(createElement(m.view, { module: m }), { onError: (e: unknown) => void errors.push(e) });
        for await (const _ of prelude);
      } catch (e) {
        errors.push(e);
      }
      if (errors.length) failed.push(`${m.id} : ${(errors[0] as Error)?.stack ?? errors[0]}`);
    }
    assert.deepEqual(failed, []);
  } finally {
    await vite.close();
  }
});
