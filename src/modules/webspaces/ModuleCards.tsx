import { openUrl } from "@tauri-apps/plugin-opener";
import { useState } from "react";
import { ExternalLink, FolderPlus, HardDrive, Pencil, Plus, Trash2 } from "lucide-react";
import Badge from "../../components/Badge";
import { forProfile, navigate, toast, useApp, type State } from "../../lib/store";
import { badgeCounts } from "../notifications/badges";
import type { ModuleDef } from "../registry";
import { openSpaceDialog, removeAccount, removeCategory, removeSpace, type AccountModule } from "./SpaceDialog";

const HINTS: Record<string, string> = {
  mail: "Choisis un compte. Il ne se charge qu'à l'ouverture.",
  chat: "Choisis un service. Il ne se charge qu'à l'ouverture.",
  drive: "Choisis un drive. Il ne se charge qu'à l'ouverture.",
  webspaces: "Choisis un espace. Il ne se charge qu'à l'ouverture.",
};

const ADD: Record<string, string> = { mail: "Ajouter un compte", chat: "Ajouter un service", drive: "Ajouter un drive" };

/** Comptes / services / drives / espaces du module, dans le profil actif. */
function items(s: State, module: string, category?: string): { id: string; name: string; url?: string; local?: boolean }[] {
  const p = s.activeProfile;
  switch (module) {
    case "mail":
      return forProfile(s.mailAccounts, p);
    case "chat":
      return forProfile(s.chatServices, p);
    case "drive":
      return forProfile(s.drives, p).map((d) => ({ ...d, local: d.kind === "local" && s.driveMode[d.id] !== "web" }));
    case "webspaces":
      // Espaces de premier niveau (les sous-sites sont sous leur espace dans la barre latérale)
      return forProfile(s.webSpaces, p).filter((w) => !w.parent && (category === undefined || w.category === category));
    default:
      return [];
  }
}

/** Vue d'un module web sans sous-élément choisi : une carte par compte, rien n'est chargé avant le clic. */
export default function ModuleCards({ module, category }: { module: ModuleDef; category?: string }) {
  const s = useApp((s) => s);
  const [confirm, setConfirm] = useState<string | null>(null);
  const unread = badgeCounts(s);
  const icons = new Map((module.children?.(s) ?? []).map((c) => [c.id, c.icon]));
  const list = items(s, module.id, category);
  const cat = category ? s.categories.find((c) => c.id === category) : undefined;
  const spaces = module.id === "webspaces";
  const account = (["mail", "chat", "drive"] as const).find((m) => m === module.id) as AccountModule | undefined;
  const editable = spaces || !!account;
  const edit = (id: string) => openSpaceDialog(account ? { kind: "account", module: account, edit: id } : { kind: "space", edit: id });
  const remove = (id: string) => (account ? removeAccount(account, id) : removeSpace(id));
  const smallBtn = "w-[30px] h-[30px] flex-none rounded-[6px] grid place-items-center text-text-3 opacity-0 group-hover:opacity-100 hover:bg-hover hover:text-text";
  const btn = "h-[34px] inline-flex items-center gap-2 px-3.5 rounded-[8px] font-semibold border border-border bg-surface text-text hover:bg-surface-2";

  return (
    <div className="h-full overflow-y-auto px-[var(--page-x)] pt-[var(--page-y)] pb-10">
      <div className="flex items-center gap-2">
        <h1 className="flex-1 text-[26px] font-bold tracking-[-0.02em]">{cat?.name ?? module.name}</h1>
        {cat && (
          <>
            <button className={btn} onClick={() => openSpaceDialog({ kind: "category", edit: cat.id })}>
              <Pencil size={14} />
              Modifier
            </button>
            {confirm === cat.id ? (
              <button className={`${btn} text-red`} onClick={() => removeCategory(cat.id)}>
                Supprimer la catégorie ?
              </button>
            ) : (
              <button className={btn} title="Supprimer la catégorie (ses espaces sont gardés)" onClick={() => setConfirm(cat.id)}>
                <Trash2 size={14} />
              </button>
            )}
          </>
        )}
      </div>
      <p className="mt-1 text-text-2">{HINTS[module.id]}</p>
      {list.length || editable ? (
        <div className="mt-5 grid gap-3 grid-cols-[repeat(auto-fill,minmax(260px,1fr))]">
          {list.map((x) => {
            const Icon = icons.get(x.id) ?? module.icon;
            const key = `${module.id}/${x.id}`;
            const count = unread[key];
            const loaded = !!s.webStates[key];
            return (
              <div
                key={x.id}
                onClick={() => navigate({ module: module.id, sub: x.id })}
                className="group h-[72px] flex items-center gap-3 px-3.5 rounded-[10px] border border-border bg-surface hover:bg-surface-2 hover:border-border-strong cursor-pointer"
              >
                <div className="w-10 h-10 flex-none rounded-[8px] bg-surface-2 grid place-items-center text-text-2">
                  <Icon size={20} />
                </div>
                <div className="flex-1 min-w-0">
                  <div className="flex items-center gap-2 font-semibold">
                    <span className="truncate">{x.name}</span>
                    {loaded && <span className="w-2 h-2 flex-none rounded-full bg-green" title="Déjà ouvert : affichage instantané" />}
                  </div>
                  <div className="flex items-center gap-1.5 text-[12.5px] text-text-3 truncate">
                    {x.local ? (
                      <>
                        <HardDrive size={12} />
                        Dossier du PC
                      </>
                    ) : x.url ? (
                      new URL(x.url).host
                    ) : null}
                  </div>
                </div>
                {count ? <Badge kind="red">{count}</Badge> : null}
                {editable && (
                  <>
                    <button
                      title="Modifier"
                      className={smallBtn}
                      onClick={(e) => {
                        e.stopPropagation();
                        edit(x.id);
                      }}
                    >
                      <Pencil size={14} />
                    </button>
                    <button
                      title={confirm === x.id ? `Cliquer encore pour supprimer${spaces ? " (avec ses sous-sites)" : ""}` : "Supprimer"}
                      className={`${smallBtn} ${confirm === x.id ? "opacity-100 text-red hover:text-red" : ""}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        if (confirm === x.id) remove(x.id);
                        else setConfirm(x.id);
                      }}
                    >
                      <Trash2 size={14} />
                    </button>
                  </>
                )}
                {x.url && !x.local && (
                  <button
                    title="Ouvrir dans le navigateur"
                    onClick={(e) => {
                      e.stopPropagation();
                      openUrl(x.url!).catch(() => toast("Impossible d'ouvrir le navigateur"));
                    }}
                    className="w-[30px] h-[30px] flex-none rounded-[6px] grid place-items-center text-text-3 opacity-0 group-hover:opacity-100 hover:bg-hover hover:text-text"
                  >
                    <ExternalLink size={15} />
                  </button>
                )}
              </div>
            );
          })}
          {account && (
            <button
              onClick={() => openSpaceDialog({ kind: "account", module: account })}
              className="h-[72px] flex items-center gap-3 px-3.5 rounded-[10px] border border-dashed border-border text-text-3 hover:text-text-2 hover:border-border-strong"
            >
              <Plus size={18} />
              <span className="font-medium">{ADD[account]}</span>
            </button>
          )}
          {spaces && (
            <>
              <button
                onClick={() => openSpaceDialog({ kind: "space", category })}
                className="h-[72px] flex items-center gap-3 px-3.5 rounded-[10px] border border-dashed border-border text-text-3 hover:text-text-2 hover:border-border-strong"
              >
                <Plus size={18} />
                <span className="font-medium">Ajouter un espace</span>
              </button>
              {!category && (
                <button
                  onClick={() => openSpaceDialog({ kind: "category" })}
                  className="h-[72px] flex items-center gap-3 px-3.5 rounded-[10px] border border-dashed border-border text-text-3 hover:text-text-2 hover:border-border-strong"
                >
                  <FolderPlus size={18} />
                  <span className="font-medium">Nouvelle catégorie</span>
                </button>
              )}
            </>
          )}
        </div>
      ) : (
        <p className="mt-5 text-text-3">Rien dans ce profil.</p>
      )}
    </div>
  );
}
