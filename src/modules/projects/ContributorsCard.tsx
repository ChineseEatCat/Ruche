import { useEffect, useState } from "react";
import { Users } from "lucide-react";
import { projectContributors, type Contributor, type Project } from "../../lib/tauri";

const label = "text-[11px] font-semibold uppercase tracking-[.06em] text-text-3";
const PERIODS: [string, number | null][] = [
  ["Depuis le début", null],
  ["30 derniers jours", 30],
  ["7 derniers jours", 7],
];

/** Projet de groupe : part de chacun (commits, lignes, fichiers), pour la soutenance et les grilles de notes. */
export default function ContributorsCard({ p }: { p: Project }) {
  const [days, setDays] = useState<number | null>(null);
  const [list, setList] = useState<Contributor[] | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    setList(null);
    setError("");
    const since = days ? Math.floor(Date.now() / 1000) - days * 86_400 : null;
    projectContributors(p.id, since).then(setList, (e) => setError(String(e)));
  }, [p.id, days]);
  // Une seule personne depuis le début : pas un projet de groupe, carte inutile
  if (!days && list && list.length < 2) return null;
  const total = list?.reduce((n, c) => n + c.added + c.removed, 0) ?? 0;
  const commits = list?.reduce((n, c) => n + c.commits, 0) ?? 0;

  return (
    <section className="bg-surface border border-border rounded-[10px]">
      <div className="flex items-center gap-2 px-4 py-2.5 border-b border-border">
        <h2 className={`flex-1 ${label}`}>Part de chacun</h2>
        <select
          className="h-[28px] px-2 rounded-[7px] border border-border bg-bg text-[13px] text-text-2 outline-none"
          value={days ?? ""}
          onChange={(e) => setDays(e.target.value ? +e.target.value : null)}
        >
          {PERIODS.map(([name, d]) => (
            <option key={name} value={d ?? ""}>
              {name}
            </option>
          ))}
        </select>
      </div>
      <div className="p-4">
        {error ? (
          <p className="text-text-3">{error}</p>
        ) : !list ? (
          <p className="text-text-3">Chargement…</p>
        ) : !list.length ? (
          <p className="text-text-3">Aucun commit sur cette période.</p>
        ) : (
          <table className="w-full text-[13.5px]">
            <thead>
              <tr className="text-left text-[12px] text-text-3">
                <th className="font-medium pb-2">Auteur</th>
                <th className="font-medium pb-2 w-[34%]">Lignes modifiées</th>
                <th className="font-medium pb-2 text-right">Commits</th>
                <th className="font-medium pb-2 text-right">+ / −</th>
                <th className="font-medium pb-2 text-right">Fichiers</th>
              </tr>
            </thead>
            <tbody>
              {list.map((c) => {
                const share = total ? Math.round(((c.added + c.removed) / total) * 100) : 0;
                return (
                  <tr key={c.name} className="border-t border-border">
                    <td className="py-2 pr-3">
                      <span className="flex items-center gap-2">
                        <Users size={14} className="text-text-3" />
                        {c.name}
                      </span>
                    </td>
                    <td className="py-2 pr-3">
                      <span className="flex items-center gap-2">
                        <span className="flex-1 h-[6px] rounded-full bg-surface-2 overflow-hidden">
                          <span className="block h-full bg-accent" style={{ width: `${share}%` }} />
                        </span>
                        <span className="w-[36px] text-right text-text-2">{share} %</span>
                      </span>
                    </td>
                    <td className="py-2 text-right text-text-2">
                      {c.commits} <span className="text-text-3">({commits ? Math.round((c.commits / commits) * 100) : 0} %)</span>
                    </td>
                    <td className="py-2 text-right font-mono text-[12.5px]">
                      <span className="text-green">+{c.added}</span> <span className="text-red">−{c.removed}</span>
                    </td>
                    <td className="py-2 text-right text-text-2">{c.files}</td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
        <p className="mt-3 text-[12px] text-text-3">Fusions et fichiers de verrouillage (package-lock, composer.lock…) exclus. Regroupé par adresse e-mail Git.</p>
      </div>
    </section>
  );
}
