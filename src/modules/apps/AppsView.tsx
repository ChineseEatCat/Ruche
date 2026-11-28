import { useMemo, useState } from "react";
import { DndContext, PointerSensor, closestCenter, useSensor, useSensors, type DragEndEvent } from "@dnd-kit/core";
import { SortableContext, rectSortingStrategy, useSortable } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import { LayoutGrid, Plus, RefreshCw, Search, Star } from "lucide-react";
import { useApp } from "../../lib/store";
import type { InstalledApp } from "../../lib/tauri";
import { addExe, favoriteIds, moveFavorite, scanApps } from "./apps";
import { AppCard } from "./AppCard";

/** Favori déplaçable ; un simple clic lance toujours l'application (glisser à partir de 5 px). */
function SortableApp({ app }: { app: InstalledApp }) {
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({ id: app.id });
  return (
    <div
      ref={setNodeRef}
      style={{ transform: CSS.Translate.toString(transform), transition }}
      className={isDragging ? "relative z-10 opacity-80" : undefined}
      {...attributes}
      {...listeners}
    >
      <AppCard app={app} favorite />
    </div>
  );
}

const norm = (t: string) => t.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase();
const tab = "h-[34px] flex items-center gap-2 px-3.5 rounded-[8px] border font-medium";
const btn = "h-[34px] inline-flex items-center gap-2 px-3.5 rounded-[8px] font-semibold border";

/** Toutes les applications (§6.4) : onglets Favoris / Toutes, scan du menu Démarrer, ajout d'un .exe. */
export default function AppsView() {
  const s = useApp((s) => s);
  const favIds = favoriteIds(s);
  const [mode, setMode] = useState<"favorites" | "all">(favIds.length ? "favorites" : "all");
  const [q, setQ] = useState("");
  const [scanning, setScanning] = useState(false);
  const sensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 5 } }));
  const sortable = mode === "favorites" && !q.trim();
  const onDragEnd = ({ active, over }: DragEndEvent) => over && moveFavorite(String(active.id), String(over.id));

  const list = useMemo(() => {
    const apps = s.installedApps ?? [];
    const base = mode === "favorites" ? favIds.flatMap((id) => apps.find((a) => a.id === id) ?? []) : apps;
    const query = norm(q.trim());
    return query ? base.filter((a) => norm(`${a.name} ${a.exe}`).includes(query)) : base;
  }, [s.installedApps, favIds, mode, q]);

  const scan = async () => {
    setScanning(true);
    await scanApps().finally(() => setScanning(false));
  };

  return (
    <>
      <div className="flex items-center gap-2 mb-5">
        {(
          [
            { value: "favorites", label: "Favoris", Icon: Star },
            { value: "all", label: "Toutes", Icon: LayoutGrid },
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
        <label className="ml-2 h-[34px] w-[220px] flex items-center gap-2 px-3 rounded-[8px] border border-border bg-surface text-text-3 focus-within:border-border-strong">
          <Search size={14} />
          <input
            value={q}
            onChange={(e) => setQ(e.target.value)}
            placeholder="Filtrer…"
            className="flex-1 min-w-0 bg-transparent outline-none text-text placeholder:text-text-3"
          />
        </label>
        <span className="flex-1" />
        <button onClick={scan} disabled={scanning} className={`${btn} border-border bg-surface hover:bg-surface-2 disabled:opacity-60`}>
          <RefreshCw size={15} className={scanning ? "animate-spin" : ""} />
          Analyser le menu Démarrer
        </button>
        <button onClick={addExe} className={`${btn} border-accent bg-accent text-white hover:brightness-110`}>
          <Plus size={15} />
          Ajouter un .exe
        </button>
      </div>

      {s.installedApps === null ? (
        <p className="text-text-3">Chargement des applications…</p>
      ) : list.length === 0 ? (
        <p className="text-text-3">
          {q
            ? "Aucune application ne correspond."
            : mode === "favorites"
              ? "Aucun favori dans ce profil. Clique sur l'étoile d'une application dans « Toutes »."
              : "Aucune application trouvée. Lance une analyse du menu Démarrer."}
        </p>
      ) : sortable ? (
        <>
          <p className="-mt-2 mb-3 text-[13px] text-text-3">Glisse les cartes pour changer l'ordre des favoris (barre latérale, accueil, zone de notification).</p>
          <DndContext sensors={sensors} collisionDetection={closestCenter} onDragEnd={onDragEnd}>
            <SortableContext items={list.map((a) => a.id)} strategy={rectSortingStrategy}>
              <div className="grid gap-3.5 grid-cols-[repeat(auto-fill,minmax(170px,1fr))]">
                {list.map((a) => (
                  <SortableApp key={a.id} app={a} />
                ))}
              </div>
            </SortableContext>
          </DndContext>
        </>
      ) : (
        <div className="grid gap-3.5 grid-cols-[repeat(auto-fill,minmax(170px,1fr))]">
          {list.map((a) => (
            <AppCard key={a.id} app={a} favorite={favIds.includes(a.id)} />
          ))}
        </div>
      )}
    </>
  );
}
