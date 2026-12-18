// Copie Merise Studio (projet séparé) dans Ruche : version compilée dans src-tauri/mcd/dist et serveur de partage
// en un seul fichier JavaScript (src-tauri/mcd/server.mjs). Usage : npm run mcd:sync [-- <dossier de Merise Studio>]
import { execSync } from "node:child_process";
import { cpSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const app = resolve(process.argv[2] ?? "A:/Prog/Outils/WinDesign/app");
const out = resolve(import.meta.dirname, "../src-tauri/mcd");
const tmp = mkdtempSync(join(tmpdir(), "mcd-"));
const run = (cmd) => execSync(cmd, { cwd: app, stdio: "inherit" });

run("npm test");
run("npm run build");
run(`npx vite build --ssr server/index.ts --outDir "${tmp}"`);
rmSync(out, { recursive: true, force: true });
cpSync(join(app, "dist"), join(out, "dist"), { recursive: true });
cpSync(join(tmp, "index.js"), join(out, "server.mjs"));
rmSync(tmp, { recursive: true, force: true });
console.log(`Merise Studio copié dans ${out}`);
