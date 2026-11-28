import { Fragment, useMemo, useState } from "react";
import { requestQuit } from "./QuitDialog";
import { ChevronRight, ExternalLink, Home, LogOut, Palette, PanelLeft, Settings } from "lucide-react";
import { THEMES, type Theme } from "../lib/appearance";
import { navigate, setState, setUI, useApp } from "../lib/store";
import { navSections, sameView, type NavEntry } from "../modules/registry";
import { badgeCounts } from "../modules/notifications/badges";
import ProfileMenu from "../modules/profiles/ProfileMenu";
import Badge from "./Badge";
import { AppLogo, Avatar } from "./Identity";

const iconBtn = "w-[30px] h-[30px] rounded-[6px] grid place-items-center text-text-2 hover:bg-hover hover:text-text";

/** Thème suivant dans la liste des Paramètres (bouton du pied de la barre latérale). */
const nextTheme = (t: Theme) => THEMES[(THEMES.findIndex((x) => x.id === t) + 1) % THEMES.length];

export default function Sidebar() {
  const s = useApp((s) => s);
  const collapsed = s.ui.sidebarCollapsed;
  // Une seule entrée ouverte par niveau (catégorie > espace > sous-sites)
  const [open, setOpen] = useState<string[]>([]);
  const [menu, setMenu] = useState(false);

  const nav = useMemo(() => navSections(s), [s]);
  const unread = useMemo(() => badgeCounts(s), [s]);
  const profile = s.profiles.find((p) => p.id === s.activeProfile);

  const toggle = (key: string, depth: number) => setOpen((o) => (o[depth] === key ? o.slice(0, depth) : [...o.slice(0, depth), key]));

  // Fonction de rendu (pas un composant) : évite de remonter les éléments à chaque rendu
  const item = (e: NavEntry, depth = 0): React.ReactNode => {
    const active = sameView(e.view, s.view);
    const isOpen = open[depth] === e.key;
    const count = e.badgeKey ? unread[e.badgeKey] : undefined;
    const Icon = e.icon;
    return (
      <Fragment key={e.key}>
        <div
          title={collapsed ? e.label : undefined}
          onClick={() => {
            if (e.onClick) e.onClick();
            if (e.view) navigate(e.view);
            if (e.children?.length && !isOpen) toggle(e.key, depth);
          }}
          className={`group relative h-[var(--row-h)] flex items-center gap-3 px-2.5 rounded-[7px] cursor-pointer font-medium text-[14.5px]
            ${active ? "bg-surface-2" : "hover:bg-hover"} ${e.dim ? "text-text-3 hover:text-text-2" : "text-text"}`}
          style={depth && !collapsed ? { paddingLeft: 10 + depth * 20 } : undefined}
        >
          {active && <span className="absolute -left-2.5 top-1/4 bottom-1/4 w-[3px] rounded-r-[3px] bg-accent" />}
          <Icon size={depth ? 16 : 18} className="flex-none" />
          {!collapsed && (
            <>
              <span className="flex-1 truncate">{e.label}</span>
              {count ? (
                <Badge kind="red">{count}</Badge>
              ) : e.counterDot ? (
                e.counter ? (
                  <Badge kind="grey">
                    <span className="flex items-center gap-1.5">
                      <span className="w-1.5 h-1.5 rounded-full bg-green" />
                      {e.counter}
                    </span>
                  </Badge>
                ) : null
              ) : (
                e.counter !== undefined && <Badge kind="grey">{e.counter}</Badge>
              )}
              {e.external && <ExternalLink size={14} className="flex-none text-text-3 opacity-0 group-hover:opacity-100" />}
              {e.children && (
                <ChevronRight
                  size={15}
                  className={`text-text-3 flex-none transition-transform ${isOpen && e.children.length ? "rotate-90" : ""}`}
                  onClick={(ev) => {
                    ev.stopPropagation();
                    toggle(e.key, depth);
                  }}
                />
              )}
            </>
          )}
        </div>
        {!collapsed && isOpen && e.children?.map((c) => item(c, depth + 1))}
      </Fragment>
    );
  };

  return (
    <aside
      className={`relative flex-none flex flex-col bg-sidebar border-r border-border transition-[width] duration-200 ${collapsed ? "w-16" : "w-[260px]"}`}
    >
      <div data-tauri-drag-region className={`h-[52px] flex-none flex items-center gap-2.5 px-3.5 ${collapsed ? "flex-col justify-center gap-0" : ""}`}>
        {!collapsed && (
          <>
            <AppLogo />
            <div data-tauri-drag-region className="flex-1 font-semibold text-[15px]">Ruche</div>
          </>
        )}
        <button
          className={iconBtn}
          title={collapsed ? "Déplier la barre latérale" : "Réduire la barre latérale"}
          onClick={() => setState((st) => ({ ui: { ...st.ui, sidebarCollapsed: !collapsed } }))}
        >
          <PanelLeft size={15} />
        </button>
      </div>

      <nav className="flex-1 overflow-y-auto overflow-x-hidden [scrollbar-width:none] px-2.5 pt-1.5 pb-3">
        {item({ key: "home", label: "Accueil", icon: Home, view: { module: "home" } })}
        {nav.map((sec) => (
          <div key={sec.id}>
            {collapsed ? (
              <div className="h-px bg-border mx-2 my-3" />
            ) : (
              <div className="px-2.5 pt-[var(--section-gap)] pb-1.5 text-[11px] font-semibold uppercase tracking-[.06em] text-text-3">{sec.label}</div>
            )}
            {sec.entries.map((e) => (
              item(e)
            ))}
          </div>
        ))}
      </nav>

      <div className={`h-[60px] flex-none flex items-center gap-2.5 px-3.5 border-t border-border ${collapsed ? "justify-center" : ""}`}>
        <button className="relative flex-none" title={`Profil : ${profile?.name}`} onClick={() => setMenu(true)}>
          <Avatar />
          <span
            className="absolute -right-0.5 -bottom-0.5 w-2.5 h-2.5 rounded-full border-2 border-sidebar"
            style={{ background: profile?.color }}
          />
        </button>
        {!collapsed && (
          <>
            <span className="flex-1 truncate text-text-2">@{s.user.handle}</span>
            <div className="flex gap-0.5">
              <button className={iconBtn} title={`Thème suivant : ${nextTheme(s.ui.theme).name}`} onClick={() => setUI({ theme: nextTheme(s.ui.theme).id })}>
                <Palette size={15} />
              </button>
              <button className={iconBtn} title="Paramètres" onClick={() => navigate({ module: "settings" })}>
                <Settings size={15} />
              </button>
              <button className={iconBtn} title="Quitter" onClick={() => requestQuit()}>
                <LogOut size={15} />
              </button>
            </div>
          </>
        )}
      </div>

      {menu && <ProfileMenu onClose={() => setMenu(false)} />}
    </aside>
  );
}
