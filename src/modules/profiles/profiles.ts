// Profils (§6.15) : création, modification, suppression. À la suppression, comptes, espaces, catégories,
// projets et connexions restent (dans un autre profil) ; favoris, accueil et modules du profil sont retirés.
import { getState, setState, switchProfile, type Data, type Profile } from "../../lib/store";
import { profileForget } from "../../lib/tauri";
import { loadProjects } from "../projects/projects";
import { loadDatabases } from "../databases/databases";
import { COLORS } from "../webspaces/SpaceDialog";

/** Retire `id` des profils d'un élément ; un élément qui n'était que dans ce profil passe dans `fallback`. */
export const forget = (ids: string[], id: string, fallback: string) => {
  const rest = ids.filter((x) => x !== id);
  return rest.length ? rest : [fallback];
};

/** Nouveau profil, vide (modules tous actifs, accueil par défaut), et l'active. */
export function addProfile() {
  const s = getState();
  const p: Profile = { id: "p" + crypto.randomUUID().replace(/-/g, "").slice(0, 10), name: "Nouveau profil", icon: "user", color: COLORS[s.profiles.length % COLORS.length] };
  setState({ profiles: [...s.profiles, p] });
  switchProfile(p.id);
}

export const updateProfile = (id: string, patch: Partial<Omit<Profile, "id">>) =>
  setState((s) => ({ profiles: s.profiles.map((p) => (p.id === id ? { ...p, ...patch } : p)) }));

/** Profil qui récupère ce qui n'était que dans `id` : le profil actif, ou le premier autre. */
export function fallbackOf(s: Data, id: string) {
  return s.activeProfile !== id ? s.activeProfile : s.profiles.find((p) => p.id !== id)!.id;
}

export async function removeProfile(id: string) {
  const s = getState();
  if (s.profiles.length < 2) return;
  const fallback = fallbackOf(s, id);
  // Projets et connexions : fichiers tenus par Rust
  await profileForget(id, fallback);
  if (s.activeProfile === id) switchProfile(fallback);
  const drop = <T>(m: Record<string, T>) => Object.fromEntries(Object.entries(m).filter(([k]) => k !== id));
  const fix = <T extends { profileIds: string[] }>(list: T[]) => list.map((x) => (x.profileIds.includes(id) ? { ...x, profileIds: forget(x.profileIds, id, fallback) } : x));
  setState((st) => ({
    profiles: st.profiles.filter((p) => p.id !== id),
    mailAccounts: fix(st.mailAccounts),
    chatServices: fix(st.chatServices),
    drives: fix(st.drives),
    webSpaces: fix(st.webSpaces),
    categories: fix(st.categories),
    favoriteApps: drop(st.favoriteApps),
    homeLayouts: drop(st.homeLayouts),
    modules: drop(st.modules),
  }));
  await Promise.all([loadProjects(), loadDatabases()]);
}
