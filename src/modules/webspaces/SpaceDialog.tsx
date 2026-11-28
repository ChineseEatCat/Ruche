import { useState } from "react";
import { trashPut } from "../../lib/features";
import { getState, navigate, setState, toast, useApp, type Category, type Drive, type Linked, type WebSpace } from "../../lib/store";
import { closeWebSpace } from "../../lib/tauri";

export type AccountModule = "mail" | "chat" | "drive";

/** Fenêtre ouverte : espace web (nouveau, sous-site d'un espace, ou modification), catégorie, ou compte Mail / Chat / Drive. */
export type SpaceDialogState =
  | { kind: "space"; edit?: string; parent?: string; category?: string }
  | { kind: "category"; edit?: string }
  | { kind: "account"; module: AccountModule; edit?: string };

const LISTS = { mail: "mailAccounts", chat: "chatServices", drive: "drives" } as const;
const NOUNS: Record<AccountModule, string> = { mail: "compte mail", chat: "service de chat", drive: "drive" };

export const openSpaceDialog = (d: SpaceDialogState) => setState({ spaceDialog: d });

export const COLORS = ["#7c6cff", "#3dd68c", "#f5b83d", "#e5484d", "#4cb3ff", "#ff7ab6"];

const btn = "h-[34px] inline-flex items-center justify-center gap-2 px-3.5 rounded-[8px] font-semibold border border-border bg-surface text-text hover:bg-surface-2 disabled:opacity-40";
const primary = `${btn} border-accent bg-accent text-white hover:bg-accent hover:brightness-110`;
const input = "h-[34px] px-3 rounded-[8px] border border-border bg-bg text-text outline-none focus:border-border-strong min-w-0";

/** Identifiant sûr pour un label de webview (lettres, chiffres). */
const newId = (prefix: string) => prefix + crypto.randomUUID().replace(/-/g, "").slice(0, 10);

function validUrl(u: string): string | null {
  try {
    const url = new URL(/^https?:\/\//i.test(u) ? u : `https://${u}`);
    return url.protocol === "https:" || url.protocol === "http:" ? url.href : null;
  } catch {
    return null;
  }
}

/** Supprime un espace web et ses sous-sites. */
export function removeSpace(id: string) {
  const gone = getState().webSpaces.filter((w) => w.id === id || w.parent === id);
  if (gone.length) trashPut("webspace", gone.find((w) => w.id === id)?.name ?? "Espace", gone).catch((e) => toast(String(e)));
  setState((s) => ({ webSpaces: s.webSpaces.filter((w) => w.id !== id && w.parent !== id) }));
  const v = getState().view;
  if (v.module === "webspaces" && v.sub === id) navigate({ module: "webspaces" });
}

/** Supprime un compte Mail, un service de Chat ou un drive (corbeille 30 jours) ; sa page est fermée. */
export function removeAccount(module: AccountModule, id: string) {
  const s = getState();
  const account = (s[LISTS[module]] as (Linked | Drive)[]).find((x) => x.id === id);
  if (!account) return;
  trashPut("account", account.name, { module, account }).catch((e) => toast(String(e)));
  setState((st) => ({ [LISTS[module]]: (st[LISTS[module]] as (Linked | Drive)[]).filter((x) => x.id !== id) }));
  closeWebSpace(`${module}/${id}`).catch(() => {});
  const v = getState().view;
  if (v.module === module && v.sub === id) navigate({ module });
}

/** Supprime une catégorie : ses espaces restent, hors catégorie. */
export function removeCategory(id: string) {
  const s = getState();
  const category = s.categories.find((c) => c.id === id);
  if (category)
    trashPut("category", category.name, { category, spaces: s.webSpaces.filter((w) => w.category === id).map((w) => w.id) }).catch((e) => toast(String(e)));
  setState((s) => ({
    categories: s.categories.filter((c) => c.id !== id),
    webSpaces: s.webSpaces.map((w) => (w.category === id ? { ...w, category: null } : w)),
  }));
  navigate({ module: "webspaces" });
}

/** Fenêtre d'ajout / modification d'un espace web, d'un sous-site ou d'une catégorie (§6.2, §6.3). */
export default function SpaceDialog() {
  const d = useApp((s) => s.spaceDialog);
  if (!d) return null;
  if (d.kind === "account") return <AccountForm key={d.edit ?? d.module} d={d} />;
  return d.kind === "category" ? <CategoryForm key={d.edit ?? "new"} edit={d.edit} /> : <SpaceForm key={d.edit ?? d.parent ?? "new"} d={d} />;
}

const close = () => setState({ spaceDialog: null });

function Frame({ title, children, onSubmit, ok }: { title: string; children: React.ReactNode; onSubmit: () => void; ok: boolean }) {
  return (
    <div className="fixed inset-0 z-40 grid place-items-center bg-black/50 anim-overlay" onMouseDown={(e) => e.target === e.currentTarget && close()}>
      <form
        role="dialog"
        aria-label={title}
        className="w-[460px] flex flex-col gap-4 p-5 bg-surface border border-border rounded-[10px]"
        onSubmit={(e) => {
          e.preventDefault();
          if (ok) onSubmit();
        }}
        onKeyDown={(e) => e.key === "Escape" && close()}
      >
        <h2 className="text-[17px] font-semibold">{title}</h2>
        <div className="grid grid-cols-[90px_1fr] items-center gap-x-4 gap-y-3">{children}</div>
        <div className="flex justify-end gap-2">
          <button type="button" className={btn} onClick={close}>
            Annuler
          </button>
          <button type="submit" className={primary} disabled={!ok}>
            Enregistrer
          </button>
        </div>
      </form>
    </div>
  );
}

function SpaceForm({ d }: { d: Extract<SpaceDialogState, { kind: "space" }> }) {
  const s = useApp((s) => s);
  const existing = s.webSpaces.find((w) => w.id === d.edit);
  const parent = s.webSpaces.find((w) => w.id === (existing?.parent ?? d.parent));
  const [name, setName] = useState(existing?.name ?? "");
  const [url, setUrl] = useState(existing?.url ?? "");
  const [category, setCategory] = useState(existing?.category ?? d.category ?? null);
  const [profiles, setProfiles] = useState(existing?.profileIds ?? parent?.profileIds ?? [s.activeProfile]);
  const href = validUrl(url.trim());
  const cats = s.categories.filter((c) => c.profileIds.includes(s.activeProfile));

  const save = () => {
    const fields = { name: name.trim(), url: href!, profileIds: profiles };
    if (existing) {
      setState((st) => ({
        // Les sous-sites suivent les profils de leur espace
        webSpaces: st.webSpaces.map((w) =>
          w.id === existing.id ? { ...w, ...fields, category: parent ? null : category } : w.parent === existing.id ? { ...w, profileIds: profiles } : w,
        ),
      }));
      // Adresse changée : la page déjà ouverte est recréée sur la nouvelle
      if (existing.url !== href) closeWebSpace(`webspaces/${existing.id}`).catch(() => {});
    } else {
      const space: WebSpace = {
        id: newId("s"),
        ...fields,
        icon: "globe",
        category: parent ? null : category,
        parent: parent?.id ?? null,
      };
      setState((st) => ({ webSpaces: [...st.webSpaces, space] }));
      navigate({ module: "webspaces", sub: space.id });
    }
    toast(existing ? "Espace modifié" : parent ? `Sous-site ajouté à ${parent.name}` : "Espace ajouté");
    close();
  };

  const title = existing ? `Modifier ${existing.name}` : parent ? `Nouveau sous-site de ${parent.name}` : "Nouvel espace web";
  return (
    <Frame title={title} onSubmit={save} ok={!!name.trim() && !!href && profiles.length > 0}>
      <span className="text-text-2">Nom</span>
      <input className={input} autoFocus maxLength={60} placeholder={parent ? "Moodle" : "Mon site"} value={name} onChange={(e) => setName(e.target.value)} />
      <span className="text-text-2">Adresse</span>
      <input className={input} placeholder="https://…" value={url} onChange={(e) => setUrl(e.target.value)} />
      {!parent && <ProfilePicker value={profiles} onChange={setProfiles} />}
      {!parent && cats.length > 0 && (
        <>
          <span className="text-text-2">Catégorie</span>
          <select className={input} value={category ?? ""} onChange={(e) => setCategory(e.target.value || null)}>
            <option value="">Aucune</option>
            {cats.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))}
          </select>
        </>
      )}
    </Frame>
  );
}

/** Profils où l'élément apparaît (§6.15) : au moins un. */
function ProfilePicker({ value, onChange }: { value: string[]; onChange: (ids: string[]) => void }) {
  const profiles = useApp((s) => s.profiles);
  return (
    <>
      <span className="text-text-2 self-start mt-1.5">Profils</span>
      <div className="flex flex-wrap gap-1.5">
        {profiles.map((p) => {
          const on = value.includes(p.id);
          return (
            <button
              key={p.id}
              type="button"
              aria-pressed={on}
              onClick={() => onChange(on ? value.filter((x) => x !== p.id) : [...value, p.id])}
              className={`h-[30px] inline-flex items-center gap-1.5 px-2.5 rounded-[7px] border text-[13px] font-medium ${
                on ? "border-border-strong bg-surface-2 text-text" : "border-border text-text-3 hover:text-text-2"
              }`}
            >
              <span className="w-2 h-2 rounded-full" style={{ background: p.color }} />
              {p.name}
            </button>
          );
        })}
      </div>
    </>
  );
}

const PLACEHOLDERS: Record<AccountModule, [string, string]> = {
  mail: ["Outlook (entreprise)", "https://outlook.office.com/mail/"],
  chat: ["Teams", "https://teams.microsoft.com/"],
  drive: ["SharePoint", "https://…"],
};

/** Compte Mail, service de Chat (Teams, Slack, WhatsApp Web…) ou drive web : une webview, avec ses profils. */
function AccountForm({ d }: { d: Extract<SpaceDialogState, { kind: "account" }> }) {
  const s = useApp((s) => s);
  const existing = (s[LISTS[d.module]] as (Linked | Drive)[]).find((x) => x.id === d.edit);
  const [name, setName] = useState(existing?.name ?? "");
  const [url, setUrl] = useState(existing?.url ?? "");
  const [profiles, setProfiles] = useState(existing?.profileIds ?? [s.activeProfile]);
  const href = validUrl(url.trim());
  const local = !!existing && "kind" in existing && existing.kind === "local";

  const save = () => {
    const fields = { name: name.trim(), url: href!, profileIds: profiles };
    const key = LISTS[d.module];
    if (existing) {
      setState((st) => ({ [key]: (st[key] as (Linked | Drive)[]).map((x) => (x.id === existing.id ? { ...x, ...fields } : x)) }));
      // Adresse changée : la page déjà ouverte est recréée à la prochaine ouverture
      if (existing.url !== href) closeWebSpace(`${d.module}/${existing.id}`).catch(() => {});
    } else {
      const id = newId(d.module[0]);
      const item: Linked | Drive = d.module === "drive" ? { id, kind: "webview", ...fields } : { id, ...fields };
      setState((st) => ({ [key]: [...(st[key] as (Linked | Drive)[]), item] }));
      navigate({ module: d.module, sub: id });
    }
    toast(existing ? `${existing.name} modifié` : `Nouveau ${NOUNS[d.module]} ajouté`);
    close();
  };

  return (
    <Frame title={existing ? `Modifier ${existing.name}` : `Nouveau ${NOUNS[d.module]}`} onSubmit={save} ok={!!name.trim() && !!href && profiles.length > 0}>
      <span className="text-text-2">Nom</span>
      <input className={input} autoFocus maxLength={60} placeholder={PLACEHOLDERS[d.module][0]} value={name} onChange={(e) => setName(e.target.value)} />
      <span className="text-text-2">{local ? "Site web" : "Adresse"}</span>
      <input className={input} placeholder={PLACEHOLDERS[d.module][1]} value={url} onChange={(e) => setUrl(e.target.value)} />
      <ProfilePicker value={profiles} onChange={setProfiles} />
      {d.module === "mail" && !existing && <p className="col-span-2 text-[12.5px] text-text-3">Chaque compte mail a sa propre session : tu t&apos;y connectes une seule fois.</p>}
    </Frame>
  );
}

function CategoryForm({ edit }: { edit?: string }) {
  const s = useApp((s) => s);
  const existing = s.categories.find((c) => c.id === edit);
  const [name, setName] = useState(existing?.name ?? "");
  const [color, setColor] = useState(existing?.color ?? COLORS[s.categories.length % COLORS.length]);

  const save = () => {
    if (existing) {
      setState((st) => ({ categories: st.categories.map((c) => (c.id === existing.id ? { ...c, name: name.trim(), color } : c)) }));
    } else {
      const cat: Category = { id: newId("c"), name: name.trim(), color, profileIds: [s.activeProfile] };
      setState((st) => ({ categories: [...st.categories, cat] }));
      navigate({ module: "webspaces", sub: `cat:${cat.id}` });
    }
    close();
  };

  return (
    <Frame title={existing ? `Modifier ${existing.name}` : "Nouvelle catégorie"} onSubmit={save} ok={!!name.trim()}>
      <span className="text-text-2">Nom</span>
      <input className={input} autoFocus maxLength={40} placeholder="Cours" value={name} onChange={(e) => setName(e.target.value)} />
      <span className="text-text-2">Couleur</span>
      <div className="flex gap-2">
        {COLORS.map((c) => (
          <button
            key={c}
            type="button"
            aria-label={c}
            onClick={() => setColor(c)}
            className={`w-7 h-7 rounded-full border-2 ${color === c ? "border-text" : "border-transparent"}`}
            style={{ background: c }}
          />
        ))}
      </div>
    </Frame>
  );
}
