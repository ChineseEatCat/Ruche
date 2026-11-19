import { useState } from "react";
import { trashPut } from "../../lib/features";
import { getState, navigate, setState, toast, useApp, type Category, type WebSpace } from "../../lib/store";

/** Fenêtre ouverte : espace web (nouveau, sous-site d'un espace, ou modification) ou catégorie. */
export type SpaceDialogState =
  | { kind: "space"; edit?: string; parent?: string; category?: string }
  | { kind: "category"; edit?: string };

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
  const href = validUrl(url.trim());
  const cats = s.categories.filter((c) => c.profileIds.includes(s.activeProfile));

  const save = () => {
    const fields = { name: name.trim(), url: href! };
    if (existing) {
      setState((st) => ({ webSpaces: st.webSpaces.map((w) => (w.id === existing.id ? { ...w, ...fields, category: parent ? null : category } : w)) }));
    } else {
      const space: WebSpace = {
        id: newId("s"),
        ...fields,
        icon: "globe",
        category: parent ? null : category,
        parent: parent?.id ?? null,
        profileIds: parent?.profileIds ?? [s.activeProfile],
      };
      setState((st) => ({ webSpaces: [...st.webSpaces, space] }));
      navigate({ module: "webspaces", sub: space.id });
    }
    toast(existing ? "Espace modifié" : parent ? `Sous-site ajouté à ${parent.name}` : "Espace ajouté");
    close();
  };

  const title = existing ? `Modifier ${existing.name}` : parent ? `Nouveau sous-site de ${parent.name}` : "Nouvel espace web";
  return (
    <Frame title={title} onSubmit={save} ok={!!name.trim() && !!href}>
      <span className="text-text-2">Nom</span>
      <input className={input} autoFocus maxLength={60} placeholder={parent ? "Moodle" : "Mon site"} value={name} onChange={(e) => setName(e.target.value)} />
      <span className="text-text-2">Adresse</span>
      <input className={input} placeholder="https://…" value={url} onChange={(e) => setUrl(e.target.value)} />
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
