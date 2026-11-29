import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ExternalLink, RotateCw } from "lucide-react";
import { type Project, type ProjectRoute } from "../../lib/tauri";
import { knownRoutes, loadRoutes, openController, routeUrl } from "./routes";

const label = "text-[11px] font-semibold uppercase tracking-[.06em] text-text-3";
const small = "h-[28px] px-2.5 rounded-[7px] text-[12.5px] font-semibold border border-border bg-surface hover:bg-surface-2 disabled:opacity-60";
const norm = (t: string) => t.toLowerCase();

/** Routes Symfony / Laravel / Spring Boot / Node.js : adresse ouverte dans le navigateur, contrôleur ouvert dans l'éditeur à la ligne. */
export default function RoutesCard({ p }: { p: Project }) {
  const [routes, setRoutes] = useState<ProjectRoute[] | null>(knownRoutes.get(p.id)?.length ? knownRoutes.get(p.id)! : null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [q, setQ] = useState("");

  const load = () => {
    setBusy(true);
    loadRoutes(p)
      .then((r) => {
        setRoutes(r);
        setError(null);
      }, (e) => setError(String(e)))
      .finally(() => setBusy(false));
  };
  useEffect(() => {
    if (!routes) load();
  }, [p.id]);

  // Projet Java / Node.js sans serveur web (bibliothèque, outil en ligne de commande) : pas de carte
  if (routes && !routes.length && !error && !["symfony", "laravel"].includes(p.kind)) return null;
  const text = norm(q.trim());
  const shown = (routes ?? []).filter((r) => !text || [r.path, r.name ?? "", r.controller ?? "", r.method].some((v) => norm(v).includes(text)));

  return (
    <section className="bg-surface border border-border rounded-[10px]">
      <div className="flex items-center gap-2 px-4 py-2.5 border-b border-border">
        <h2 className={`flex-1 ${label}`}>Routes{routes ? ` (${routes.length})` : ""}</h2>
        {routes && routes.length > 8 && (
          <input value={q} onChange={(e) => setQ(e.target.value)} placeholder="Filtrer" className="h-[28px] w-[200px] px-2.5 rounded-[7px] border border-border bg-bg text-[12.5px] outline-none" />
        )}
        <button className={small} disabled={busy} onClick={load} title="Relire les routes">
          <RotateCw size={13} className={busy ? "animate-spin" : ""} />
        </button>
      </div>
      <div className="max-h-[360px] overflow-auto">
        {error ? (
          <p className="p-4 text-[13px] text-red">{error}</p>
        ) : !routes ? (
          <p className="p-4 text-[13px] text-text-3">Lecture des routes…</p>
        ) : !shown.length ? (
          <p className="p-4 text-[13px] text-text-3">{routes.length ? "Aucune route ne correspond." : "Aucune route."}</p>
        ) : (
          <div className="divide-y divide-border">
            {shown.map((r, i) => {
              const url = routeUrl(p, r);
              return (
                <div key={`${r.name ?? r.path}-${i}`} className="flex items-center gap-3 px-4 py-1.5 text-[12.5px]">
                  <span className="w-[86px] shrink-0 font-mono text-[11.5px] text-text-3 truncate">{r.method || "ANY"}</span>
                  {url ? (
                    <button className="flex items-center gap-1 font-mono text-text hover:underline truncate" title={url} onClick={() => openUrl(url)}>
                      {r.path}
                      <ExternalLink size={11} className="shrink-0 text-text-3" />
                    </button>
                  ) : (
                    <span className="font-mono text-text truncate">{r.path}</span>
                  )}
                  {r.name && <span className="text-text-3 truncate">{r.name}</span>}
                  <span className="flex-1" />
                  {r.file ? (
                    <button className="max-w-[45%] font-mono text-[11.5px] text-text-2 hover:underline truncate" title={r.controller ?? r.file} onClick={() => openController(p, r)}>
                      {r.controller?.split("\\").pop() ?? `${r.file}:${r.line ?? 1}`}
                    </button>
                  ) : (
                    r.controller && <span className="max-w-[45%] font-mono text-[11.5px] text-text-3 truncate">{r.controller}</span>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>
    </section>
  );
}
