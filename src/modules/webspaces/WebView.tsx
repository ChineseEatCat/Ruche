import { useEffect, useRef, useState, type ReactNode } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ArrowLeft, ArrowRight, ExternalLink, Globe, HardDrive, Lock, Pencil, RotateCw } from "lucide-react";
import Placeholder from "../../components/Placeholder";
import { forProfile, getState, onStoreChange, setState, toast, useApp, type Data, type Drive, type View } from "../../lib/store";
import { closeWebSpace, closeWebSpaces, suspendWebSpace, driveRoots, hideWebSpace, setWebSpaceBounds, showWebSpace, webSpaceNavigate, type Bounds, type DriveRoot } from "../../lib/tauri";
import type { ModuleDef } from "../registry";
import { webTarget, type WebTarget } from "./targets";
import LocalDriveView from "../drive/LocalDriveView";
import ModuleCards from "./ModuleCards";
import { openSpaceDialog } from "./SpaceDialog";

const toolBtn = "w-[30px] h-[30px] rounded-[6px] grid place-items-center text-text-2 hover:bg-hover hover:text-text";

/** Webviews créées (clés), pour fermer celles d'une autre catégorie. */
const opened = new Set<string>();
/** Dernier instant où chaque webview était à l'écran (Infinity = affichée en ce moment). */
const seen = new Map<string, number>();
/** Webviews mises en pause (reprise automatique à l'affichage). */
const paused = new Set<string>();

/** Catégorie d'un espace (celle du parent pour un sous-site), ou de la vue `cat:…` ; "" = sans catégorie. */
function spaceGroup(d: Data, sub: string): string {
  if (sub.startsWith("cat:")) return sub.slice(4);
  const w = d.webSpaces.find((x) => x.id === sub);
  const top = w?.parent ? d.webSpaces.find((x) => x.id === w.parent) : w;
  return top?.category ?? "";
}

/** Groupe d'une vue ou d'une webview : `mail`, `chat`, `drive`, `mcd`, ou `spaces:<catégorie>`. null = aucun site. */
function viewGroup(d: Data, module: string, sub?: string): string | null {
  if (module === "webspaces") return sub ? `spaces:${spaceGroup(d, sub)}` : null;
  return ["mail", "chat", "drive", "mcd"].includes(module) ? module : null;
}
const keyGroup = (d: Data, key: string) => {
  const [module, ...rest] = key.split("/");
  return viewGroup(d, module, rest.join("/") || undefined);
};

/**
 * Mémoire : en changeant de section (Mail, Chat, Drive, une catégorie d'espaces, MCD…), les sites des autres
 * sections sont fermés, pas seulement masqués. La session reste dans leur dossier de données.
 * Au chargement de l'interface, les webviews d'avant un rechargement sont fermées aussi.
 */
export function watchWebviews() {
  closeWebSpaces().catch(() => {});
  let last: View | null = null;
  onStoreChange(() => {
    const d = getState();
    if (d.view === last) return;
    last = d.view;
    const group = viewGroup(d, d.view.module, d.view.sub);
    closeAll([...opened].filter((k) => keyGroup(d, k) !== group));
  });
  setInterval(() => {
    const hidden = (k: string) => Date.now() - (seen.get(k) ?? 0);
    // Masqué depuis 1 min : mis en pause (Mail et Chat exclus, leurs badges de non-lus doivent suivre)
    for (const k of opened) {
      if (!paused.has(k) && hidden(k) > 60_000 && !/^(mail|chat)\//.test(k)) {
        paused.add(k);
        suspendWebSpace(k).catch(() => {});
      }
    }
    // Masqué trop longtemps : fermé
    const min = getState().ui.webIdleMinutes;
    if (min > 0) closeAll([...opened].filter((k) => hidden(k) > min * 60_000));
  }, 60_000);
}

/** Ferme les sites ouverts dont la clé (`mail/outlook`…) correspond (Paramètres > Consommation). */
export const closeSites = (match: (key: string) => boolean) => closeAll([...opened].filter(match));

function closeAll(stale: string[]) {
  if (!stale.length) return;
  for (const k of stale) {
    opened.delete(k);
    seen.delete(k);
    paused.delete(k);
    closeWebSpace(k).catch(() => {});
  }
  setState((s) => ({
    webStates: Object.fromEntries(Object.entries(s.webStates).filter(([k]) => !stale.includes(k))),
    liveUnread: Object.fromEntries(Object.entries(s.liveUnread).filter(([k]) => !stale.includes(k))),
  }));
}

/** Vue commune des modules web (espaces, Mail, Chat, Google Drive). */
export default function WebModuleView({ module, sub }: { module: ModuleDef; sub?: string }) {
  const s = useApp((s) => s);
  // Module seul (clic sur Mail, Chat, Drive…) : des cartes, aucun site chargé tant qu'on n'en choisit pas un
  if (!sub) return <ModuleCards module={module} />;
  // Catégorie d'espaces : ses cartes, rien n'est chargé avant le clic
  if (module.id === "webspaces" && sub.startsWith("cat:")) return <ModuleCards key={sub} module={module} category={sub.slice(4)} />;
  if (module.id === "drive") {
    // OneDrive : dossier local synchronisé par Windows, pas de webview
    const drives = forProfile(s.drives, s.activeProfile);
    const drive = drives.find((d) => d.id === sub);
    if (drive?.kind === "local") return <LocalOrWeb key={drive.id} drive={drive} />;
  }
  const target = webTarget(s, module.id, sub);
  // Pas de site (OneDrive local, compte absent du profil) : vue vide
  if (!target) return <Placeholder module={module} sub={sub} />;
  return <WebPane key={target.key} target={target} />;
}

const ONEDRIVE_WEB = "https://onedrive.live.com/";

/** OneDrive : dossier synchronisé du PC, ou le site quand ce PC ne l'a pas (choix mémorisé sur ce PC). */
function LocalOrWeb({ drive }: { drive: Drive }) {
  const [roots, setRoots] = useState<DriveRoot[] | null>(null);
  const chosen = useApp((s) => s.driveMode[drive.id]);
  useEffect(() => {
    driveRoots().then(setRoots, () => setRoots([]));
  }, []);
  if (!roots) return null;
  const mode = roots.length ? (chosen ?? "local") : "web";
  const set = (m: "local" | "web") => setState((s) => ({ driveMode: { ...s.driveMode, [drive.id]: m } }));
  const modes = [
    { id: "local" as const, label: "Dossier du PC", icon: HardDrive },
    { id: "web" as const, label: "Site web", icon: Globe },
  ];
  const toggle = (
    <div className="flex flex-none rounded-[7px] border border-border overflow-hidden ml-1">
      {modes.map((m) => (
        <button
          key={m.id}
          onClick={() => set(m.id)}
          disabled={m.id === "local" && !roots.length}
          title={m.id === "local" && !roots.length ? "Aucun dossier OneDrive synchronisé sur ce PC" : undefined}
          className={`h-[28px] flex items-center gap-1.5 px-2.5 text-[13px] font-medium disabled:opacity-40 ${
            mode === m.id ? "bg-surface-2 text-text" : "text-text-2 hover:bg-hover hover:text-text"
          }`}
        >
          <m.icon size={14} />
          {m.label}
        </button>
      ))}
    </div>
  );
  if (mode === "local") return <LocalDriveView roots={roots} extra={toggle} />;
  const target: WebTarget = { key: `drive/${drive.id}`, module: "drive", id: drive.id, name: drive.name, url: drive.url ?? ONEDRIVE_WEB, partition: "shared" };
  return <WebPane target={target} extra={toggle} />;
}

export function WebPane({ target, extra }: { target: WebTarget; extra?: ReactNode }) {
  const area = useRef<HTMLDivElement>(null);
  // Une webview native passe au-dessus du HTML : on la masque sous les panneaux qui la recouvriraient
  const covered = useApp((s) => s.notificationPanel || s.statsPanel || s.searchOpen || !!s.spaceDialog || !!s.quitCheck || !!s.launchCheck || !!s.nodePrompt);
  // Hors ligne : la page n'est pas affichée (ni créée), elle le sera au retour de la connexion
  const offline = useApp((s) => !s.online) && !target.url.startsWith("http://localhost");
  const zoom = useApp((s) => s.ui.fontSize / 14);
  const current = useApp((s) => s.webStates[target.key]?.url) ?? target.url;

  useEffect(() => {
    const el = area.current!;
    // Position en pixels logiques de la fenêtre : px CSS × zoom de la webview principale
    const bounds = (): Bounds => {
      const r = el.getBoundingClientRect();
      return { x: r.x * zoom, y: r.y * zoom, width: r.width * zoom, height: r.height * zoom };
    };
    if (covered || offline) {
      hideWebSpace(target.key);
      return;
    }
    opened.add(target.key);
    seen.set(target.key, Infinity);
    paused.delete(target.key);
    showWebSpace(target.key, target.url, target.partition, bounds()).catch((e) => toast(`${target.name} : ${e}`));
    // Fenêtre redimensionnée, barre latérale réduite… : la zone change, la webview suit
    const ro = new ResizeObserver(() => setWebSpaceBounds(target.key, bounds()).catch(() => {}));
    ro.observe(el);
    return () => {
      ro.disconnect();
      if (opened.has(target.key)) seen.set(target.key, Date.now());
      hideWebSpace(target.key);
    };
  }, [target.key, target.url, target.partition, target.name, covered, offline, zoom]);

  const nav = (action: "back" | "forward" | "reload") => webSpaceNavigate(target.key, action).catch(() => {});
  // Nom, adresse et profils modifiables depuis la page (MCD exclu : adresse fixe)
  const edit =
    target.module === "webspaces"
      ? () => openSpaceDialog({ kind: "space", edit: target.id })
      : target.module === "mail" || target.module === "chat" || target.module === "drive"
        ? () => openSpaceDialog({ kind: "account", module: target.module as "mail" | "chat" | "drive", edit: target.id })
        : null;

  return (
    <div className="h-full flex flex-col">
      <div className="h-[46px] flex-none flex items-center gap-1 px-3 border-b border-border">
        <button className={toolBtn} title="Précédent" onClick={() => nav("back")}>
          <ArrowLeft size={16} />
        </button>
        <button className={toolBtn} title="Suivant" onClick={() => nav("forward")}>
          <ArrowRight size={16} />
        </button>
        <button className={toolBtn} title="Recharger" onClick={() => nav("reload")}>
          <RotateCw size={15} />
        </button>
        <div className="flex-1 min-w-0 h-[30px] mx-2 flex items-center gap-2 px-3 rounded-[8px] bg-surface border border-border text-[13px] text-text-2 select-text">
          <Lock size={13} className="flex-none text-green" />
          <span className="truncate">{current}</span>
        </div>
        <button
          className="h-[30px] flex items-center gap-2 px-3 rounded-[7px] text-text-2 hover:bg-hover hover:text-text font-medium"
          onClick={() => openUrl(current).catch(() => toast("Impossible d'ouvrir le navigateur"))}
        >
          <ExternalLink size={14} />
          Ouvrir dans le navigateur
        </button>
        {edit && (
          <button className={toolBtn} title="Modifier le nom ou l'adresse" onClick={edit}>
            <Pencil size={14} />
          </button>
        )}
        {extra}
      </div>
      {/* Zone occupée par la webview native */}
      <div ref={area} className="flex-1 min-h-0 grid place-items-center text-text-3">
        {offline ? `Hors ligne : ${target.name} s'affichera au retour de la connexion.` : `Chargement de ${target.name}…`}
      </div>
    </div>
  );
}
