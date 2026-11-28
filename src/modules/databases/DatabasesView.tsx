import { useEffect, useState } from "react";
import {
  ChevronDown, ChevronRight, Copy, Database, Download, Eye, FileDown, FileUp, History, Lock, Pencil, Play, Plug, Plus, RefreshCw, Table2,
} from "lucide-react";
import { navigate, toast, useApp } from "../../lib/store";
import {
  dbCopyToLocal, dbDump, dbEdit, dbImport, dbExport, dbPrimaryKey, dbQuery, dbSchemas, dbTable, dbTables, dbTest, type DbConnection, type QueryResult, type TableView,
} from "../../lib/tauri";
import ConnectionForm from "./ConnectionForm";
import ResultTable, { type TableEdit } from "./ResultTable";
import SchemaDiagram from "./SchemaDiagram";
import InsertRow from "./InsertRow";
import SqlEditor from "./SqlEditor";
import { rememberTables, describe, DRIVERS, isWritable, newConnection, profileConnections, pushHistory, StatusDot } from "./databases";

const btn =
  "h-[32px] inline-flex items-center gap-1.5 px-3 rounded-[7px] font-semibold border border-border bg-surface text-text hover:bg-surface-2 disabled:opacity-40 disabled:pointer-events-none";
const primary = `${btn} border-accent bg-accent text-white hover:bg-accent hover:brightness-110`;

const Badge = ({ children, warn }: { children: React.ReactNode; warn?: boolean }) => (
  <span className={`inline-flex items-center gap-1 px-1.5 py-0.5 rounded-[5px] text-[12px] font-medium ${warn ? "bg-yellow/15 text-yellow" : "bg-surface-2 text-text-2"}`}>
    {children}
  </span>
);

// ---------- Liste ----------

function ConnectionList({ onEdit }: { onEdit: (c: DbConnection) => void }) {
  const s = useApp((s) => s);
  const list = profileConnections(s);
  return (
    <div className="flex flex-col gap-5">
      <div className="flex items-center">
        <h1 className="flex-1 text-[26px] font-bold tracking-[-0.02em]">Databases</h1>
        <button className={`${primary} h-[34px]`} onClick={() => onEdit(newConnection(s.activeProfile))}>
          <Plus size={15} />
          Nouvelle connexion
        </button>
      </div>
      {list.length ? (
        <div className="grid gap-3 grid-cols-[repeat(auto-fill,minmax(280px,1fr))]">
          {list.map((c) => (
            <div
              key={c.id}
              onClick={() => navigate({ module: "databases", sub: c.id })}
              className="flex flex-col gap-2 p-4 rounded-[10px] border border-border bg-surface hover:bg-surface-2 hover:border-border-strong cursor-pointer"
            >
              <div className="flex items-center gap-2">
                <Database size={17} className="text-text-2 flex-none" />
                <span className="flex-1 font-semibold truncate">{c.name}</span>
                <StatusDot id={c.id} />
                {c.readOnly && (
                  <Badge warn>
                    <Lock size={11} />
                    Lecture seule
                  </Badge>
                )}
              </div>
              <div className="text-[12.5px] text-text-3 truncate" title={describe(c)}>
                {DRIVERS[c.driver].name} · {describe(c)}
              </div>
            </div>
          ))}
        </div>
      ) : (
        <p className="text-text-3">Aucune connexion dans ce profil. Ajoute une base locale (WAMP, XAMPP, Services de Ruche) ou distante.</p>
      )}
    </div>
  );
}

// ---------- Explorateur ----------

type Tab = TableView | "sql" | "schema";
const TABS: { id: Tab; label: string }[] = [
  { id: "data", label: "Données" },
  { id: "structure", label: "Structure" },
  { id: "indexes", label: "Index" },
  { id: "sql", label: "SQL" },
  { id: "schema", label: "Schéma" },
];

function TablePanel({ c, schema, table, view }: { c: DbConnection; schema: string; table: string; view: TableView }) {
  const [page, setPage] = useState(0);
  const [result, setResult] = useState<QueryResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [pk, setPk] = useState<string[]>([]);
  const [reload, setReload] = useState(0);
  const [inserting, setInserting] = useState(false);

  useEffect(() => setPage(0), [table, view]);
  useEffect(() => {
    setPk([]);
    if (view === "data") dbPrimaryKey(c.id, schema, table).then(setPk, () => {});
  }, [c.id, schema, table, view]);
  useEffect(() => {
    setError(null);
    dbTable(c.id, schema, table, view, page).then(setResult).catch((e) => setError(String(e)));
  }, [c.id, schema, table, view, page, reload]);
  useEffect(() => setResult(null), [c.id, schema, table, view]);

  // Édition directe : connexion en écriture et table avec clé primaire
  const editable = view === "data" && !c.readOnly && pk.length > 0;
  const rowKey = (r: number): [string, string | null][] => result!.columns.map((col, i) => [col, result!.rows[r][i]]);
  const run = async (kind: "update" | "delete", r: number, values: [string, string | null][]) => {
    try {
      await dbEdit(c.id, schema, table, kind, rowKey(r), values);
      setReload((n) => n + 1);
    } catch (e) {
      toast(String(e));
      throw e;
    }
  };
  const edit: TableEdit = {
    save: (r, col, value) => run("update", r, [[result!.columns[col], value]]),
    remove: (r) => run("delete", r, []).catch(() => {}),
  };

  if (error) return <p className="p-4 text-red">{error}</p>;
  if (!result) return <p className="p-4 text-text-3">Chargement…</p>;
  return (
    <div className="h-full flex flex-col">
      <div className="flex-1 min-h-0">
        <ResultTable result={result} empty={view === "data" ? "Table vide." : "Rien à afficher."} edit={editable ? edit : undefined} />
      </div>
      {view === "data" && (
        <div className="flex items-center gap-2 px-3 py-2 border-t border-border text-[12.5px] text-text-2">
          <span>
            Lignes {page * 100 + 1}–{page * 100 + result.rows.length}
          </span>
          <span className="flex-1 text-text-3">
            {c.readOnly ? "· Lecture seule" : pk.length ? "· Double-clic sur une cellule pour la modifier" : "· Pas de clé primaire : modification en SQL uniquement"}
          </span>
          {!c.readOnly && (
            <button className={btn} onClick={() => setInserting(true)}>
              <Plus size={14} />
              Ajouter une ligne
            </button>
          )}
          <button className={btn} disabled={page === 0} onClick={() => setPage(page - 1)}>
            Précédent
          </button>
          <button className={btn} disabled={!result.truncated} onClick={() => setPage(page + 1)}>
            Suivant
          </button>
        </div>
      )}
      {inserting && (
        <InsertRow
          c={c}
          schema={schema}
          table={table}
          onClose={() => setInserting(false)}
          onDone={() => {
            setInserting(false);
            setReload((n) => n + 1);
          }}
        />
      )}
    </div>
  );
}

function SqlPanel({ c, schema }: { c: DbConnection; schema: string | null }) {
  const history = useApp((s) => s.dbHistory[c.id]);
  const [sql, setSql] = useState("");
  const [result, setResult] = useState<QueryResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  // Texte modifié : la confirmation demandée valait pour l'ancienne requête
  const edit = (text: string) => {
    setSql(text);
    setConfirm(null);
  };

  const execute = async (confirmed = false) => {
    if (!sql.trim() || busy) return;
    setBusy(true);
    setError(null);
    setConfirm(null);
    try {
      const r = await dbQuery(c.id, schema, sql, confirmed);
      setResult(r);
      pushHistory(c.id, sql.trim());
    } catch (e) {
      const msg = String(e);
      if (msg.startsWith("CONFIRM:")) setConfirm(msg.slice(8));
      else setError(msg);
    } finally {
      setBusy(false);
    }
  };

  const exportAs = (format: "csv" | "json") =>
    dbExport(c.id, schema, sql, format)
      .then((path) => path && toast(`Exporté : ${path}`))
      .catch((e) => toast(String(e)));

  return (
    <div className="h-full flex flex-col">
      <div className="h-[160px] p-3 pb-2">
        <SqlEditor value={sql} onChange={edit} onRun={() => execute()} />
      </div>
      <div className="flex items-center gap-1.5 px-3 pb-3">
        <button className={primary} disabled={busy || !sql.trim()} onClick={() => execute()}>
          <Play size={13} />
          {busy ? "Exécution…" : "Exécuter"}
        </button>
        {history?.length ? (
          <label className={`${btn} relative`} title="Historique">
            <History size={14} />
            Historique
            <select
              className="absolute inset-0 opacity-0 cursor-pointer"
              value=""
              onChange={(e) => e.target.value && edit(e.target.value)}
              aria-label="Historique des requêtes"
            >
              <option value="">Historique</option>
              {history.map((q, i) => (
                <option key={i} value={q}>
                  {q.replace(/\s+/g, " ").slice(0, 90)}
                </option>
              ))}
            </select>
          </label>
        ) : null}
        <span className="flex-1" />
        <button className={btn} disabled={!sql.trim()} onClick={() => exportAs("csv")}>
          <Download size={14} />
          CSV
        </button>
        <button className={btn} disabled={!sql.trim()} onClick={() => exportAs("json")}>
          <Download size={14} />
          JSON
        </button>
      </div>

      {confirm && (
        <div className="mx-3 mb-3 flex items-center gap-3 px-3 py-2.5 rounded-[8px] border border-red/40 bg-red/10 text-[13px]">
          <span className="flex-1">
            Requête destructive : <span className="font-semibold">{confirm}</span>. L'exécuter quand même ?
          </span>
          <button className="font-semibold text-red hover:underline" onClick={() => execute(true)}>
            Exécuter
          </button>
          <button className="text-text-2 hover:underline" onClick={() => setConfirm(null)}>
            Annuler
          </button>
        </div>
      )}

      <div className="flex-1 min-h-0 border-t border-border flex flex-col">
        {error ? (
          <p className="p-4 text-red select-text">{error}</p>
        ) : result ? (
          <>
            <div className="flex-1 min-h-0">
              <ResultTable result={result} empty={result.affected ? `${result.affected} ligne(s) modifiée(s).` : "Aucune ligne."} />
            </div>
            <div className="px-3 py-2 border-t border-border text-[12.5px] text-text-3">
              {result.columns.length ? `${result.rows.length} ligne(s)` : `${result.affected} ligne(s) modifiée(s)`}
              {result.truncated && " · limité aux 1000 premières"} · {result.elapsedMs} ms
            </div>
          </>
        ) : (
          <p className="p-4 text-text-3">Le résultat s'affichera ici.</p>
        )}
      </div>
    </div>
  );
}

function Explorer({ c, initial, onEdit }: { c: DbConnection; initial?: { schema: string; table: string | null }; onEdit: () => void }) {
  const [schemas, setSchemas] = useState<string[] | null>(null);
  const [schema, setSchema] = useState<string | null>(null);
  const [tables, setTables] = useState<Record<string, { name: string; view: boolean }[]>>({});
  const [table, setTable] = useState<string | null>(null);
  const [tab, setTab] = useState<Tab>("data");
  const [error, setError] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);
  // Copie en local : connexions locales du même moteur, modifiables
  // Filtre hors du sélecteur : un nouveau tableau à chaque lecture ferait boucler useSyncExternalStore
  const targets = useApp((s) => s.dbConnections).filter((t) => t.id !== c.id && t.driver === c.driver && isWritable(t));
  const [copying, setCopying] = useState<{ target: string; busy: boolean } | null>(null);

  useEffect(() => {
    setSchemas(null);
    setError(null);
    dbSchemas(c.id)
      .then((list) => {
        setSchemas(list);
        if (initial && list.includes(initial.schema)) open(initial.schema, initial.table);
        else open(list.includes(c.database ?? "") ? c.database! : (list[0] ?? null));
      })
      .catch((e) => setError(String(e)));
  }, [c.id, c.database, attempt]);

  const open = (s: string | null, t: string | null = null) => {
    setSchema(s);
    setTable(t);
    if (s)
      dbTables(c.id, s)
        .then((t) => {
          rememberTables(c.id, s, t);
          setTables((prev) => ({ ...prev, [s]: t }));
        })
        .catch((e) => toast(String(e)));
  };

  const test = () => dbTest(c.id).then((v) => toast(`Connexion réussie · ${v}`)).catch((e) => toast(`Connexion impossible : ${e}`));
  const dump = () => schema && dbDump(c.id, schema).then((p) => p && toast(`Dump enregistré : ${p}`)).catch((e) => toast(String(e)));
  const writable = isWritable(c);
  const importSql = () =>
    schema &&
    dbImport(c.id, schema)
      .then((f) => {
        if (!f) return;
        toast(`${f} importé dans ${schema} (instantané pris avant)`);
        open(schema);
      })
      .catch((e) => toast(String(e)));
  const copy = () => {
    if (!schema || !copying?.target) return;
    const name = targets.find((t) => t.id === copying.target)?.name;
    setCopying({ ...copying, busy: true });
    dbCopyToLocal(c.id, schema, copying.target).then(
      () => (toast(`${schema} copié dans ${name}`), setCopying(null)),
      (e) => (toast(String(e)), setCopying({ ...copying, busy: false })),
    );
  };
  // SQL et Schéma : sans table choisie ; Schéma : il faut un schéma ouvert
  const active: Tab = tab === "schema" ? (schema ? "schema" : "sql") : table ? tab : "sql";

  return (
    <div className="h-full flex flex-col gap-4">
      <div className="flex items-start gap-4">
        <div className="flex-1 min-w-0">
          <div className="flex items-center gap-2.5">
            <h1 className="text-[26px] font-bold tracking-[-0.02em] truncate">{c.name}</h1>
            <Badge>{DRIVERS[c.driver].name}</Badge>
            {c.readOnly && (
              <Badge warn>
                <Lock size={11} />
                Lecture seule
              </Badge>
            )}
          </div>
          <div className="text-[13px] text-text-3 truncate select-text">{describe(c)}</div>
        </div>
        <div className="flex gap-1.5">
          <button className={btn} onClick={test}>
            <Plug size={14} />
            Tester
          </button>
          <button className={btn} disabled={!schema} onClick={dump} title={schema ? `Dump .sql de ${schema}` : undefined}>
            <FileDown size={14} />
            Dump SQL
          </button>
          {writable && (
            <button className={btn} disabled={!schema} onClick={importSql} title={schema ? `Exécuter un fichier .sql dans ${schema}` : undefined}>
              <FileUp size={14} />
              Importer
            </button>
          )}
          {!writable && (c.driver === "mysql" || c.driver === "postgres") && (
            <button
              className={btn}
              disabled={!schema}
              onClick={() => setCopying(copying ? null : { target: targets[0]?.id ?? "", busy: false })}
              title={schema ? `Copier ${schema} dans une base locale` : undefined}
            >
              <Copy size={14} />
              Copier en local
            </button>
          )}
          <button className={btn} onClick={onEdit}>
            <Pencil size={14} />
            Modifier
          </button>
        </div>
      </div>

      {copying && schema && (
        <div className="flex items-center gap-2 flex-wrap p-3 rounded-[10px] border border-border bg-surface text-[13.5px]">
          {targets.length ? (
            <>
              <span className="text-text-2">Copier {schema} dans</span>
              <select
                className="h-[32px] px-2 rounded-[8px] border border-border bg-bg text-text"
                value={copying.target}
                onChange={(e) => setCopying({ ...copying, target: e.target.value })}
              >
                {targets.map((t) => (
                  <option key={t.id} value={t.id}>
                    {t.name}
                  </option>
                ))}
              </select>
              <span className="flex-1 text-text-3">
                {c.driver === "mysql" ? `La base locale ${schema} est remplacée` : "Le schéma est remplacé dans la base locale"} (instantané pris avant).
              </span>
              <button className={primary} disabled={copying.busy} onClick={copy}>
                {copying.busy ? "Copie…" : "Copier"}
              </button>
            </>
          ) : (
            <span className="text-text-2">Ajoute d'abord une connexion locale {DRIVERS[c.driver].name} (hors lecture seule).</span>
          )}
          <button className={btn} disabled={copying.busy} onClick={() => setCopying(null)}>
            Annuler
          </button>
        </div>
      )}

      {error ? (
        <div className="flex flex-col items-start gap-3 p-4 rounded-[10px] border border-border bg-surface">
          <p className="text-red select-text">{error}</p>
          <div className="flex gap-1.5">
            <button className={btn} onClick={() => setAttempt((a) => a + 1)}>
              <RefreshCw size={14} />
              Réessayer
            </button>
            <button className={btn} onClick={onEdit}>
              <Pencil size={14} />
              Modifier la connexion
            </button>
          </div>
        </div>
      ) : (
        <div className="flex-1 min-h-[360px] flex rounded-[10px] border border-border bg-surface overflow-hidden">
          <nav className="w-[240px] flex-none overflow-y-auto border-r border-border py-2 [scrollbar-width:thin]">
            {!schemas && <p className="px-3 text-text-3 text-[13px]">Connexion…</p>}
            {schemas?.map((s) => {
              const opened = s === schema;
              return (
                <div key={s}>
                  <button
                    onClick={() => open(opened ? null : s)}
                    className="w-full h-8 flex items-center gap-1.5 px-2.5 text-left font-medium hover:bg-hover"
                  >
                    {opened ? <ChevronDown size={14} className="text-text-3" /> : <ChevronRight size={14} className="text-text-3" />}
                    <Database size={14} className="text-text-2" />
                    <span className="truncate">{s}</span>
                  </button>
                  {opened &&
                    (tables[s] ?? []).map((t) => (
                      <button
                        key={t.name}
                        onClick={() => {
                          setTable(t.name);
                          if (tab === "sql" || tab === "schema") setTab("data");
                        }}
                        className={`relative w-full h-[30px] flex items-center gap-2 pl-9 pr-2.5 text-left text-[13px] ${
                          t.name === table ? "bg-surface-2 text-text" : "text-text-2 hover:bg-hover"
                        }`}
                      >
                        {t.name === table && <span className="absolute left-0 top-1 bottom-1 w-[3px] rounded-r bg-accent" />}
                        {t.view ? <Eye size={13} className="flex-none" /> : <Table2 size={13} className="flex-none" />}
                        <span className="truncate">{t.name}</span>
                      </button>
                    ))}
                  {opened && tables[s]?.length === 0 && <p className="pl-9 py-1 text-[12.5px] text-text-3">Aucune table</p>}
                </div>
              );
            })}
          </nav>

          <div className="flex-1 min-w-0 flex flex-col">
            <div className="flex items-center gap-1 px-2 h-11 border-b border-border">
              {TABS.map((t) => (
                <button
                  key={t.id}
                  disabled={t.id === "schema" ? !schema : t.id !== "sql" && !table}
                  onClick={() => setTab(t.id)}
                  className={`h-[30px] px-3 rounded-[7px] text-[13px] font-medium border disabled:opacity-40 ${
                    active === t.id ? "bg-surface-2 border-border text-text" : "border-transparent text-text-2 hover:text-text"
                  }`}
                >
                  {t.label}
                </button>
              ))}
              {table && active !== "sql" && active !== "schema" && <span className="ml-2 text-[13px] text-text-3 truncate">{table}</span>}
            </div>
            <div className="flex-1 min-h-0">
              {active === "sql" ? (
                <SqlPanel key={c.id} c={c} schema={schema} />
              ) : active === "schema" ? (
                <SchemaDiagram
                  c={c}
                  schema={schema!}
                  onOpen={(t) => {
                    setTable(t);
                    setTab("data");
                  }}
                />
              ) : (
                <TablePanel c={c} schema={schema!} table={table!} view={active} />
              )}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

/** Databases (§6.13) : connexions du profil, explorateur, éditeur SQL. */
export default function DatabasesView({ sub }: { sub?: string }) {
  const [connId, schema, ...table] = (sub ?? "").split("/");
  const conn = useApp((s) => s.dbConnections.find((c) => c.id === connId));
  const [editing, setEditing] = useState<DbConnection | null>(null);
  return (
    <>
      {conn ? <Explorer key={conn.id} c={conn} initial={schema ? { schema, table: table.join("/") || null } : undefined} onEdit={() => setEditing(conn)} /> : <ConnectionList onEdit={setEditing} />}
      {editing && <ConnectionForm initial={editing} onClose={() => setEditing(null)} />}
    </>
  );
}
