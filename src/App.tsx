import { notify } from "./modules/notifications/bus";
import { updateCheck } from "./lib/tauri";
import { Suspense, useEffect } from "react";
import Sidebar from "./components/Sidebar";
import TitleBar from "./components/TitleBar";
import { cycleProfile, useApp } from "./lib/store";
import { enabledModules } from "./modules/registry";
import { listenRustNotifications } from "./modules/notifications/bus";
import { useAppearance } from "./lib/appearance";
import StatsPanel from "./components/StatsPanel";
import NotificationPanel from "./modules/notifications/NotificationPanel";
import { listenWebStates } from "./modules/webspaces/targets";
import { listenServices } from "./modules/services/services";
import { listenTunnels } from "./modules/services/tunnels";
import { listenPhpErrors } from "./modules/projects/errors";
import { listenDevMail } from "./modules/services/devmail";
import { remindOffers } from "./modules/tools/offers";
import NodePrompt, { LaunchCheck } from "./modules/projects/NodePrompt";
import SpaceDialog from "./modules/webspaces/SpaceDialog";
import DropDialog from "./components/DropDialog";
import QuitDialog from "./components/QuitDialog";
import LockScreen from "./components/LockScreen";
import Welcome from "./components/Welcome";
import WhatsNew from "./components/WhatsNew";
import ErrorBoundary from "./components/ErrorBoundary";
import { isLocked } from "./lib/features";

export default function App() {
  const s = useApp((s) => s);
  useAppearance();

  useEffect(() => {
    // Ctrl+Maj+P : profil suivant (§6.15)
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === "p") {
        e.preventDefault();
        cycleProfile();
      }
    };
    window.addEventListener("keydown", onKey);
    const unlisten = [listenRustNotifications(), listenWebStates(), ...listenServices(), listenTunnels(), listenPhpErrors(), listenDevMail()];
    remindOffers();
    if (!import.meta.env.DEV)
      setTimeout(() => {
        updateCheck().then((u) => u && notify({ module: "settings", title: `Ruche ${u.version} est disponible`, body: "Paramètres > Système pour l'installer.", action: { module: "settings" } }), () => {});
      }, 15_000);
    return () => {
      window.removeEventListener("keydown", onKey);
      unlisten.forEach((u) => u.then((f) => f()));
    };
  }, []);

  // Module désactivé ou inconnu : retour à l'accueil
  const mods = enabledModules(s);
  const module = mods.find((m) => m.id === s.view.module) ?? mods[0];
  const View = module.view;

  return (
    <div className="flex h-full">
      <Sidebar />
      <main className="flex-1 flex flex-col min-w-0">
        <TitleBar />
        <div className={`flex-1 min-h-0 ${module.fullBleed ? "" : "overflow-y-auto px-[var(--page-x)] pt-[var(--page-y)] pb-10"}`}>
          {/* Nouvelle clé à chaque vue : l'animation d'entrée rejoue */}
          <div key={`${module.id}/${s.view.sub ?? ""}`} className={`${module.fullBleed || module.fit ? "h-full" : "min-h-full"} ${module.fullBleed ? "anim-fade" : "anim-view"}`}>
            {isLocked(s, module.id) ? (
              <LockScreen name={module.name} />
            ) : (
              <ErrorBoundary>
                <Suspense fallback={null}>
                  <View module={module} sub={s.view.sub} />
                </Suspense>
              </ErrorBoundary>
            )}
          </div>
        </div>
      </main>

      {s.notificationPanel && <NotificationPanel />}
      {s.statsPanel && <StatsPanel />}
      <NodePrompt />
      <LaunchCheck />
      <SpaceDialog />
      <DropDialog />
      <QuitDialog />
      <Welcome />
      <WhatsNew />

      {s.toast && (
        <div key={s.toast} className="anim-toast fixed z-50 bottom-6 left-1/2 -translate-x-1/2 px-4 py-2.5 bg-surface-2 border border-border rounded-[8px] text-text">
          {s.toast}
        </div>
      )}
    </div>
  );
}
