import { Play, Star } from "lucide-react";
import type { InstalledApp } from "../../lib/tauri";
import { launch, toggleFavorite, useAppIcon } from "./apps";

/** Icône réelle de l'exe, sinon initiales sur fond neutre. */
export function AppIcon({ app, size }: { app: InstalledApp; size: number }) {
  const url = useAppIcon(app.id);
  if (url) return <img src={url} width={size} height={size} className="flex-none object-contain" alt="" />;
  return (
    <span
      style={{ width: size, height: size, fontSize: size * 0.36 }}
      className="flex-none rounded-[5px] bg-surface-2 border border-border grid place-items-center font-bold text-text-2"
    >
      {app.name.slice(0, 2).toUpperCase()}
    </span>
  );
}

/** Carte d'application : clic = lancer, étoile = favori. */
export function AppCard({ app, favorite }: { app: InstalledApp; favorite: boolean }) {
  return (
    <div
      role="button"
      tabIndex={0}
      onClick={() => launch(app)}
      onKeyDown={(e) => e.key === "Enter" && launch(app)}
      title={app.path}
      className="group relative flex flex-col gap-3 p-3.5 rounded-[10px] bg-surface border border-border hover:bg-surface-2 hover:border-border-strong cursor-pointer"
    >
      <AppIcon app={app} size={42} />
      <div className="min-w-0 pr-2">
        <div className="font-semibold truncate">{app.name}</div>
        <div className="text-[12.5px] text-text-3 truncate mt-0.5">{app.exe || "Application Windows"}</div>
      </div>
      <button
        onClick={(e) => {
          e.stopPropagation();
          toggleFavorite(app.id);
        }}
        title={favorite ? "Retirer des favoris" : "Ajouter aux favoris"}
        aria-pressed={favorite}
        className={`absolute top-2.5 right-2.5 w-7 h-7 rounded-[6px] grid place-items-center hover:bg-hover ${
          favorite ? "text-yellow" : "text-text-3 hover:text-text opacity-0 group-hover:opacity-100 focus:opacity-100"
        }`}
      >
        <Star size={15} fill={favorite ? "currentColor" : "none"} />
      </button>
      <span className="absolute bottom-3 right-3 pl-2.5 flex items-center gap-1.5 text-[12.5px] font-semibold text-text-2 bg-surface-2 opacity-0 group-hover:opacity-100">
        <Play size={13} />
        Lancer
      </span>
    </div>
  );
}
