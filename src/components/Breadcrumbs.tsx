import { Fragment } from "react";
import { ChevronRight } from "lucide-react";
import { navigate, useApp } from "../lib/store";
import { moduleById, navSections, sameView, type NavEntry } from "../modules/registry";

/** Chemin vers l'entrée de la vue active dans la barre latérale. */
function findPath(entries: NavEntry[], view: object, path: NavEntry[] = []): NavEntry[] | null {
  for (const e of entries) {
    if (sameView(e.view, view as NavEntry["view"])) return [...path, e];
    const found = e.children && findPath(e.children, view, [...path, e]);
    if (found) return found;
  }
  return null;
}

/** Fil d'Ariane : Section > … > Icône + Page courante. */
export default function Breadcrumbs() {
  const s = useApp((s) => s);
  let parents: { label: string; entry?: NavEntry }[] = [];
  let current: NavEntry | undefined;

  for (const sec of navSections(s)) {
    const path = findPath(sec.entries, s.view);
    if (path) {
      current = path.pop();
      parents = [{ label: sec.label }, ...path.map((p) => ({ label: p.label, entry: p }))];
      break;
    }
  }
  if (!current) {
    const m = moduleById(s.view.module);
    if (m) current = { key: m.id, label: m.name, icon: m.icon };
  }
  const Icon = current?.icon;

  return (
    <div data-tauri-drag-region className="min-w-[220px] flex items-center gap-2 text-[14.5px] text-text-2 whitespace-nowrap">
      {parents.map((p, i) => {
        // Parent qui mène quelque part (module, compte…) : cliquable. La section seule ne l'est pas.
        const go = p.entry?.view ? () => navigate(p.entry!.view!) : p.entry?.onClick;
        return (
          <Fragment key={i}>
            {go ? (
              <button onClick={go} className="rounded-[5px] px-1 -mx-1 hover:text-text hover:bg-hover">
                {p.label}
              </button>
            ) : (
              <span>{p.label}</span>
            )}
            <ChevronRight size={15} className="text-text-3" />
          </Fragment>
        );
      })}
      {current && (
        <span className="flex items-center gap-2 text-text font-semibold">
          {Icon && <Icon size={16} />}
          {current.label}
        </span>
      )}
    </div>
  );
}
