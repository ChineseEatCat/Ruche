import type { State } from "../../lib/store";
import { webTarget } from "../webspaces/targets";
import { unreadCounts } from "./bus";

/**
 * Badges de la barre latérale et des blocs (§6.16), calculés à partir du bus :
 * notifications non lues du profil, et pour les webviews le compteur lu dans leur titre.
 * Clés : `mail` (total du module) et `mail/outlook-ecole` (un compte).
 */
export function badgeCounts(s: State): Record<string, number> {
  const counts = unreadCounts(s.notificationHistory, s.activeProfile);
  for (const [key, n] of Object.entries(s.liveUnread)) {
    const [module, id] = key.split("/");
    // Compteur du module entier, lu à la source (notifications GitHub non lues)
    if (id === undefined) {
      counts[module] = n;
      continue;
    }
    if (!webTarget(s, module, id)) continue; // compte absent du profil actif
    const prev = counts[key] ?? 0;
    counts[key] = n;
    counts[module] = (counts[module] ?? 0) - prev + n;
  }
  return counts;
}
