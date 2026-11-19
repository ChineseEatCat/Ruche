import { getState } from "../lib/store";
import type { ModuleDef } from "../modules/registry";

/** Vue vide d'un module pas encore développé. */
export default function Placeholder({ module, sub }: { module: ModuleDef; sub?: string }) {
  const child = sub ? module.children?.(getState()).find((c) => c.id === sub) : undefined;
  const Icon = child?.icon ?? module.icon;
  return (
    <div className="h-full grid place-items-center">
      <div className="flex flex-col items-center gap-3 text-center">
        <div className="w-12 h-12 rounded-[10px] bg-surface border border-border grid place-items-center text-text-2">
          <Icon size={22} />
        </div>
        <h1 className="text-[26px] font-bold tracking-[-0.02em]">{child?.name ?? module.name}</h1>
        <p className="text-text-3">Ce module arrive bientôt.</p>
      </div>
    </div>
  );
}
