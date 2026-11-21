import { listen } from "@tauri-apps/api/event";
import { getState, setState, toast } from "../../lib/store";
import { devmailList, devmailStart, type MailSummary } from "../../lib/tauri";
import { notify } from "../notifications/bus";

export const loadDevMails = () => devmailList().then((devMails) => setState({ devMails }), () => {});

/** Démarre le serveur au lancement de Ruche s'il était actif, et prévient à chaque mail reçu. */
export function listenDevMail() {
  if (getState().devMail) devmailStart().catch((e) => toast(`Boîte mail de dev : ${e}`));
  return listen<MailSummary>("devmail", ({ payload: m }) => {
    setState((s) => ({ devMails: s.devMails ? [m, ...s.devMails] : s.devMails }));
    notify({ module: "tools", title: `Mail de dev : ${m.subject}`, body: `De ${m.from} à ${m.to}`, action: { module: "tools", sub: "mail" } });
  });
}
