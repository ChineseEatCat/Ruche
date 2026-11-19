import Empty from "../../components/Empty";
import { navigate, useApp, type WidgetSize } from "../../lib/store";
import { favoriteApps } from "./apps";
import { AppCard } from "./AppCard";

const COLS: Record<WidgetSize, string> = {
  small: "grid-cols-1",
  medium: "grid-cols-2",
  large: "grid-cols-[repeat(auto-fill,minmax(170px,1fr))]",
};

export function FavoriteAppsWidget({ size }: { size: WidgetSize }) {
  const s = useApp((s) => s);
  const apps = favoriteApps(s);
  if (!apps.length) {
    return (
      <Empty action={{ label: "Voir toutes les applications", run: () => navigate({ module: "apps" }) }}>
        Aucune application favorite dans ce profil.
      </Empty>
    );
  }
  return (
    <div className={`grid gap-3 ${COLS[size]}`}>
      {apps.map((a) => (
        <AppCard key={a.id} app={a} favorite />
      ))}
    </div>
  );
}
