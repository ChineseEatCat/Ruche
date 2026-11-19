import { useEffect, useMemo, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Archive, CircleDot, Copy, Download, ExternalLink, FolderGit2, GitBranch, GitFork, GitPullRequest, Globe, Lock, Search, Star, X } from "lucide-react";
import { navigate, toast, useApp } from "../../lib/store";
import { ago, loadProjects } from "../projects/projects";
import { githubRepoDetail, githubRepos, projectClone, projectsGithub, type GhRepo, type GhRepoDetail } from "./github";

const btn =
  "h-[30px] inline-flex items-center gap-1.5 px-2.5 rounded-[7px] text-[13px] font-medium border border-border bg-surface text-text hover:bg-surface-2 disabled:opacity-40 disabled:pointer-events-none";
const iconBtn = "w-[30px] h-[30px] rounded-[7px] grid place-items-center text-text-3 hover:bg-surface-2 hover:text-text flex-none";
const seg = (on: boolean) => `h-[30px] px-3 rounded-[7px] border text-[13px] font-medium ${on ? "border-border-strong bg-surface-2 text-text" : "border-border text-text-2 hover:bg-hover"}`;
const since = (iso: string) => ago(Date.parse(iso) / 1000);

/** Couleurs des langages les plus courants (repli : gris). */
const LANG_COLORS: Record<string, string> = {
  TypeScript: "#3178c6", JavaScript: "#f1e05a", PHP: "#4f5d95", Rust: "#dea584", Python: "#3572a5", Java: "#b07219", "C#": "#178600",
  C: "#555555", "C++": "#f34b7d", Go: "#00add8", HTML: "#e34c26", CSS: "#663399", SCSS: "#c6538c", Vue: "#41b883", Twig: "#c1d026",
  Shell: "#89e051", PowerShell: "#012456", Kotlin: "#a97bff", Dart: "#00b4ab", Svelte: "#ff3e00", Blade: "#f7523f", SQL: "#e38c00",
};
const langColor = (l: string) => LANG_COLORS[l] ?? "#8b8b93";

type Filter = "all" | "mine" | "private" | "forks" | "archived";
const FILTERS: [Filter, string][] = [
  ["all", "Tous"],
  ["mine", "Les miens"],
  ["private", "Privés"],
  ["forks", "Forks"],
  ["archived", "Archivés"],
];
type Sort = "pushed" | "name" | "stars";

const copy = (text: string) => navigator.clipboard.writeText(text).then(() => toast("Adresse de clonage copiée"), () => toast("Copie impossible"));

/** Ouvrir le projet relié, ou cloner le dépôt puis le relier. */
function useLinks() {
  const profile = useApp((s) => s.activeProfile);
  const projectCount = useApp((s) => s.projects.length);
  const [links, setLinks] = useState<Map<string, string>>(new Map());
  const [cloning, setCloning] = useState<string | null>(null);
  useEffect(() => {
    projectsGithub().then((l) => setLinks(new Map(l)), () => {});
  }, [projectCount]);
  const clone = (repo: string) => {
    setCloning(repo);
    projectClone(profile, repo)
      .then(async (p) => {
        if (!p) return;
        await loadProjects();
        toast(`${repo} cloné et relié`);
        navigate({ module: "projects", sub: p.id });
      })
      .catch((e) => toast(String(e)))
      .finally(() => setCloning(null));
  };
  return { project: (repo: string) => links.get(repo.toLowerCase()), clone, cloning };
}

function Actions({ r, links }: { r: GhRepo; links: ReturnType<typeof useLinks> }) {
  const project = links.project(r.name);
  return (
    <div className="flex items-center gap-1" onClick={(e) => e.stopPropagation()}>
      {project ? (
        <button className={btn} onClick={() => navigate({ module: "projects", sub: project })}>
          <FolderGit2 size={14} />
          Ouvrir le projet
        </button>
      ) : (
        <button className={btn} disabled={!!links.cloning} onClick={() => links.clone(r.name)} title="Cloner dans un dossier et le relier comme projet">
          <Download size={14} />
          {links.cloning === r.name ? "Clonage…" : "Cloner"}
        </button>
      )}
      <button className={iconBtn} title="Copier l'adresse de clonage (HTTPS)" onClick={() => copy(`https://github.com/${r.name}.git`)}>
        <Copy size={14} />
      </button>
      <button className={iconBtn} title="Ouvrir sur GitHub" onClick={() => openUrl(r.url)}>
        <ExternalLink size={14} />
      </button>
    </div>
  );
}

function Badges({ r }: { r: GhRepo }) {
  const tag = "inline-flex items-center gap-1 px-1.5 py-0.5 rounded-[5px] border border-border text-[11px] font-medium text-text-2";
  return (
    <>
      {r.private && (
        <span className={tag}>
          <Lock size={10} />
          Privé
        </span>
      )}
      {r.fork && (
        <span className={tag}>
          <GitFork size={10} />
          Fork
        </span>
      )}
      {r.archived && (
        <span className={`${tag} text-yellow border-yellow/30`}>
          <Archive size={10} />
          Archivé
        </span>
      )}
    </>
  );
}

function Stats({ r }: { r: GhRepo }) {
  return (
    <div className="flex items-center gap-3.5 text-[12.5px] text-text-3">
      {r.language && (
        <span className="flex items-center gap-1.5">
          <span className="w-2.5 h-2.5 rounded-full" style={{ background: langColor(r.language) }} />
          {r.language}
        </span>
      )}
      {r.stars > 0 && (
        <span className="flex items-center gap-1" title="Étoiles">
          <Star size={12} />
          {r.stars}
        </span>
      )}
      {r.forks > 0 && (
        <span className="flex items-center gap-1" title="Forks">
          <GitFork size={12} />
          {r.forks}
        </span>
      )}
      <span className="ml-auto">{since(r.updated)}</span>
    </div>
  );
}

function RepoCard({ r, selected, select, links }: { r: GhRepo; selected: boolean; select: () => void; links: ReturnType<typeof useLinks> }) {
  const [owner, name] = r.name.split("/");
  return (
    <div
      onClick={select}
      className={`flex flex-col gap-2.5 p-3.5 rounded-[10px] border cursor-pointer ${
        selected ? "bg-surface-2 border-accent" : "bg-surface border-border hover:bg-surface-2 hover:border-border-strong"
      } ${r.archived ? "opacity-70" : ""}`}
    >
      <div className="flex items-start gap-2 min-w-0">
        <div className="flex-1 min-w-0">
          <div className="truncate">
            <span className="text-text-3">{owner}/</span>
            <span className="font-semibold">{name}</span>
          </div>
          <div className="flex flex-wrap gap-1 mt-1">
            <Badges r={r} />
          </div>
        </div>
      </div>
      <p className="text-[13px] text-text-2 line-clamp-2 min-h-[2lh]">{r.description || <span className="text-text-3">Pas de description.</span>}</p>
      {!!r.topics.length && (
        <div className="flex flex-wrap gap-1">
          {r.topics.slice(0, 4).map((t) => (
            <span key={t} className="px-2 py-0.5 rounded-full bg-accent-soft text-accent text-[11.5px] font-medium">
              {t}
            </span>
          ))}
        </div>
      )}
      <Stats r={r} />
      <Actions r={r} links={links} />
    </div>
  );
}

/** Panneau de détail : langages, derniers commits, pull requests et issues ouvertes. */
function Detail({ r, close, links }: { r: GhRepo; close: () => void; links: ReturnType<typeof useLinks> }) {
  const [d, setD] = useState<GhRepoDetail | null>(null);
  useEffect(() => {
    setD(null);
    githubRepoDetail(r.name).then(setD, (e) => toast(String(e)));
  }, [r.name]);
  const total = d?.languages.reduce((n, l) => n + l[1], 0) ?? 0;
  const pulls = d?.pulls ?? 0;
  const issues = Math.max(0, r.issues - pulls);
  const stat = "flex flex-col items-start gap-0.5 p-2.5 rounded-[8px] bg-bg border border-border hover:border-border-strong";
  return (
    <aside className="w-[380px] flex-none sticky top-0 self-start max-h-[calc(100vh-140px)] overflow-auto flex flex-col gap-4 p-4 rounded-[10px] border border-border bg-surface">
      <div className="flex items-start gap-2">
        <div className="flex-1 min-w-0">
          <div className="font-semibold text-[16px] break-all">{r.name}</div>
          <div className="flex flex-wrap gap-1 mt-1">
            <Badges r={r} />
          </div>
        </div>
        <button className={iconBtn} title="Fermer" onClick={close}>
          <X size={15} />
        </button>
      </div>
      {r.description && <p className="text-text-2 text-[13.5px]">{r.description}</p>}
      {r.homepage && (
        <button className="self-start flex items-center gap-1.5 text-[13px] text-accent hover:underline" onClick={() => openUrl(r.homepage)}>
          <Globe size={13} />
          {r.homepage.replace(/^https?:\/\//, "")}
        </button>
      )}
      <Actions r={r} links={links} />

      <div className="grid grid-cols-3 gap-2 text-[12px] text-text-3">
        <button className={stat} onClick={() => openUrl(`${r.url}/pulls`)}>
          <GitPullRequest size={14} className="text-text-2" />
          <span className="text-text text-[15px] font-semibold">{d ? pulls : "…"}</span>
          Pull requests
        </button>
        <button className={stat} onClick={() => openUrl(`${r.url}/issues`)}>
          <CircleDot size={14} className="text-text-2" />
          <span className="text-text text-[15px] font-semibold">{d ? issues : "…"}</span>
          Issues
        </button>
        <button className={stat} onClick={() => openUrl(`${r.url}/branches`)}>
          <GitBranch size={14} className="text-text-2" />
          <span className="text-text text-[13px] font-semibold truncate max-w-full">{r.branch}</span>
          Branches
        </button>
      </div>

      {total > 0 && (
        <div className="flex flex-col gap-2">
          <div className="flex h-2 rounded-full overflow-hidden">
            {d!.languages.map(([l, n]) => (
              <span key={l} style={{ width: `${(n / total) * 100}%`, background: langColor(l) }} title={l} />
            ))}
          </div>
          <div className="flex flex-wrap gap-x-3 gap-y-1 text-[12px] text-text-2">
            {d!.languages.slice(0, 6).map(([l, n]) => (
              <span key={l} className="flex items-center gap-1.5">
                <span className="w-2 h-2 rounded-full" style={{ background: langColor(l) }} />
                {l} <span className="text-text-3">{((n / total) * 100).toFixed(1)} %</span>
              </span>
            ))}
          </div>
        </div>
      )}

      <div className="flex flex-col gap-1">
        <span className="text-[11px] font-semibold uppercase tracking-[.06em] text-text-3">Derniers commits</span>
        {!d ? (
          <p className="text-text-3 text-[13px]">Chargement…</p>
        ) : !d.commits.length ? (
          <p className="text-text-3 text-[13px]">Aucun commit.</p>
        ) : (
          d.commits.map((c) => (
            <button key={c.sha} onClick={() => openUrl(c.url)} className="flex flex-col items-start gap-0.5 -mx-2 px-2 py-1.5 rounded-[7px] hover:bg-hover text-left">
              <span className="text-[13px] line-clamp-2">{c.message}</span>
              <span className="text-[12px] text-text-3">
                <span className="font-mono text-text-2">{c.sha}</span> · {c.author} · {since(c.date)}
              </span>
            </button>
          ))
        )}
      </div>
    </aside>
  );
}

/** Dépôts : recherche, filtres, tri, cartes ; détail à droite, clonage relié aux Projets. */
export default function Repos({ login }: { login: string }) {
  const [list, setList] = useState<GhRepo[] | null>(null);
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<Filter>("all");
  const [sort, setSort] = useState<Sort>("pushed");
  const [selected, setSelected] = useState<string | null>(null);
  const links = useLinks();

  useEffect(() => {
    githubRepos().then(setList, (e) => (toast(String(e)), setList([])));
  }, []);

  // « Les miens » : ceux du compte, sans les forks ni les dépôts d'organisations
  const me = login;

  const shown = useMemo(() => {
    const q = query.trim().toLowerCase();
    return (list ?? [])
      .filter((r) =>
        filter === "mine" ? r.owner === me && !r.fork : filter === "private" ? r.private : filter === "forks" ? r.fork : filter === "archived" ? r.archived : true,
      )
      .filter((r) => !q || [r.name, r.description, r.language, ...r.topics].some((x) => x.toLowerCase().includes(q)))
      .sort((a, b) => (sort === "name" ? a.name.localeCompare(b.name) : sort === "stars" ? b.stars - a.stars : Date.parse(b.updated) - Date.parse(a.updated)));
  }, [list, query, filter, sort, me]);

  if (!list) return <p className="text-text-3">Chargement…</p>;
  const current = list.find((r) => r.name === selected);
  const count = (f: Filter) =>
    list.filter((r) => (f === "mine" ? r.owner === me && !r.fork : f === "private" ? r.private : f === "forks" ? r.fork : f === "archived" ? r.archived : true)).length;

  return (
    <div className="flex flex-col gap-3">
      <div className="flex items-center gap-2 flex-wrap">
        <div className="h-[34px] flex items-center gap-2 px-3 rounded-[8px] border border-border bg-bg focus-within:border-border-strong w-[280px]">
          <Search size={14} className="text-text-3" />
          <input className="flex-1 min-w-0 bg-transparent outline-none" placeholder="Filtrer les dépôts…" value={query} onChange={(e) => setQuery(e.target.value)} />
        </div>
        <div className="flex gap-1.5">
          {FILTERS.map(([id, name]) => (
            <button key={id} className={seg(filter === id)} onClick={() => setFilter(id)}>
              {name} <span className="text-text-3">{count(id)}</span>
            </button>
          ))}
        </div>
        <div className="flex-1" />
        <select className="h-[30px] px-2 rounded-[7px] border border-border bg-bg text-text text-[13px]" value={sort} onChange={(e) => setSort(e.target.value as Sort)}>
          <option value="pushed">Activité récente</option>
          <option value="name">Nom</option>
          <option value="stars">Étoiles</option>
        </select>
      </div>

      <div className="flex gap-4 items-start">
        <div className="flex-1 min-w-0">
          {shown.length ? (
            <div className="grid gap-3 grid-cols-[repeat(auto-fill,minmax(300px,1fr))]">
              {shown.map((r) => (
                <RepoCard key={r.name} r={r} links={links} selected={r.name === selected} select={() => setSelected(r.name === selected ? null : r.name)} />
              ))}
            </div>
          ) : (
            <p className="text-text-3">Aucun dépôt ne correspond.</p>
          )}
        </div>
        {current && <Detail key={current.name} r={current} links={links} close={() => setSelected(null)} />}
      </div>
    </div>
  );
}
