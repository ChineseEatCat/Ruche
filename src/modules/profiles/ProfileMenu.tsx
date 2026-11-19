import { Check } from "lucide-react";
import { switchProfile, useApp } from "../../lib/store";
import { namedIcons } from "../registry";

/** Menu de bascule de profil (§6.15), ouvert depuis l'avatar du pied de la barre latérale. */
export default function ProfileMenu({ onClose }: { onClose: () => void }) {
  const profiles = useApp((s) => s.profiles);
  const active = useApp((s) => s.activeProfile);

  return (
    <>
      <div className="fixed inset-0 z-40" onClick={onClose} />
      <div className="absolute z-50 bottom-[66px] left-2.5 w-[236px] p-1 bg-surface border border-border rounded-[10px]">
        <div className="px-2.5 pt-2 pb-1.5 text-[11px] font-semibold uppercase tracking-[.06em] text-text-3">Profil</div>
        {profiles.map((p) => {
          const Icon = namedIcons[p.icon];
          return (
            <button
              key={p.id}
              className="w-full h-9 flex items-center gap-2.5 px-2.5 rounded-[7px] hover:bg-hover text-left"
              onClick={() => {
                switchProfile(p.id);
                onClose();
              }}
            >
              {Icon && <Icon size={16} style={{ color: p.color }} />}
              <span className="flex-1 font-medium">{p.name}</span>
              {p.id === active && <Check size={15} className="text-text-2" />}
            </button>
          );
        })}
        <div className="px-2.5 py-1.5 text-[11px] text-text-3 border-t border-border mt-1">Ctrl+Maj+P pour changer</div>
      </div>
    </>
  );
}
