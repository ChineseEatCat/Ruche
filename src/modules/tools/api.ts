// Testeur d'API : ce qui est enregistré (historique, collections) ne garde aucun secret (§9).
import type { ApiRequest } from "../../lib/store";

/** En-tête dont la valeur ne doit jamais aller dans store.json. */
export const sensitiveHeader = (name: string) => /authorization|cookie|token|secret|password|api[-_]?key|auth/i.test(name);

/** Copie enregistrable : valeurs des en-têtes sensibles vidées, identifiants retirés de l'adresse (`user:mdp@`). */
export const scrub = (r: ApiRequest): ApiRequest => ({
  ...r,
  url: r.url.replace(/^(https?:\/\/)[^/@\s]*@/i, "$1"),
  headers: r.headers.map(([k, v]) => [k, sensitiveHeader(k) ? "" : v]),
});
