import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { navigate, toast, useApp } from "../../lib/store";
import { supabaseAction, supabaseConnect, supabaseEnv, supabaseState, type Project, type SupabaseState } from "../../lib/tauri";
import { loadDatabases } from "../databases/databases";
import { loadLogs } from "../services/services";
import { loadProjects } from "./projects";

const btn =
  "h-[32px] inline-flex items-center gap-2 px-3 rounded-[7px] font-semibold border border-border bg-surface text-text hover:bg-surface-2 disabled:opacity-40 disabled:pointer-events-none";
const primary = `${btn} border-accent bg-accent text-white hover:bg-accent hover:brightness-110`;
const input = "h-[32px] px-3 rounded-[7px] border border-border bg-bg text-text outline-none focus:border-border-strong min-w-0";
const label = "text-[11px] font-semibold uppercase tracking-[.06em] text-text-3";

/** Supabase local du projet : dossier `supabase/`, services dans Docker, lancés par `npx supabase`. */
export default function SupabaseCard({ p }: { p: Project }) {
  const logId = `supabase:${p.id}`;
  const logs = useApp((s) => s.serviceLogs[logId]) ?? [];
  const [st, setSt] = useState<SupabaseState | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [confirm, setConfirm] = useState(false);
  const [migration, setMigration] = useState("");

  const refresh = () => supabaseState(p.id).then(setSt, (e) => toast(String(e)));
  useEffect(() => {
    setSt(null);
    refresh();
    loadLogs(logId).catch(() => {});
  }, [p.id]);
  // Démarrage lancé ailleurs (« Lancer le projet ») : état relu à la fin de la commande
  const last = logs[logs.length - 1];
  useEffect(() => {
    if (last === "» terminé" && !busy) refresh();
  }, [last]);

  if (!st || (!st.initialized && !st.node)) return null;

  const run = async (key: string, f: () => Promise<unknown>, ok?: (r: unknown) => string) => {
    setBusy(key);
    try {
      const r = await f();
      if (ok) toast(ok(r));
    } catch (e) {
      toast(String(e));
    }
    setBusy(null);
    setConfirm(false);
    refresh();
  };
  const action = (a: Parameters<typeof supabaseAction>[1], name: string | null = null) => run(a, () => supabaseAction(p.id, a, name));
  const dot = st.running ? "bg-green" : "bg-text-3";

  return (
    <section className="bg-surface border border-border rounded-[10px]">
      <div className="flex items-center gap-2 px-4 py-2.5 border-b border-border">
        <span className={`w-2 h-2 rounded-full ${dot}`} />
        <h2 className={`flex-1 ${label}`}>Supabase</h2>
        {busy && <span className="text-[12.5px] text-text-3">{busy === "start" ? "Démarrage (les images Docker se téléchargent la première fois)…" : "En cours…"}</span>}
      </div>
      <div className="p-4 flex flex-col gap-3">
        {!st.initialized ? (
          <div className="flex items-center gap-3">
            <p className="flex-1 text-text-3">Pas encore de dossier supabase/ : base Postgres, authentification et stockage en local, dans Docker.</p>
            <button className={primary} disabled={!!busy} onClick={() => action("init")}>
              Initialiser
            </button>
          </div>
        ) : !st.docker ? (
          <p className="text-yellow">Docker Desktop n'est pas lancé : Supabase en a besoin pour ses services.</p>
        ) : !st.running ? (
          <div className="flex items-center gap-3">
            <p className="flex-1 text-text-3">Arrêté. Aussi démarré par « Lancer le projet ».</p>
            <button className={primary} disabled={!!busy} onClick={() => action("start")}>
              Démarrer
            </button>
          </div>
        ) : (
          <>
            <div className="flex flex-wrap gap-x-5 gap-y-1 text-[13px]">
              {[
                ["API", st.apiUrl],
                ["Studio", st.studioUrl],
                ["Mails d'authentification", st.mailUrl],
              ].map(
                ([name, url]) =>
                  url && (
                    <button key={name} className="text-left hover:underline" onClick={() => openUrl(url)}>
                      <span className="text-text-3">{name} </span>
                      <span className="text-accent">{url}</span>
                    </button>
                  ),
              )}
              {st.dbPort && <span className="text-text-3">Postgres : port {st.dbPort}</span>}
            </div>
            <div className="flex flex-wrap gap-2">
              <button className={btn} disabled={!!busy} onClick={() => run("env", () => supabaseEnv(p.id), (f) => `Adresse et clé anon écrites dans ${f}`)}>
                Écrire dans le .env
              </button>
              {st.connection ? (
                <button className={btn} onClick={() => navigate({ module: "databases", sub: st.connection! })}>
                  Ouvrir dans Databases
                </button>
              ) : (
                <button
                  className={btn}
                  disabled={!!busy}
                  onClick={() =>
                    run("connect", async () => {
                      await supabaseConnect(p.id);
                      await Promise.all([loadDatabases(), loadProjects()]);
                    }, () => "Connexion Databases créée et liée au projet")
                  }
                >
                  Connexion Databases
                </button>
              )}
              {confirm ? (
                <button className={`${btn} text-red`} disabled={!!busy} onClick={() => action("reset")}>
                  Effacer les données et réappliquer migrations + seed.sql ?
                </button>
              ) : (
                <button className={btn} disabled={!!busy} onClick={() => setConfirm(true)} onBlur={() => setConfirm(false)}>
                  Réinitialiser la base
                </button>
              )}
              <div className="flex-1" />
              <button className={btn} disabled={!!busy} onClick={() => action("stop")}>
                Arrêter
              </button>
            </div>
            <div className="flex gap-2">
              <input className={`${input} flex-1`} placeholder="nom_de_la_migration" value={migration} onChange={(e) => setMigration(e.target.value.replace(/\s+/g, "_"))} />
              <button className={btn} disabled={!!busy || !/^[\w-]{1,60}$/.test(migration)} onClick={() => action("migration", migration).then(() => setMigration(""))}>
                Nouvelle migration
              </button>
            </div>
          </>
        )}
        {logs.length > 0 && (
          <pre className="max-h-[140px] overflow-auto p-2.5 rounded-[8px] bg-bg border border-border text-[12px] text-text-2 whitespace-pre-wrap select-text [scrollbar-width:thin]">
            {logs.slice(-12).join("\n")}
          </pre>
        )}
      </div>
    </section>
  );
}
