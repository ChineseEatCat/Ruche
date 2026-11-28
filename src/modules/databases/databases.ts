import { dbTables } from "../../lib/tauri";
import { forProfile, getState, setState, toast, type State } from "../../lib/store";
import { createElement } from "react";
import { Database } from "lucide-react";
import { dbList, dbStatus, type DbConnection, type DbDriver } from "../../lib/tauri";
import { useApp } from "../../lib/store";

export const DRIVERS: Record<DbDriver, { name: string; port: number }> = {
  mysql: { name: "MySQL / MariaDB", port: 3306 },
  postgres: { name: "PostgreSQL", port: 5432 },
  sqlite: { name: "SQLite", port: 0 },
  mssql: { name: "SQL Server", port: 1433 },
};

export async function loadDatabases() {
  try {
    setState({ dbConnections: await dbList() });
    refreshDbStatus();
  } catch (e) {
    toast(`Databases : ${e}`);
  }
}

export const refreshDbStatus = () => dbStatus().then((dbStatus) => setState({ dbStatus }), () => {});

/** Vérifie toutes les 15 s si chaque base répond (simple connexion TCP, sans identifiants). */
export function watchDbStatus() {
  setInterval(refreshDbStatus, 15_000);
}

/** Point vert (la base répond) ou gris (éteinte, injoignable). */
export function StatusDot({ id, className = "" }: { id: string; className?: string }) {
  const on = useApp((s) => s.dbStatus[id]);
  return createElement("span", {
    title: on ? "En ligne" : on === false ? "Hors ligne" : "Vérification…",
    className: `w-2 h-2 rounded-full flex-none ${on ? "bg-green" : "bg-text-3"} ${className}`,
  });
}

/** Icône de la barre latérale : base + point de statut. Mise en cache par connexion. */
const icons = new Map<string, (p: { size?: number; className?: string }) => ReturnType<typeof createElement>>();
export function dbIcon(id: string) {
  if (!icons.has(id)) {
    icons.set(id, ({ size = 18, className }) =>
      createElement(
        "span",
        { className: `relative flex-none ${className ?? ""}`, style: { width: size, height: size } },
        createElement(Database, { size }),
        createElement(StatusDot, { id, className: "absolute -right-0.5 -bottom-0.5 ring-2 ring-sidebar" }),
      ),
    );
  }
  return icons.get(id)!;
}

/** Connexions du profil actif. À appeler dans le rendu, pas comme sélecteur. */
export const profileConnections = (s: State) => forProfile(s.dbConnections, s.activeProfile);

/** Tables connues pendant la session (`connexion/base` → noms), pour la recherche Ctrl+K. */
export const knownTables = new Map<string, string[]>();
export const rememberTables = (conn: string, schema: string, tables: { name: string }[]) => knownTables.set(`${conn}/${schema}`, tables.map((t) => t.name));

/** Liste une fois par session les tables des connexions joignables du profil (base choisie, sans tunnel SSH). */
export function indexTables(s: State) {
  for (const c of profileConnections(s)) {
    const key = `${c.id}/${c.database}`;
    if (!c.database || c.ssh || !s.dbStatus[c.id] || knownTables.has(key)) continue;
    knownTables.set(key, []);
    dbTables(c.id, c.database).then((t) => rememberTables(c.id, c.database!, t), () => knownTables.delete(key));
  }
}

export const isLocal = (host: string) => ["localhost", "127.0.0.1", "::1"].includes(host.trim());

/** Base qu'on peut écraser (instantané, import, données de test) : même règle que restorable() côté Rust. */
export const isWritable = (c: DbConnection) => !c.readOnly && !c.ssh && c.driver !== "mssql" && (c.driver === "sqlite" || isLocal(c.host));

/** `root@127.0.0.1:3306/ma_base`, ou le fichier SQLite. */
export const describe = (c: DbConnection) =>
  c.driver === "sqlite" ? (c.file ?? "") : `${c.user ? `${c.user}@` : ""}${c.host}:${c.port}${c.database ? `/${c.database}` : ""}${c.ssh ? ` via ${c.ssh.host}` : ""}`;

export const newConnection = (profileId: string): DbConnection => ({
  id: "",
  name: "",
  driver: "mysql",
  host: "127.0.0.1",
  port: 3306,
  user: "root",
  database: null,
  file: null,
  ssh: null,
  readOnly: false,
  profileIds: [profileId],
  hasPassword: false,
});

/** Historique de l'éditeur SQL : 50 requêtes par connexion, sans doublon. */
export function pushHistory(id: string, sql: string) {
  const list = getState().dbHistory[id] ?? [];
  setState((s) => ({ dbHistory: { ...s.dbHistory, [id]: [sql, ...list.filter((q) => q !== sql)].slice(0, 50) } }));
}
