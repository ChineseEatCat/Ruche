import { invoke } from "@tauri-apps/api/core";
import { getState, setState } from "../../lib/store";
import { notify } from "../notifications/bus";
import type { Project } from "../../lib/tauri";

export interface GhStatus {
  clientId: string | null;
  login: string | null;
}
export interface GhRepo {
  /** `owner/repo`. */
  name: string;
  description: string;
  private: boolean;
  fork: boolean;
  archived: boolean;
  owner: string;
  language: string;
  topics: string[];
  homepage: string;
  stars: number;
  forks: number;
  /** Issues et pull requests ouvertes. */
  issues: number;
  branch: string;
  updated: string;
  url: string;
}
export interface GhRepoDetail {
  commits: { sha: string; message: string; author: string; date: string; url: string }[];
  languages: [string, number][];
  pulls: number;
}
export interface GhItem {
  number: number;
  title: string;
  repo: string;
  author: string;
  comments: number;
  draft: boolean;
  updated: string;
  url: string;
}
export interface GhNotif {
  id: string;
  title: string;
  kind: string;
  reason: string;
  repo: string;
  updated: string;
  url: string;
}

export const githubStatus = () => invoke<GhStatus>("github_status");
export const githubSetClientId = (clientId: string) => invoke<void>("github_set_client_id", { clientId });
export const githubLoginStart = () => invoke<{ userCode: string; verificationUri: string; expiresIn: number }>("github_login_start");
export const githubLoginWait = () => invoke<string>("github_login_wait");
export const githubLoginCancel = () => invoke<void>("github_login_cancel");
export const githubLogout = () => invoke<void>("github_logout");
export const githubRepos = () => invoke<GhRepo[]>("github_repos");
export const githubRepoDetail = (repo: string) => invoke<GhRepoDetail>("github_repo_detail", { repo });
/** Clone le dépôt dans un dossier choisi et le relie comme projet ; null si annulé. */
export const projectClone = (profileId: string, repo: string) => invoke<Project | null>("project_clone", { profileId, repo });
/** Projets reliés à un dépôt GitHub : [`owner/repo` en minuscules, id du projet]. */
export const projectsGithub = () => invoke<[string, string][]>("projects_github");
export const githubItems = (kind: "pr" | "issue") => invoke<GhItem[]>("github_items", { kind });
export const githubNotifications = () => invoke<GhNotif[]>("github_notifications");
export const githubMarkRead = (id?: string) => invoke<void>("github_mark_read", { id: id ?? null });

export const REASONS: Record<string, string> = {
  review_requested: "Relecture demandée",
  mention: "Mention",
  team_mention: "Mention d'équipe",
  assign: "Assigné",
  author: "Auteur",
  comment: "Commentaire",
  state_change: "Changement d'état",
  ci_activity: "CI",
  subscribed: "Abonné",
  manual: "Suivi",
  security_alert: "Alerte de sécurité",
  invitation: "Invitation",
};

/** Notifications non lues : badge de la barre latérale, et les nouvelles vont dans le centre de notifications. */
export async function refreshGithub() {
  if (!getState().online) return; // hors ligne : reprise au retour de la connexion
  let list: GhNotif[];
  try {
    if (!(await githubStatus()).login) return setState((s) => ({ githubNotifs: null, liveUnread: { ...s.liveUnread, github: 0 } }));
    list = await githubNotifications();
  } catch {
    return;
  }
  const since = getState().githubSeen;
  const latest = list.reduce((m, n) => Math.max(m, Date.parse(n.updated)), since);
  // Premier passage : on ne notifie pas l'historique
  if (since) {
    for (const n of list.filter((x) => Date.parse(x.updated) > since).slice(0, 5)) {
      notify({ module: "github", title: `${n.repo} · ${REASONS[n.reason] ?? n.reason}`, body: n.title, action: { module: "github" } });
    }
  }
  setState((s) => ({ githubNotifs: list, githubSeen: latest || Date.now(), liveUnread: { ...s.liveUnread, github: list.length } }));
}

/** GitHub demande de ne pas interroger les notifications plus d'une fois par minute. */
export function watchGithub() {
  refreshGithub();
  setInterval(refreshGithub, 60_000);
}
