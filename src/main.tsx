import React from "react";
import ReactDOM from "react-dom/client";
import "@fontsource/inter/400.css";
import "@fontsource/inter/500.css";
import "@fontsource/inter/600.css";
import "@fontsource/inter/700.css";
import "./styles/index.css";
import App from "./App";
import ErrorBoundary, { reportError } from "./components/ErrorBoundary";
import { getState, initStore } from "./lib/store";
import { syncPull, watchSync } from "./lib/sync";
import { notify } from "./modules/notifications/bus";
import { loadApps, syncTrayFavorites } from "./modules/apps/apps";
import { loadServices } from "./modules/services/services";
import { loadProjects } from "./modules/projects/projects";
import { loadDatabases, watchDbStatus } from "./modules/databases/databases";
import { loadNotes } from "./modules/notes/notes";
import { listenTerminals } from "./modules/terminal/terminals";
import { watchGithub } from "./modules/github/github";
import { watchDocker } from "./modules/docker/docker";
import { watchAgenda } from "./modules/agenda/agenda";
import { watchWebviews } from "./modules/webspaces/WebView";
import { watchNetwork } from "./lib/network";
import { watchLock } from "./lib/features";

// Dev : window.notify({ module: "mail", source: "outlook-ecole", title: "Test" }) pour tester les badges
if (import.meta.env.DEV) Object.assign(window, { notify });

// Erreurs hors affichage (code d'un événement, promesse rejetée sans .catch) : notées dans le journal
addEventListener("error", (e) => reportError(String(e.error?.stack ?? e.message)));
addEventListener("unhandledrejection", (e) => reportError(`Promesse rejetée : ${e.reason?.stack ?? e.reason}`));

// Charge store.json avant le premier rendu (évite un flash du profil par défaut)
initStore()
  .catch((e) => console.error("store.json illisible, valeurs par défaut utilisées", e))
  // Synchronisation entre PC : fusion avant que les modules lisent leur configuration
  .then(() => getState().sync && syncPull().catch((e) => reportError(`Synchronisation : ${e}`)))
  .finally(() => {
    watchSync();
    loadApps(); // apps.json (premier lancement : scan du menu Démarrer), sans bloquer l'affichage
    syncTrayFavorites();
    loadServices();
    loadProjects();
    loadDatabases();
    watchDbStatus();
    loadNotes();
    listenTerminals();
    watchGithub();
    watchDocker();
    watchAgenda();
    watchWebviews();
    watchNetwork();
watchLock();
    ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
      <React.StrictMode>
        <ErrorBoundary retry={() => location.reload()}>
          <App />
        </ErrorBoundary>
      </React.StrictMode>,
    );
  });
