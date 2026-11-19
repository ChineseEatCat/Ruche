import { invoke } from "@tauri-apps/api/core";
import { getState, setState, toast } from "./store";
import { refreshGithub } from "../modules/github/github";
import { loadAgenda } from "../modules/agenda/agenda";

/**
 * Mode hors ligne : état Internet de Windows (Ethernet ou Wi-Fi, comme l'icône réseau), lu côté Rust.
 * Vérifié au changement de carte réseau et toutes les 15 s, car un Wi-Fi connecté peut ne pas avoir Internet.
 */
const reachable = () => invoke<boolean>("network_online").catch(() => true);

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
  setInterval(check, 15_000);
}
