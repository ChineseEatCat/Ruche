import { getState } from "../../lib/store";
import { notify } from "../notifications/bus";

/** Jours avant l'expiration d'une offre (négatif = expirée). */
export const daysLeft = (expires: string) => Math.ceil((new Date(`${expires}T00:00`).getTime() - Date.now()) / 86_400_000);

/** Au démarrage : offres obtenues qui expirent dans 15 jours au plus (une notification par jour et par offre). */
export function remindOffers() {
  const { offers, notificationHistory } = getState();
  for (const [name, o] of Object.entries(offers)) {
    if (o.status !== "obtained" || !o.expires) continue;
    const left = daysLeft(o.expires);
    if (left > 15) continue;
    const title = left < 0 ? `Offre étudiante ${name} expirée` : `Offre étudiante ${name} : plus que ${left} j`;
    if (notificationHistory.some((n) => n.title === title && Date.now() - n.time < 86_400_000)) continue;
    notify({ module: "tools", title, body: "Renouvelle-la depuis Boîte à outils > Logiciels.", action: { module: "tools" }, level: "warning" });
  }
}
