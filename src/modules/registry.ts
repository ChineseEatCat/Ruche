import { createElement, lazy, useEffect, useState, type ComponentType } from "react";
import {
  Briefcase, Container, GitPullRequest, Plus, Database, EthernetPort, Folder, SquareTerminal, FolderGit2, FolderPlus, Globe, GraduationCap, HardDrive, Home, LayoutGrid, Mail,
  CalendarDays, MessageSquare, NotebookPen, Server, Settings, User, Wrench, Bell, Workflow, Sun, Code2, Heart, Star, type LucideIcon,
} from "lucide-react";
import { forProfile, isModuleEnabled, type Data, type LayoutItem, type State, type View, type WebSpace, type WidgetSize } from "../lib/store";
import { tools } from "../data/tools";
import HomeView from "./home/HomeView";
import { FavoriteAppsWidget } from "./apps/widgets";
import { AppIcon } from "./apps/AppCard";
import { favoriteApps, launch } from "./apps/apps";
import WebModuleView from "./webspaces/WebView";
import { runningCount } from "./services/services";
import { siteIcon, type InstalledApp } from "../lib/tauri";
import { WebSpacesWidget } from "./webspaces/widgets";
import { MailUnreadWidget } from "./mail/widgets";
import { ServicesWidget } from "./services/widgets";
import { RecentProjectsWidget } from "./projects/widgets";
import { openSpaceDialog } from "./webspaces/SpaceDialog";
import AgendaView, { NextClassesWidget } from "./agenda/AgendaView";
import { dbIcon, profileConnections } from "./databases/databases";
import { profileProjects } from "./projects/projects";
import { RecentNotificationsWidget } from "./notifications/widgets";
import { TodayWidget } from "./home/TodayWidget";

// Pages chargées à la première ouverture (démarrage plus rapide, moins de mémoire)
const SettingsView = lazy(() => import("./settings/SettingsView"));
const ToolsView = lazy(() => import("./tools/ToolsView"));
const AppsView = lazy(() => import("./apps/AppsView"));
const ServicesView = lazy(() => import("./services/ServicesView"));
const ProjectsView = lazy(() => import("./projects/ProjectsView"));
const DatabasesView = lazy(() => import("./databases/DatabasesView"));
const TerminalView = lazy(() => import("./terminal/TerminalView"));
const PortsView = lazy(() => import("./ports/PortsView"));
const DockerView = lazy(() => import("./docker/DockerView"));
const GitHubView = lazy(() => import("./github/GitHubView"));
const McdView = lazy(() => import("./mcd/McdView"));
const NotesView = lazy(() => import("./notes/NotesView"));

/** Icônes lucide référencées par nom dans les données (profils, espaces). */
/** Icône d'une catégorie : dossier de sa couleur. Mise en cache par couleur. */
const categoryIcons = new Map<string, NavIcon>();
export function categoryIcon(color: string): NavIcon {
  if (!categoryIcons.has(color)) {
    categoryIcons.set(color, ({ size = 18, className }: { size?: number; className?: string }) => createElement(Folder, { size, className, color }));
  }
  return categoryIcons.get(color)!;
}

export const namedIcons: Record<string, LucideIcon> = {
  "graduation-cap": GraduationCap,
  briefcase: Briefcase,
  user: User,
  globe: Globe,
  home: Home,
  code: Code2,
  heart: Heart,
  star: Star,
};

export type SectionId = "integrated" | "spaces" | "dev" | "apps" | "tools";

export const sections: { id: SectionId; label: string }[] = [
  { id: "integrated", label: "Intégrées" },
  { id: "spaces", label: "Espaces" },
  { id: "dev", label: "Développement" },
  { id: "apps", label: "Applications" },
  { id: "tools", label: "Outils" },
];

export type NavIcon = ComponentType<{ size?: number; className?: string }>;

/** Favicon du site (§6.2), sinon l'icône lucide de repli. Mise en cache par adresse. */
const faviconIcons = new Map<string, NavIcon>();
/** Icônes téléchargées par Rust (adresse blob), une seule fois par session ; null = pas d'icône. */
const iconUrls = new Map<string, string | null>();
const iconLoads = new Map<string, Promise<string | null>>();
function iconUrl(src: string): Promise<string | null> {
  if (!iconLoads.has(src)) {
    iconLoads.set(
      src,
      siteIcon(src).then(
        (data) => URL.createObjectURL(new Blob([data])),
        () => null,
      ).then((u) => {
        iconUrls.set(src, u);
        return u;
      }),
    );
  }
  return iconLoads.get(src)!;
}
/** Sites dont l'icône n'est pas à `/favicon.ico` (404, redirection vers la connexion, 403…). */
const KNOWN_ICONS: Record<string, string> = {
  "discord.com": "https://discord.com/assets/favicon.ico",
  "outlook.office.com": "https://outlook.office.com/owa/favicon.ico",
  "onedrive.live.com": "https://res-1.cdn.office.net/files/fabric-cdn-prod_20230815.002/assets/brand-icons/product/png/onedrive_32x1.png",
  "www.ynov.com": "https://www.ynov.com/build/images/favicon/ynov-brand/favicon-32x32.png",
};

function faviconIcon(url: string, Fallback: NavIcon): NavIcon {
  const u = new URL(url);
  const src = KNOWN_ICONS[u.host] ?? `${u.origin}/favicon.ico`;
  if (!faviconIcons.has(src)) {
    faviconIcons.set(src, function Favicon({ size = 18, className }) {
      const [url, setUrl] = useState(iconUrls.get(src));
      useEffect(() => {
        let live = true;
        iconUrl(src).then((u) => live && setUrl(u));
        return () => {
          live = false;
        };
      }, []);
      if (!url) return createElement(Fallback, { size, className });
      return createElement("img", { src: url, width: size, height: size, alt: "", className: "flex-none", onError: () => setUrl(null) });
    });
  }
  return faviconIcons.get(src)!;
}

/** Icône d'app réelle utilisable comme icône de navigation (mise en cache : pas de remontage à chaque rendu). */
const appNavIcons = new Map<string, NavIcon>();
export function appNavIcon(app: InstalledApp): NavIcon {
  if (!appNavIcons.has(app.id)) {
    appNavIcons.set(app.id, ({ size = 18 }) => createElement(AppIcon, { app, size: size + 2 }));
  }
  return appNavIcons.get(app.id)!;
}

/** Élément de la barre latérale. */
export interface NavEntry {
  key: string;
  label: string;
  icon: NavIcon;
  view?: View;
  onClick?: () => void;
  /** Clé dans les compteurs du bus de notifications (badge rouge). */
  badgeKey?: string;
  /** Simple compteur (badge gris). */
  counter?: number;
  /** Compteur précédé d'un point vert (services en marche). Masqué à 0. */
  counterDot?: boolean;
  /** Présent (même vide) = chevron affiché. */
  children?: NavEntry[];
  dim?: boolean;
  /** Lance quelque chose hors de l'app : icône « externe » au survol. */
  external?: boolean;
}

/** Bloc de l'accueil (§6.1), fourni par un module. */
export interface WidgetDef {
  id: string;
  name: string;
  icon: LucideIcon;
  defaultSize: WidgetSize;
  component: ComponentType<{ size: WidgetSize }>;
}

export interface ModuleDef {
  id: string;
  name: string;
  icon: LucideIcon;
  /** null = hors des sections (Accueil en haut, Paramètres dans le pied). */
  section: SectionId | null;
  view: ComponentType<{ module: ModuleDef; sub?: string }>;
  /** Sous-éléments (comptes, services…) du profil actif. */
  children?: (d: Data) => { id: string; name: string; icon?: NavIcon }[];
  /** Remplace l'entrée par défaut dans la barre latérale. */
  entries?: (d: Data) => NavEntry[];
  counter?: (d: State) => number;
  counterDot?: boolean;
  /** Blocs proposés sur l'accueil. */
  widgets?: WidgetDef[];
  /** Non désactivable dans Paramètres > Modules. */
  required?: boolean;
  /** Vue sans marges (webviews). */
  fullBleed?: boolean;
  /** Vue à la hauteur de la fenêtre, avec son propre défilement (explorateur Databases). */
  fit?: boolean;
}

export const modules: ModuleDef[] = [
  {
    id: "home", name: "Accueil", icon: Home, section: null, view: HomeView, required: true,
    // Le centre de notifications n'est pas un module de la barre latérale : son bloc est porté par l'accueil
    widgets: [
      { id: "home.today", name: "Aujourd'hui", icon: Sun, defaultSize: "large", component: TodayWidget },
      { id: "notifications.recent", name: "Notifications récentes", icon: Bell, defaultSize: "medium", component: RecentNotificationsWidget },
    ],
  },

  {
    id: "mail", name: "Mail", icon: Mail, section: "integrated", view: WebModuleView, fullBleed: true,
    children: (d) => forProfile(d.mailAccounts, d.activeProfile).map((a) => ({ ...a, icon: faviconIcon(a.url, Mail) })),
    widgets: [{ id: "mail.unread", name: "Mails non lus", icon: Mail, defaultSize: "small", component: MailUnreadWidget }],
  },
  {
    id: "chat", name: "Chat", icon: MessageSquare, section: "integrated", view: WebModuleView, fullBleed: true,
    children: (d) => forProfile(d.chatServices, d.activeProfile).map((c) => ({ ...c, icon: faviconIcon(c.url, MessageSquare) })),
  },
  {
    id: "drive", name: "Drive", icon: HardDrive, section: "integrated", view: WebModuleView, fullBleed: true,
    children: (d) =>
      forProfile(d.drives, d.activeProfile).map((x) => ({ ...x, icon: x.url ? faviconIcon(x.url, HardDrive) : HardDrive })),
  },
  {
    id: "agenda", name: "Agenda", icon: CalendarDays, section: "integrated", view: AgendaView,
    widgets: [{ id: "agenda.next", name: "Prochains cours", icon: CalendarDays, defaultSize: "medium", component: NextClassesWidget }],
  },
  {
    id: "notes", name: "Notes", icon: NotebookPen, section: "integrated", view: NotesView, fullBleed: true,
    // Sous-menu : dossiers de premier niveau du coffre
    children: (d) => ((d as State).notesTree?.tree ?? []).filter((n) => n.dir).map((n) => ({ id: n.path, name: n.name, icon: Folder })),
  },

  {
    id: "webspaces", name: "Espaces web", icon: Globe, section: "spaces", view: WebModuleView, fullBleed: true,
    children: (d) => [
      ...forProfile(d.categories, d.activeProfile).map((c) => ({ id: `cat:${c.id}`, name: c.name, icon: categoryIcon(c.color) })),
      ...forProfile(d.webSpaces, d.activeProfile).map((w) => ({ ...w, icon: faviconIcon(w.url, namedIcons[w.icon] ?? Globe) })),
    ],
    entries: (d) => {
      const spaces = forProfile(d.webSpaces, d.activeProfile);
      const cats = forProfile(d.categories, d.activeProfile);
      const top = spaces.filter((w) => !w.parent);
      const space = (w: WebSpace, sub = false): NavEntry => ({
        key: `webspaces/${w.id}`,
        label: w.name,
        icon: faviconIcon(w.url, namedIcons[w.icon] ?? Globe),
        view: { module: "webspaces", sub: w.id },
        badgeKey: `webspaces/${w.id}`,
        // Sous-sites ajoutés par l'utilisateur, et le « + » pour en ajouter
        children: sub
          ? undefined
          : [
              ...spaces.filter((x) => x.parent === w.id).map((x) => space(x, true)),
              { key: `add-sub/${w.id}`, label: "Ajouter un sous-site", icon: Plus, dim: true, onClick: () => openSpaceDialog({ kind: "space", parent: w.id }) },
            ],
      });
      return [
        ...top.filter((w) => !cats.some((c) => c.id === w.category)).map((w) => space(w)),
        ...cats.map((c) => ({
          key: `webspaces/cat:${c.id}`,
          label: c.name,
          icon: categoryIcon(c.color),
          view: { module: "webspaces", sub: `cat:${c.id}` },
          children: top.filter((w) => w.category === c.id).map((w) => space(w)),
        })),
        { key: "add-space", label: "Ajouter un espace", icon: Plus, dim: true, onClick: () => openSpaceDialog({ kind: "space" }) },
        { key: "new-category", label: "Nouvelle catégorie", icon: FolderPlus, dim: true, onClick: () => openSpaceDialog({ kind: "category" }) },
      ];
    },
    widgets: [{ id: "webspaces.list", name: "Espaces web", icon: Globe, defaultSize: "large", component: WebSpacesWidget }],
  },

  {
    id: "services", name: "Services", icon: Server, section: "dev", view: ServicesView,
    counter: runningCount, counterDot: true,
    widgets: [{ id: "services.status", name: "Services", icon: Server, defaultSize: "small", component: ServicesWidget }],
  },
  {
    id: "projects", name: "Projets", icon: FolderGit2, section: "dev", view: ProjectsView,
    children: (d) => profileProjects(d as State),
    widgets: [{ id: "projects.recent", name: "Projets récents", icon: FolderGit2, defaultSize: "small", component: RecentProjectsWidget }],
  },
  {
    id: "databases", name: "Databases", icon: Database, section: "dev", view: DatabasesView, fit: true,
    children: (d) => profileConnections(d as State).map((c) => ({ ...c, icon: dbIcon(c.id) })),
  },
  {
    id: "terminal", name: "Terminal", icon: SquareTerminal, section: "dev", view: TerminalView, fullBleed: true,
    counter: (s) => s.terminals.length,
  },
  { id: "ports", name: "Ports", icon: EthernetPort, section: "dev", view: PortsView },
  { id: "docker", name: "Docker", icon: Container, section: "dev", view: DockerView },
  { id: "github", name: "GitHub", icon: GitPullRequest, section: "dev", view: GitHubView },
  { id: "mcd", name: "MCD / MLD", icon: Workflow, section: "dev", view: McdView, fullBleed: true },

  {
    id: "apps", name: "Toutes les applications", icon: LayoutGrid, section: "apps", view: AppsView,
    entries: (d) => [
      ...favoriteApps(d as State).map((a) => ({
        key: `app/${a.id}`,
        label: a.name,
        icon: appNavIcon(a),
        onClick: () => launch(a),
        external: true,
      })),
      { key: "apps", label: "Toutes les applications", icon: LayoutGrid, view: { module: "apps" }, children: [] },
    ],
    widgets: [{ id: "apps.favorites", name: "Applications favorites", icon: LayoutGrid, defaultSize: "large", component: FavoriteAppsWidget }],
  },

  { id: "tools", name: "Boîte à outils", icon: Wrench, section: "tools", view: ToolsView, counter: () => tools.length },

  { id: "settings", name: "Paramètres", icon: Settings, section: null, view: SettingsView, required: true },
];

export const moduleById = (id: string) => modules.find((m) => m.id === id);

/** Blocs disponibles : ceux des modules actifs du profil. */
export const availableWidgets = (d: Data) => enabledModules(d).flatMap((m) => m.widgets ?? []);

const DEFAULT_ORDER = ["home.today", "apps.favorites", "webspaces.list", "mail.unread", "services.status", "projects.recent", "notifications.recent"];

/** Disposition de l'accueil du profil actif, sans les blocs des modules désactivés. */
export function homeLayout(d: Data): LayoutItem[] {
  const available = availableWidgets(d);
  const layout =
    d.homeLayouts[d.activeProfile] ??
    DEFAULT_ORDER.map((id) => ({ widget: id, size: available.find((w) => w.id === id)?.defaultSize ?? "medium" }));
  return layout.filter((l) => available.some((w) => w.id === l.widget));
}

export const enabledModules = (d: Data) => modules.filter((m) => m.required || isModuleEnabled(d, m.id));

/** Sections dans l'ordre choisi (Paramètres > Modules) ; une section absente du réglage garde sa place d'origine, à la suite. */
export const orderedSections = (d: Data) => {
  const rank = (id: string) => {
    const i = d.ui.sectionOrder.indexOf(id);
    return i < 0 ? d.ui.sectionOrder.length + sections.findIndex((s) => s.id === id) : i;
  };
  return [...sections].sort((a, b) => rank(a.id) - rank(b.id));
};

/** Barre latérale complète : sections non vides avec leurs entrées. */
export const navSections = (d: Data) =>
  orderedSections(d)
    .map((s) => ({
      ...s,
      entries: enabledModules(d)
        .filter((m) => m.section === s.id)
        .flatMap((m) => moduleEntries(m, d)),
    }))
    .filter((s) => s.entries.length > 0);

export const sameView = (a?: View, b?: View) => !!a && !!b && a.module === b.module && a.sub === b.sub;

/** Entrées de la barre latérale d'un module. */
export function moduleEntries(m: ModuleDef, d: Data): NavEntry[] {
  if (m.entries) return m.entries(d);
  return [
    {
      key: m.id,
      label: m.name,
      icon: m.icon,
      view: { module: m.id },
      badgeKey: m.id,
      counter: m.counter?.(d as State),
      counterDot: m.counterDot,
      children: m.children?.(d).map((c) => ({
        key: `${m.id}/${c.id}`,
        label: c.name,
        icon: c.icon ?? m.icon,
        view: { module: m.id, sub: c.id },
        badgeKey: `${m.id}/${c.id}`,
      })),
    },
  ];
}
