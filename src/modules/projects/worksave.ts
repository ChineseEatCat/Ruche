import { getState } from "../../lib/store";
import { workBackup } from "../../lib/tauri";

/** Sauvegarde du travail pas encore poussé sur OneDrive : 5 min après le démarrage, puis toutes les heures. */
export function watchWorkBackup() {
  const run = () => getState().workBackup && workBackup().catch(() => {}); // OneDrive absent : rien
  setTimeout(run, 5 * 60_000);
  setInterval(run, 3_600_000);
}
