import { useState } from "react";
import { DndContext, PointerSensor, closestCenter, useSensor, useSensors, type DragEndEvent } from "@dnd-kit/core";
import { SortableContext, arrayMove, rectSortingStrategy, useSortable } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import { Check, EyeOff, GripVertical, MoreHorizontal, Plus } from "lucide-react";
import { getState, setState, useApp, type LayoutItem, type WidgetSize } from "../../lib/store";
import { availableWidgets, homeLayout, type WidgetDef } from "../registry";

const SPAN: Record<WidgetSize, string> = { small: "col-span-2", medium: "col-span-3", large: "col-span-6" };
const SIZES: { value: WidgetSize; label: string }[] = [
  { value: "small", label: "Petit" },
  { value: "medium", label: "Moyen" },
  { value: "large", label: "Large" },
];

const iconBtn = "w-7 h-7 rounded-[6px] grid place-items-center text-text-3 hover:bg-hover hover:text-text";
const menu = "absolute z-50 p-1 bg-surface border border-border rounded-[10px] min-w-[180px]";
const menuItem = "w-full h-8 flex items-center gap-2.5 px-2.5 rounded-[6px] hover:bg-hover text-left";

/** Enregistre la disposition du profil actif, en gardant les blocs des modules désactivés. */
function saveLayout(visible: LayoutItem[]) {
  const s = getState();
  const available = availableWidgets(s);
  const kept = (s.homeLayouts[s.activeProfile] ?? []).filter((l) => !available.some((w) => w.id === l.widget));
  setState({ homeLayouts: { ...s.homeLayouts, [s.activeProfile]: [...visible, ...kept] } });
}

function Dropdown({ onClose, className, children }: { onClose: () => void; className: string; children: React.ReactNode }) {
  return (
    <>
      <div className="fixed inset-0 z-40" onClick={onClose} />
      <div className={`${menu} ${className}`} onClick={onClose}>
        {children}
      </div>
    </>
  );
}

function WidgetCard({ item, def, layout }: { item: LayoutItem; def: WidgetDef; layout: LayoutItem[] }) {
  const { attributes, listeners, setNodeRef, setActivatorNodeRef, transform, transition, isDragging } = useSortable({
    id: item.widget,
  });
  const [open, setOpen] = useState(false);
  const Icon = def.icon;
  const Content = def.component;

  const setSize = (size: WidgetSize) => saveLayout(layout.map((l) => (l.widget === item.widget ? { ...l, size } : l)));
  const hide = () => saveLayout(layout.filter((l) => l.widget !== item.widget));

  return (
    <section
      ref={setNodeRef}
      style={{ transform: CSS.Translate.toString(transform), transition }}
      className={`group relative ${SPAN[item.size]} bg-surface border border-border rounded-[10px] p-4 ${
        isDragging ? "z-10 opacity-80 border-border-strong" : ""
      }`}
    >
      <header className="flex items-center gap-2 mb-3 h-7">
        <Icon size={16} className="text-text-2" />
        <h2 className="flex-1 font-semibold truncate">{def.name}</h2>
        <div className={`flex gap-0.5 ${open ? "" : "opacity-0 group-hover:opacity-100 focus-within:opacity-100"}`}>
          <button
            ref={setActivatorNodeRef}
            {...attributes}
            {...listeners}
            className={`${iconBtn} cursor-grab active:cursor-grabbing`}
            title="Déplacer"
            aria-label={`Déplacer le bloc ${def.name}`}
          >
            <GripVertical size={15} />
          </button>
          <button className={iconBtn} title="Options du bloc" onClick={() => setOpen(true)}>
            <MoreHorizontal size={15} />
          </button>
        </div>
      </header>

      {open && (
        <Dropdown onClose={() => setOpen(false)} className="top-12 right-3">
          <div className="px-2.5 pt-1.5 pb-1 text-[11px] font-semibold uppercase tracking-[.06em] text-text-3">Taille</div>
          {SIZES.map((s) => (
            <button key={s.value} className={menuItem} onClick={() => setSize(s.value)}>
              <span className="flex-1">{s.label}</span>
              {item.size === s.value && <Check size={14} className="text-text-2" />}
            </button>
          ))}
          <div className="h-px bg-border my-1" />
          <button className={menuItem} onClick={hide}>
            <EyeOff size={14} className="text-text-2" />
            Masquer le bloc
          </button>
        </Dropdown>
      )}

      <Content size={item.size} />
    </section>
  );
}

export default function HomeView() {
  const s = useApp((s) => s);
  const [adding, setAdding] = useState(false);
  const sensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 5 } }));

  const layout = homeLayout(s);
  const available = availableWidgets(s);
  const hidden = available.filter((w) => !layout.some((l) => l.widget === w.id));

  const onDragEnd = ({ active, over }: DragEndEvent) => {
    if (!over || active.id === over.id) return;
    const from = layout.findIndex((l) => l.widget === active.id);
    const to = layout.findIndex((l) => l.widget === over.id);
    saveLayout(arrayMove(layout, from, to));
  };

  return (
    <>
      <div className="flex items-end gap-4">
        <div className="flex-1">
          <h1 className="text-[26px] font-bold tracking-[-0.02em]">{s.user.name ? `Bonjour ${s.user.name}` : "Bonjour"}</h1>
          <p className="text-text-2 mt-1">Tout ce qu'il te faut pour les cours et l'alternance, au même endroit.</p>
        </div>
        <div className="relative">
          <button
            disabled={!hidden.length}
            title={hidden.length ? undefined : "Tous les blocs sont affichés"}
            onClick={() => setAdding(true)}
            className="h-[34px] inline-flex items-center gap-2 px-3.5 rounded-[8px] font-semibold border border-border bg-surface hover:bg-surface-2 disabled:opacity-50 disabled:pointer-events-none"
          >
            <Plus size={15} />
            Ajouter un bloc
          </button>
          {adding && (
            <Dropdown onClose={() => setAdding(false)} className="top-10 right-0">
              {hidden.map((w) => {
                const Icon = w.icon;
                return (
                  <button key={w.id} className={menuItem} onClick={() => saveLayout([...layout, { widget: w.id, size: w.defaultSize }])}>
                    <Icon size={14} className="text-text-2" />
                    {w.name}
                  </button>
                );
              })}
            </Dropdown>
          )}
        </div>
      </div>

      <DndContext sensors={sensors} collisionDetection={closestCenter} onDragEnd={onDragEnd}>
        <SortableContext items={layout.map((l) => l.widget)} strategy={rectSortingStrategy}>
          <div className="grid grid-cols-6 gap-4 mt-6">
            {layout.map((item) => (
              <WidgetCard key={item.widget} item={item} def={available.find((w) => w.id === item.widget)!} layout={layout} />
            ))}
          </div>
        </SortableContext>
      </DndContext>

      {!layout.length && <p className="mt-6 text-text-3">Aucun bloc affiché. Utilise « Ajouter un bloc ».</p>}
    </>
  );
}
