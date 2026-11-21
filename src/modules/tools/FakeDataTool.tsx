import { useEffect, useMemo, useRef, useState } from "react";
import { navigate, toast, useApp } from "../../lib/store";
import { dbFill, dbFillTables, dbSchemas, type FillResult, type FillTable } from "../../lib/tauri";
import { isLocal, loadDatabases, profileConnections } from "../databases/databases";

const btn = "h-[32px] inline-flex items-center gap-2 px-3 rounded-[7px] font-medium border border-border bg-surface text-text hover:bg-surface-2 disabled:opacity-40";
const primary = "h-[32px] inline-flex items-center gap-2 px-3 rounded-[7px] font-semibold bg-accent text-white hover:opacity-90 disabled:opacity-40";
const input = "h-[34px] px-3 rounded-[8px] border border-border bg-bg text-text outline-none focus:border-border-strong";

/** Remplit les tables d'une base locale de fausses données (prénoms, emails, adresses…) d'après son schéma. */
export default function FakeDataTool() {
  const s = useApp((s) => s);
  const all = profileConnections(s);
  // Même règle que côté Rust : locale, sans SSH, hors lecture seule
  const conns = useMemo(() => all.filter((c) => !c.readOnly && !c.ssh && (c.driver === "sqlite" || isLocal(c.host))), [all]);
  const [id, setId] = useState("");
  const conn = conns.find((c) => c.id === id);
  // Connexion sans base (« Toutes ») ou PostgreSQL : base ou schéma choisi ici ; null = celui de la connexion
  const [schemas, setSchemas] = useState<string[]>([]);
  const [schema, setSchema] = useState<string | null>(null);
  const [tables, setTables] = useState<FillTable[] | null>(null);
  const [checked, setChecked] = useState<Set<string>>(new Set());
  const [count, setCount] = useState(50);
  const [busy, setBusy] = useState(false);
  const [results, setResults] = useState<FillResult[] | null>(null);

  useEffect(() => {
    if (!s.dbConnections.length) loadDatabases();
  }, []); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    if (!id && conns[0]) setId(conns[0].id);
  }, [conns, id]);

  useEffect(() => {
    setSchemas([]);
    setSchema(null);
    setTables(null);
    if (!conn || conn.driver === "sqlite" || (conn.driver === "mysql" && conn.database)) return;
    dbSchemas(conn.id).then((list) => {
      setSchemas(list);
      setSchema(list.includes("public") ? "public" : (list[0] ?? null));
    }, (e) => toast(String(e)));
  }, [conn?.id]); // eslint-disable-line react-hooks/exhaustive-deps

  // Réponse d'une ancienne connexion ou base : ignorée
  const request = useRef(0);
  const pickSchema = !!conn && conn.driver !== "sqlite" && !(conn.driver === "mysql" && conn.database);
  const load = () => {
    if (!id || (pickSchema && !schema)) return;
    setTables(null);
    const n = ++request.current;
    dbFillTables(id, schema).then((t) => {
      if (n !== request.current) return;
      setTables(t);
      setChecked(new Set(t.filter((x) => !x.system).map((x) => x.name)));
    }, (e) => toast(String(e)));
  };
  useEffect(() => {
    setResults(null);
    load();
  }, [id, schema]); // eslint-disable-line react-hooks/exhaustive-deps

  const toggle = (name: string) =>
    setChecked((c) => {
      const next = new Set(c);
      if (!next.delete(name)) next.add(name);
      return next;
    });
  const fill = () => {
    setBusy(true);
    dbFill(id, schema, [...checked], count)
      .then((r) => {
        setResults(r);
        load();
      }, (e) => toast(String(e)))
      .finally(() => setBusy(false));
  };

  if (!conns.length)
    return (
      <div className="flex flex-col items-start gap-3 p-4 rounded-[10px] border border-border bg-surface">
        <p className="text-text-2">Aucune base locale modifiable dans ce profil. Ajoute une connexion MySQL, PostgreSQL ou SQLite sur localhost, sans lecture seule.</p>
        <button className={btn} onClick={() => navigate({ module: "databases" })}>
          Ouvrir Databases
        </button>
      </div>
    );

  return (
    <>
      <div className="flex flex-wrap items-center gap-2">
        <select className={`${input} min-w-[220px]`} value={id} onChange={(e) => setId(e.target.value)}>
          {conns.map((c) => (
            <option key={c.id} value={c.id}>
              {c.name}
            </option>
          ))}
        </select>
        {pickSchema && (
          <select className={`${input} min-w-[180px]`} value={schema ?? ""} onChange={(e) => setSchema(e.target.value)} title={conn?.driver === "postgres" ? "Schéma à remplir" : "Base à remplir"}>
            {!schemas.length && <option value="">Aucune base</option>}
            {schemas.map((s) => (
              <option key={s} value={s}>
                {s}
              </option>
            ))}
          </select>
        )}
        <select className={input} value={count} onChange={(e) => setCount(Number(e.target.value))}>
          {[10, 50, 100, 500].map((n) => (
            <option key={n} value={n}>
              {n} lignes par table
            </option>
          ))}
        </select>
        <button className={primary} disabled={busy || !checked.size} onClick={fill}>
          {busy ? "Remplissage…" : `Remplir ${checked.size} table${checked.size > 1 ? "s" : ""}`}
        </button>
      </div>
      <p className="text-[12.5px] text-text-3">
        Un instantané de la base est pris avant : il se restaure depuis la fiche du projet. Les tables liées se remplissent dans l'ordre des clés étrangères. Mot de passe des comptes créés : <code>password</code>.
      </p>

      <div className="rounded-[10px] border border-border bg-surface overflow-hidden">
        {pickSchema && !schemas.length ? (
          <p className="p-3 text-[13px] text-text-3">Aucune base sur ce serveur : crée-la d'abord dans Databases.</p>
        ) : !tables ? (
          <p className="p-3 text-[13px] text-text-3">Chargement des tables…</p>
        ) : !tables.length ? (
          <p className="p-3 text-[13px] text-text-3">Aucune table dans cette base.</p>
        ) : (
          tables.map((t) => {
            const r = results?.find((x) => x.table === t.name);
            return (
              <label key={t.name} className="flex items-center gap-3 h-9 px-3 border-b border-border last:border-0 hover:bg-hover cursor-pointer">
                <input type="checkbox" checked={checked.has(t.name)} onChange={() => toggle(t.name)} className="accent-[var(--accent)]" />
                <span className="flex-1 truncate font-mono text-[13px]">{t.name}</span>
                {t.system && <span className="text-[12px] text-text-3">framework</span>}
                {r && (r.error ? <span className="text-[12.5px] text-red truncate max-w-[50%]" title={r.error}>{r.error}</span> : <span className="text-[12.5px] text-green">+{r.inserted}</span>)}
                <span className="w-[80px] text-right text-[12.5px] text-text-3">{t.rows} ligne{t.rows > 1 ? "s" : ""}</span>
              </label>
            );
          })
        )}
      </div>
    </>
  );
}
