import { useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ExternalLink, LayoutGrid, List, Package, Wrench } from "lucide-react";
import { tools, type Tool } from "../../data/tools";
import { toast } from "../../lib/store";
import DevTools from "./DevTools";

const pill = "text-[11.5px] font-semibold px-2 py-[3px] rounded-[6px] border whitespace-nowrap";
const categoryPill = `${pill} bg-surface-2 text-text-2 border-border`;
const freePill = `${pill} text-yellow bg-yellow/10 border-yellow/25`;

const tab = "h-[34px] flex items-center gap-2 px-3.5 rounded-[8px] border font-medium";

const open = (t: Tool) => openUrl(t.url).catch(() => toast(`Impossible d'ouvrir ${t.url}`));

/** Boîte à outils : outils de dev intégrés (rien à installer), et catalogue de logiciels (§6.5). */
export default function ToolsView() {
  const [mode, setMode] = useState<"list" | "grid">("list");
  const [page, setPage] = useState<"dev" | "catalog">("dev");
  const pageTab = (value: typeof page, label: string, Icon: typeof Wrench) => (
    <button
      aria-pressed={page === value}
      onClick={() => setPage(value)}
      className={`${tab} ${page === value ? "bg-surface-2 text-text border-border-strong" : "border-border text-text-2 hover:text-text"}`}
    >
      <Icon size={15} />
      {label}
    </button>
  );

  return (
    <>
      <div className="flex items-center gap-2 mb-4">
        {pageTab("dev", "Outils intégrés", Wrench)}
        {pageTab("catalog", "Logiciels", Package)}
        <div className="flex-1" />
        {page === "catalog" && (
          [
            { value: "list", label: "Liste", Icon: List },
            { value: "grid", label: "Grille", Icon: LayoutGrid },
          ] as const
        ).map(({ value, label, Icon }) => (
          <button
            key={value}
            aria-pressed={mode === value}
            onClick={() => setMode(value)}
            className={`${tab} ${mode === value ? "bg-surface-2 text-text border-border-strong" : "border-border text-text-2 hover:text-text"}`}
          >
            <Icon size={15} />
            {label}
          </button>
        ))}
      </div>

      {page === "dev" ? (
        <DevTools />
      ) : mode === "list" ? (
        <div className="-mx-3">
          {tools.map((t) => (
            <button
              key={t.name}
              onClick={() => open(t)}
              title={t.url}
              className="group w-full h-[52px] flex items-center gap-3.5 px-3 border-b border-border hover:bg-hover text-left"
            >
              <span className="w-40 flex-none font-semibold truncate">{t.name}</span>
              <span className="flex-1 min-w-0 truncate text-text-2">{t.description}</span>
              <span className={categoryPill}>{t.category}</span>
              {t.studentFree && <span className={freePill}>Gratuit étudiant</span>}
              <ExternalLink size={14} className="flex-none text-text-3 opacity-0 group-hover:opacity-100" />
            </button>
          ))}
        </div>
      ) : (
        <div className="grid gap-3.5 grid-cols-[repeat(auto-fill,minmax(240px,1fr))]">
          {tools.map((t) => (
            <button
              key={t.name}
              onClick={() => open(t)}
              title={t.url}
              className="group relative flex flex-col items-start gap-2 p-3.5 rounded-[10px] bg-surface border border-border hover:bg-surface-2 hover:border-border-strong text-left"
            >
              <div className="w-full flex items-center gap-2">
                <span className="flex-1 font-semibold truncate">{t.name}</span>
                <ExternalLink size={14} className="text-text-3 opacity-0 group-hover:opacity-100" />
              </div>
              <p className="flex-1 text-[13px] text-text-2">{t.description}</p>
              <div className="flex flex-wrap gap-1.5">
                <span className={categoryPill}>{t.category}</span>
                {t.studentFree && <span className={freePill}>Gratuit étudiant</span>}
              </div>
            </button>
          ))}
        </div>
      )}
    </>
  );
}
