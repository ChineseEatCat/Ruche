// Interface avec un Tauri simulé et des données de démo, pour les captures du README :
// npx vite --config docs/demo/vite.config.ts, puis http://localhost:1430/?view=projects
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { fileURLToPath } from "node:url";

export default defineConfig({
  root: fileURLToPath(new URL("../..", import.meta.url)),
  plugins: [react(), tailwindcss()],
  resolve: { alias: [{ find: /^@tauri-apps\/.*/, replacement: fileURLToPath(new URL("./tauri-demo.ts", import.meta.url)) }] },
  server: { port: 1430, strictPort: true },
});
