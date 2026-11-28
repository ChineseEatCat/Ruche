import { getState, isModuleEnabled } from "../../lib/store";
import { dockerDied } from "../../lib/tauri";
import { notify } from "../notifications/bus";

/** Conteneur arrêté de façon inattendue (§6.16) : vérifié toutes les 15 s si le module Docker est actif. */
export function watchDocker() {
  let since = 0;
  let busy = false;
  setInterval(async () => {
    if (busy) return; // moteur figé : pas de nouvelle demande tant que la précédente attend
    if (!isModuleEnabled(getState(), "docker")) return void (since = 0);
    busy = true;
    try {
      const [died, until] = await dockerDied(since || Math.floor(Date.now() / 1000));
      for (const d of died) {
        notify({
          module: "docker",
          title: `Conteneur ${d.name} arrêté`,
          body: `Code de sortie ${d.exitCode}${d.exitCode === "137" ? " (mémoire épuisée ou arrêt forcé)" : ""}`,
          level: "error",
          action: { module: "docker" },
        });
      }
      since = until;
    } catch {
      since = 0; // Docker Desktop fermé : on repart de maintenant à son retour
    } finally {
      busy = false;
    }
  }, 15_000);
}
