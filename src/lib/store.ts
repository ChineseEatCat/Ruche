import type { MailSummary, TunnelInfo } from "./tauri";
import type { PhpError } from "../modules/projects/errors";
import type { Theme } from "./appearance";
import { useSyncExternalStore } from "react";
import { load, type Store } from "@tauri-apps/plugin-store";
import type { GhNotif } from "../modules/github/github";
import type { AgendaData } from "../modules/agenda/agenda";
import type { SpaceDialogState } from "../modules/webspaces/SpaceDialog";
import type { Pending, DbConnection, InstalledApp, NodeCheck, NotesTree, Project, ServiceStatus, ServicesConfig } from "./tauri";

// ---------- Types des données persistées (CLAUDE.md §7) ----------

export interface Profile {
  id: string;
  name: string;
  icon: string;
  color: string;
}

/** Élément qui dépend du profil (§6.15) : visible si le profil actif est dans profileIds. */
export interface Linked {
  id: string;
  name: string;
  url: string;
  profileIds: string[];
}

export interface Drive {
  id: string;
  name: string;
  kind: "local" | "webview";
  path?: string;
  url?: string;
  profileIds: string[];
}

export interface WebSpace extends Linked {
  icon: string;
  /** Catégorie (groupe d'espaces, §6.3). */
  category: string | null;
  /** Sous-site : id de l'espace parent (§6.2). */
  parent?: string | null;
}

/** Catégorie : groupe d'espaces web, par profil (§6.3). */
export interface Category {
  id: string;
  name: string;
  color: string;
  profileIds: string[];
}

/** Vue affichée : un module, et éventuellement un sous-élément (compte mail, espace…). */
export interface View {
  module: string;
  sub?: string;
}

export interface Notification {
  id: string;
  module: string;
  /** Sous-élément concerné (ex. id du compte mail), pour les badges de sous-éléments. */
  source?: string;
  title: string;
  body?: string;
  action?: View;
  level: "info" | "warning" | "error";
  profileId: string;
  time: number;
  read: boolean;
}

export interface UI {
  sidebarCollapsed: boolean;
  theme: Theme;
  accent: string;
  /** Nom d'une police système, ou "custom" pour la police importée. */
  font: string;
  fontSize: number;
  /** Chemin relatif au dossier de données (identity/logo.png), ou null. */
  appLogo: string | null;
  customFont: string | null;
  /** Profil de taille de fenêtre (lib/window.ts) : "auto", "max", un écran type, ou null (1280 × 800). */
  windowProfile: string | null;
  /** Espacements : confortable (maquette) ou compact. */
  density: "comfortable" | "compact";
  /** Ordre des sections de la barre latérale (ids) ; absentes = à la suite, dans l'ordre d'origine. */
  sectionOrder: string[];
  /** Site intégré masqué depuis tant de minutes : fermé pour libérer la mémoire (0 = jamais). Mis en pause dès 1 min. */
  webIdleMinutes: number;
}

export type WidgetSize = "small" | "medium" | "large";

export interface LayoutItem {
  widget: string;
  size: WidgetSize;
}

export interface NotificationSettings {
  dnd: boolean;
  /** Notifications Windows natives par module. Absent = activé. */
  native: Record<string, boolean>;
}

export interface Data {
  user: { name: string; handle: string; avatar: string | null };
  ui: UI;
  /** Modules actifs par profil : modules[profileId][moduleId]. Absent = actif. */
  modules: Record<string, Record<string, boolean>>;
  activeProfile: string;
  profiles: Profile[];
  mailAccounts: Linked[];
  chatServices: Linked[];
  drives: Drive[];
  webSpaces: WebSpace[];
  categories: Category[];
  notificationHistory: Notification[];
  /** Disposition de l'accueil par profil. Absent = disposition par défaut. */
  homeLayouts: Record<string, LayoutItem[]>;
  notifications: NotificationSettings;
  /** Favoris par profil : ids d'applications, dans l'ordre d'affichage. */
  favoriteApps: Record<string, string[]>;
  /** Historique de l'éditeur SQL par connexion (requêtes les plus récentes d'abord). */
  dbHistory: Record<string, string[]>;
  /** Drive local (OneDrive) : dossier du PC ou site web, choisi sur ce PC. Absent = dossier s'il existe. */
  driveMode: Record<string, "local" | "web">;
  /** Dernière vue, rouverte au démarrage (§10 étape 13). */
  lastView: View;
  /** GitHub : date (ms) de la dernière notification déjà signalée. */
  githubSeen: number;
  /** Agenda : rappel en minutes avant un cours (0 = aucun). */
  agendaReminder: number;
  /** Agenda : jours de semaine sans cours affichés en « Entreprise ». */
  agendaAlternance: boolean;
  /** Agenda : événements créés dans Ruche (communs à tous les profils). */
  agendaEvents: AgendaEvent[];
  /** Ajouts faits une seule fois aux données existantes (ex. catégorie Figma). */
  seeds: string[];
  /** Verrouillage des sections sensibles (mot de passe Windows ou code de Ruche). */
  lock: { enabled: boolean; sections: string[]; minutes: number };
  /** Avant de fermer : rappeler les projets avec du travail non commité ou non poussé. */
  closeCheck: boolean;
  /** Synchronisation avec les autres PC par OneDrive (src/lib/sync.ts). */
  sync: boolean;
  /** Version de Ruche dont les nouveautés ont été montrées (fenêtre après une mise à jour). */
  seenVersion: string;
  /** Offres étudiantes (par nom de logiciel du catalogue) : statut et date d'expiration `2027-09-01`. */
  offers: Record<string, Offer>;
  /** Boîte mail de dev : serveur SMTP local démarré avec Ruche. */
  devMail: boolean;
  /** Testeur d'API : requêtes enregistrées (rangées par projet, sinon « Sans projet »). */
  apiRequests: ApiRequest[];
  /** Testeur d'API : dernières requêtes envoyées (les plus récentes d'abord). */
  apiHistory: ApiRequest[];
}

/** Requête du testeur d'API. Les valeurs des en-têtes sensibles (Authorization, jetons…) ne sont jamais enregistrées (§9). */
export interface ApiRequest {
  id: string;
  name: string;
  method: string;
  url: string;
  headers: [string, string][];
  body: string;
  projectId: string | null;
}

export interface Offer {
  status: "todo" | "requested" | "obtained";
  expires: string;
}

/** Événement de l'agenda créé dans Ruche. Dates au format des champs : `2026-11-19T09:00`, ou `2026-11-19` (journée entière, fin incluse). */
/** Vérification avant de lancer un projet (fenêtre LaunchCheck). */
export type LaunchCheck =
  | { kind: "pull"; project: Project; behind: number }
  | { kind: "deps"; project: Project; deps: string[] }
  | { kind: "env"; project: Project; vars: string[] }
  | { kind: "ports"; project: Project; ports: { port: number; service: string; pid: number; name: string }[] };

export interface AgendaEvent {
  id: string;
  title: string;
  location: string;
  start: string;
  end: string;
  allDay: boolean;
  kind: "ecole" | "entreprise" | "autre";
  repeat: "" | "DAILY" | "WEEKLY" | "MONTHLY" | "YEARLY";
  /** Rendu lié à un projet : compte à rebours dans sa fiche et dans « Aujourd'hui ». */
  projectId?: string | null;
}

const ALL = ["ecole", "entreprise", "perso"];

export const defaults: Data = {
  // Vide : demandé au premier lancement (Welcome)
  user: { name: "", handle: "", avatar: null },
  ui: {
    sidebarCollapsed: false,
    theme: "dark",
    accent: "#7c6cff",
    font: "Inter",
    fontSize: 14,
    appLogo: null,
    customFont: null,
    windowProfile: null,
    density: "comfortable",
    sectionOrder: [],
    webIdleMinutes: 60,
  },
  modules: {},
  activeProfile: "ecole",
  profiles: [
    { id: "ecole", name: "École", icon: "graduation-cap", color: "#7c6cff" },
    { id: "entreprise", name: "Entreprise", icon: "briefcase", color: "#3dd68c" },
    { id: "perso", name: "Perso", icon: "user", color: "#f5b83d" },
  ],
  mailAccounts: [
    { id: "outlook-ecole", name: "Outlook (école)", url: "https://outlook.office.com/mail/", profileIds: ["ecole"] },
    { id: "gmail-perso", name: "Gmail (perso)", url: "https://mail.google.com/", profileIds: ["ecole", "perso"] },
  ],
  chatServices: [{ id: "discord", name: "Discord", url: "https://discord.com/app", profileIds: ALL }],
  drives: [
    { id: "onedrive", name: "OneDrive", kind: "local", path: "%OneDrive%", url: "https://onedrive.live.com/", profileIds: ALL },
    { id: "gdrive", name: "Google Drive", kind: "webview", url: "https://drive.google.com/", profileIds: ALL },
  ],
  webSpaces: [
    { id: "ynov", name: "Ynov", url: "https://www.ynov.com", icon: "graduation-cap", category: null, profileIds: ["ecole"] },
  ],
  categories: [],
  notificationHistory: [],
  homeLayouts: {},
  notifications: { dnd: false, native: { mail: true, chat: true, services: true } },
  favoriteApps: {},
  dbHistory: {},
  driveMode: {},
  lastView: { module: "home" },
  githubSeen: 0,
  agendaReminder: 15,
  agendaAlternance: true,
  agendaEvents: [],
  seeds: [],
  lock: { enabled: false, sections: ["mail", "databases", "env"], minutes: 10 },
  closeCheck: true,
  sync: false,
  seenVersion: "",
  devMail: false,
  offers: {},
  apiRequests: [],
  apiHistory: [],
};

// ---------- État en mémoire ----------

/** État non persisté (navigation, toast). */
interface Session {
  view: View;
  toast: string | null;
  notificationPanel: boolean;
  /** Panneau « Ressources » (mémoire utilisée). */
  statsPanel: boolean;
  /** Connexion Internet (mode hors ligne). */
  online: boolean;
  /** Sections verrouillées ouvertes (jusqu'au prochain verrouillage). */
  unlocked: boolean;
  /** Projet en cours : ce que son lancement a démarré (services, script npm `project:<id>`, conteneurs), arrêté par « Terminer ». */
  workingOn: { id: string; services: string[]; containers: string[] } | null;
  /** Partages sur Internet en cours (tunnels). */
  tunnels: TunnelInfo[];
  /** Erreurs PHP relevées dans les journaux du projet en cours (les plus récentes d'abord). */
  phpErrors: PhpError[];
  /** Soutenance en cours : projet, début (ms) et état de « Ne pas déranger » à remettre à la fin. */
  presentation: { projectId: string; start: number; dnd: boolean } | null;
  /** Mails reçus par la boîte mail de dev (null : pas encore chargés). */
  devMails: MailSummary[] | null;
  /** Lancement en attente : commits distants à récupérer, dépendances à réinstaller ou port déjà pris. */
  launchCheck: LaunchCheck | null;
  /** Fermeture en attente : projets avec du travail non poussé. */
  quitCheck: Pending[] | null;
  /** Applications détectées (apps.json, géré par Rust), partagées entre profils. null = pas encore chargées. */
  installedApps: InstalledApp[] | null;
  /** Webviews : dernière adresse et dernier titre connus, par clé (`mail/outlook-ecole`). */
  webStates: Record<string, { url: string; title?: string }>;
  /** Non-lus lus dans le titre des webviews, par clé. */
  liveUnread: Record<string, number>;
  /** Liste de résultats de la recherche ouverte (masque la webview qu'elle recouvrirait). */
  searchOpen: boolean;
  /** Configuration des services (services.json, géré par Rust), partagée entre profils. */
  servicesConfig: ServicesConfig | null;
  serviceStatus: ServiceStatus[];
  /** Dernières lignes de log par service. */
  serviceLogs: Record<string, string[]>;
  /** Projets (projects.json, géré par Rust), tous profils confondus. */
  projects: Project[];
  /** Lancement en attente : la version de Node.js demandée par le projet n'est pas installée. */
  nodePrompt: { project: Project; check: NodeCheck } | null;
  /** Connexions aux bases (databases.json, géré par Rust), tous profils confondus. */
  dbConnections: DbConnection[];
  /** Dossier des notes et son arborescence (notes.json, géré par Rust). null = pas encore choisi. */
  notesTree: NotesTree | null;
  /** Note ouverte dans le module Notes (chemin relatif). */
  notesOpen: string | null;
  /** Onglets du terminal intégré (sessions côté Rust et dans terminals.ts). */
  terminals: { id: number; title: string; exited: boolean }[];
  activeTerminal: number | null;
  /** Databases : le serveur de chaque connexion répond-il (point vert / gris) ? */
  dbStatus: Record<string, boolean>;
  /** GitHub : notifications non lues (null = non connecté). */
  githubNotifs: GhNotif[] | null;
  /** Fenêtre d'ajout d'espace web / sous-site / catégorie. */
  spaceDialog: SpaceDialogState | null;
  /** Agenda : calendriers et événements lus. */
  agenda: AgendaData | null;
  /** Premier lancement : prénom et pseudo à demander. */
  welcome: boolean;
}

export type State = Data & Session;

let state: State = { ...defaults, view: { module: "home" }, toast: null, notificationPanel: false, statsPanel: false, online: true, unlocked: false, workingOn: null, tunnels: [], phpErrors: [], presentation: null, devMails: null, quitCheck: null, launchCheck: null, installedApps: null, webStates: {}, liveUnread: {}, searchOpen: false, servicesConfig: null, serviceStatus: [], serviceLogs: {}, projects: [], nodePrompt: null, dbConnections: [], notesTree: null, notesOpen: null, terminals: [], activeTerminal: null, dbStatus: {}, githubNotifs: null, spaceDialog: null, agenda: null, welcome: false };
let disk: Store | null = null;
const listeners = new Set<() => void>();

const subscribe = (l: () => void) => {
  listeners.add(l);
  return () => listeners.delete(l);
};

export const getState = () => state;
export const onStoreChange = subscribe;

/** Écrit tout de suite store.json (avant un rechargement). */
export const flushStore = () => disk?.save();

/** Applique un changement ; les clés persistées modifiées sont écrites dans store.json. */
export function setState(patch: Partial<State> | ((s: State) => Partial<State>)) {
  const p = typeof patch === "function" ? patch(state) : patch;
  state = { ...state, ...p };
  for (const key of Object.keys(p)) {
    if (disk && key in defaults) disk.set(key, state[key as keyof Data]);
  }
  listeners.forEach((l) => l());
}

export function useApp<T>(selector: (s: State) => T): T {
  const snap = () => selector(state);
  // 3e argument : rendu hors navigateur (test de fumée)
  return useSyncExternalStore(subscribe, snap, snap);
}

/** Charge store.json et fusionne avec les valeurs par défaut. */
export async function initStore() {
  disk = await load("store.json", { defaults: {}, autoSave: 300 });
  const loaded: Partial<Data> = {};
  for (const key of Object.keys(defaults) as (keyof Data)[]) {
    const v = await disk.get(key);
    if (v === undefined) continue;
    // Objets : fusion avec les défauts, pour que les nouveaux champs aient une valeur
    const d = defaults[key];
    (loaded as Record<string, unknown>)[key] =
      d && typeof d === "object" && !Array.isArray(d) && v && typeof v === "object" ? { ...d, ...v } : v;
  }
  // Jamais de compte enregistré : premier lancement
  state = { ...state, ...loaded, welcome: loaded.user === undefined };
  if (state.lastView) state.view = state.lastView;
  listeners.forEach((l) => l());
  seed();
}

/** Ajouts faits une seule fois aux données existantes (un utilisateur peut ensuite les supprimer). */
function seed() {
  // Bloc « Aujourd'hui » en tête des dispositions déjà personnalisées
  if (!state.seeds.includes("today")) {
    setState((s) => ({
      seeds: [...s.seeds, "today"],
      homeLayouts: Object.fromEntries(
        Object.entries(s.homeLayouts).map(([p, l]) => [p, l.some((x) => x.widget === "home.today") ? l : [{ widget: "home.today", size: "large" as const }, ...l]]),
      ),
    }));
  }
  // Figma : espace simple comme Ynov (remplace la catégorie Figma des versions précédentes)
  if (state.seeds.includes("figma-space")) return;
  const all = state.profiles.map((p) => p.id);
  const figma: WebSpace = { id: "figma", name: "Figma", url: "https://www.figma.com/files/recent", icon: "globe", category: null, profileIds: all };
  setState((s) => ({
    seeds: [...s.seeds, "figma-space"],
    categories: s.categories.filter((c) => c.id !== "figma"),
    webSpaces: s.webSpaces.some((w) => w.id === "figma") ? s.webSpaces.map((w) => (w.id === "figma" ? { ...w, category: null } : w)) : [...s.webSpaces, figma],
  }));
}

// ---------- Helpers ----------

export const setUI = (patch: Partial<UI>) => setState((s) => ({ ui: { ...s.ui, ...patch } }));
export const setUser = (patch: Partial<Data["user"]>) => setState((s) => ({ user: { ...s.user, ...patch } }));

/** Modules dont les sous-éléments sont des sites : au démarrage, on rouvre leurs cartes, pas le site (connexion lente…). */
const WEB_MODULES = ["mail", "chat", "drive", "webspaces"];
export const navigate = (view: View) =>
  setState({ view, lastView: WEB_MODULES.includes(view.module) ? { module: view.module } : view });

let toastTimer: number | undefined;
export function toast(message: string) {
  setState({ toast: message });
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => setState({ toast: null }), 3000);
}

/** Filtre les éléments visibles dans le profil actif. */
export const forProfile = <T extends { profileIds: string[] }>(items: T[], profileId: string) =>
  items.filter((i) => i.profileIds.includes(profileId));

export const isModuleEnabled = (s: Data, moduleId: string) => s.modules[s.activeProfile]?.[moduleId] !== false;

export function switchProfile(id: string) {
  setState({ activeProfile: id });
}

export function cycleProfile() {
  const { profiles, activeProfile } = state;
  const i = profiles.findIndex((p) => p.id === activeProfile);
  switchProfile(profiles[(i + 1) % profiles.length].id);
}
