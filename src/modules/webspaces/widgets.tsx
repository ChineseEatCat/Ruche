import { useMemo } from "react";
import { FolderPlus, Globe } from "lucide-react";
import Badge from "../../components/Badge";
import { forProfile, navigate, useApp, type WidgetSize } from "../../lib/store";
import { openSpaceDialog } from "./SpaceDialog";
import { badgeCounts } from "../notifications/badges";
import { namedIcons } from "../registry";

const COLS: Record<WidgetSize, string> = { small: "grid-cols-1", medium: "grid-cols-2", large: "grid-cols-3" };

const card = "h-[68px] flex items-center gap-3 px-3.5 rounded-[10px] border text-left";

export function WebSpacesWidget({ size }: { size: WidgetSize }) {
  const spaces = useApp((s) => s.webSpaces);
  const profile = useApp((s) => s.activeProfile);
  const s = useApp((s) => s);
  const unread = useMemo(() => badgeCounts(s), [s]);

  return (
    <div className={`grid gap-2.5 ${COLS[size]}`}>
      {forProfile(spaces, profile).filter((w) => !w.parent).map((w) => {
        const Icon = namedIcons[w.icon] ?? Globe;
        const count = unread[`webspaces/${w.id}`];
        return (
          <button
            key={w.id}
            onClick={() => navigate({ module: "webspaces", sub: w.id })}
            className={`${card} bg-surface border-border hover:bg-surface-2 hover:border-border-strong`}
          >
            <div className="w-9 h-9 flex-none rounded-[8px] bg-surface-2 grid place-items-center text-text-2">
              <Icon size={18} />
            </div>
            <div className="flex-1 min-w-0">
              <div className="flex items-center gap-2 font-semibold">
                {w.name}
                {/* Statut : vert = session prête (les webviews arrivent à l'étape 7) */}
                <span className="w-2 h-2 rounded-full bg-green" />
              </div>
              <div className="text-[12.5px] text-text-3 truncate">{new URL(w.url).host}</div>
            </div>
            {count ? <Badge kind="red">{count}</Badge> : null}
          </button>
        );
      })}
      <button
        onClick={() => openSpaceDialog({ kind: "category" })}
        className={`${card} border-dashed border-border text-text-3 hover:text-text-2 hover:border-border-strong`}
      >
        <FolderPlus size={18} />
        <span className="font-medium">Nouvelle catégorie</span>
      </button>
    </div>
  );
}
