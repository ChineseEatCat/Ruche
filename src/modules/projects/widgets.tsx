import { FolderGit2, Play, Square } from "lucide-react";
import Empty from "../../components/Empty";
import { navigate, useApp } from "../../lib/store";
import { ago, launchProject, npmRunning, profileProjects, recentProjects, stopProject } from "./projects";

/** Derniers projets lancés du profil, avec « Lancer le projet ». */
export function RecentProjectsWidget() {
  const s = useApp((s) => s);
  // Jamais lancés : on montre quand même les projets du profil
  const projects = (recentProjects(s).length ? recentProjects(s) : profileProjects(s)).slice(0, 5);
  if (!projects.length) {
    return <Empty action={{ label: "Ajouter un projet", run: () => navigate({ module: "projects" }) }}>Aucun projet dans ce profil.</Empty>;
  }
  return (
    <div className="flex flex-col -mx-2">
      {projects.map((p) => (
        <div key={p.id} className="h-10 flex items-center gap-3 px-2 rounded-[7px] hover:bg-hover">
          <FolderGit2 size={16} className="text-text-2 flex-none" />
          <button className="flex-1 min-w-0 text-left font-medium truncate" onClick={() => navigate({ module: "projects", sub: p.id })}>
            {p.name}
          </button>
          {npmRunning(s, p.id) ? (
            <span className="flex items-center gap-1.5 text-[12.5px] text-text-3 whitespace-nowrap">
              <span className="w-2 h-2 rounded-full bg-green" />
              En marche
            </span>
          ) : (
            p.lastOpened && <span className="text-[12.5px] text-text-3 whitespace-nowrap">{ago(p.lastOpened)}</span>
          )}
          <button
            title={npmRunning(s, p.id) ? `Arrêter ${p.name}` : `Lancer ${p.name}`}
            onClick={() => (npmRunning(s, p.id) ? stopProject(p.id) : launchProject(p))}
            className="w-7 h-7 rounded-[6px] grid place-items-center text-text-2 hover:bg-surface-2 hover:text-text"
          >
            {npmRunning(s, p.id) ? <Square size={12} /> : <Play size={13} />}
          </button>
        </div>
      ))}
    </div>
  );
}
