import { getState, setState, toast } from "./store";
import { refreshGithub } from "../modules/github/github";
import { loadAgenda } from "../modules/agenda/agenda";

/**
 * Mode hors ligne : `navigator.onLine` (carte réseau) + une vérification toutes les 30 s, car un Wi-Fi
 * connecté peut ne pas avoir Internet. Adresse de test de Windows (celle qu'il interroge déjà lui-même).
 */
const PROBE = "https://www.msftconnecttest.com/connecttest.txt";

async function reachable() {
  if (!navigator.onLine) return false;
  try {
    await fetch(PROBE, { mode: "no-cors", cache: "no-store", signal: AbortSignal.timeout(5000) });
    return true;
  } catch {
    return false;
  }
}

async function check() {
  const online = await reachable();
  if (online === getState().online) return;
  setState({ online });
  if (online) {
    toast("Connexion rétablie");
    // Ce qui a été mis en pause reprend tout de suite
    refreshGithub();
    loadAgenda(true);
  } else toast("Hors ligne : GitHub, l'agenda et les pages web sont en pause");
}

export function watchNetwork() {
  window.addEventListener("online", check);
  window.addEventListener("offline", check);
  check();
  setInterval(check, 30_000);
}
