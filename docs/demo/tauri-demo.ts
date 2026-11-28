// Tauri simulé avec des données de démo (captures du README). Commande sans réponse prévue : jamais de réponse.
const never = () => new Promise<never>(() => {});
/** Date locale dans `hours` heures, au format de l'agenda. */
const at = (hours: number) => {
  const d = new Date(Date.now() + hours * 3_600_000);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:00`;
};
const params = new URLSearchParams(location.search);
/** Jour `n` (0 = lundi) de la semaine en cours, à l'heure donnée. */
const week = (n: number, time: string) => {
  const d = new Date();
  d.setDate(d.getDate() - ((d.getDay() + 6) % 7) + n);
  const p = (x: number) => String(x).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${time}`;
};
const course = (id: string, title: string, room: string, n: number, from: string, to: string, kind = "ecole") =>
  ({ id, title, location: room, start: week(n, from), end: week(n, to), allDay: false, kind, repeat: "" });
const ago = (min: number) => Date.now() - min * 60_000;
const now = () => Math.floor(Date.now() / 1000);
const all = ["ecole", "entreprise", "perso"];

const store: Record<string, unknown> = {
  user: { name: "Léa", handle: "lea", avatar: null },
  lastView: { module: params.get("view") ?? "home", sub: params.get("sub") ?? undefined },
  seeds: ["today", "figma-space"],
  favoriteApps: { ecole: ["code", "phpstorm", "dbeaver", "postman", "figma", "terminal"] },
  agendaEvents: [
    course("c1", "Développement web avancé", "Salle 204", 0, "09:00", "12:30"),
    course("c2", "Bases de données", "Salle 112", 0, "13:30", "17:00"),
    course("c3", "Anglais technique", "Salle 015", 1, "09:00", "11:00"),
    course("c4", "Architecture logicielle", "Salle 204", 1, "13:30", "17:30"),
    course("c5", "Réunion d'équipe", "Teams", 2, "09:30", "10:30", "entreprise"),
    course("c6", "Sprint review", "Locaux", 3, "14:00", "15:30", "entreprise"),
    course("c7", "Cybersécurité", "Salle 112", 4, "09:00", "12:30"),
    { id: "e3", title: "Rendu projet Symfony", location: "", start: at(72), end: at(72), allDay: false, kind: "ecole", repeat: "", projectId: "boutique" },
  ],
  notificationHistory: [
    { id: "n1", module: "mail", source: "outlook-ecole", title: "Nouveau mail", body: "Planning des soutenances", level: "info", profileId: "ecole", time: ago(12), read: false },
    { id: "n2", module: "github", title: "Pull request fusionnée", body: "boutique-symfony #14", level: "info", profileId: "ecole", time: ago(48), read: false },
    { id: "n3", module: "services", title: "MySQL démarré", level: "info", profileId: "ecole", time: ago(95), read: true },
    { id: "n4", module: "agenda", title: "Bases de données dans 15 min", level: "info", profileId: "ecole", time: ago(200), read: true },
  ],
};

const app = (id: string, name: string, exe: string) => ({ id, name, path: `C:\\Program Files\\${name}\\${exe}`, exe, source: "startmenu" });
const project = (id: string, name: string, kind: string, services: string[], localUrl: string | null, lastMin: number | null, extra = {}) => ({
  id, name, path: `C:\\dev\\${id}`, kind, editor: "phpstorm", services, localUrl, npmScript: null, extraScripts: [], nodeVersion: null, php: null,
  host: null, database: null, containers: [], profileIds: all, lastOpened: lastMin === null ? null : now() - lastMin * 60, links: [], ...extra,
});
const service = (id: string, kind: string, name: string, port: number) => ({ id, kind, name, binary: `C:\\xampp\\${kind}\\bin\\${kind}.exe`, port, dir: null });
const db = (id: string, name: string, driver: string, host: string, port: number, database: string | null, readOnly = false) => ({
  id, name, driver, host, port, user: "root", database, file: null, ssh: null, readOnly, profileIds: all, hasPassword: true,
});

const data: Record<string, unknown> = {
  apps_list: [
    app("code", "Visual Studio Code", "Code.exe"), app("phpstorm", "PhpStorm", "phpstorm64.exe"), app("dbeaver", "DBeaver", "dbeaver.exe"),
    app("postman", "Postman", "Postman.exe"), app("figma", "Figma", "Figma.exe"), app("terminal", "Terminal", "wt.exe"),
  ],
  services_config: {
    keepRunning: false,
    services: [
      service("apache", "apache", "Apache", 80), service("php", "php", "PHP", 9000), service("mysql", "mysql", "MySQL", 3306),
      service("postgres", "postgres", "PostgreSQL", 5432), service("redis", "redis", "Redis", 6379),
    ],
  },
  service_status: [
    { id: "apache", state: "running", pid: 4120, message: null }, { id: "php", state: "stopped", pid: null, message: null },
    { id: "mysql", state: "running", pid: 5088, message: null }, { id: "postgres", state: "stopped", pid: null, message: null },
    { id: "redis", state: "stopped", pid: null, message: null },
  ],
  service_logs: ["[mysqld] ready for connections. Version: 8.0.36  port: 3306", "[apache] AH00094: Command line: httpd -d C:/xampp/apache"],
  projects_list: [
    project("boutique", "Boutique Symfony", "symfony", ["apache", "mysql"], "https://boutique.test", 25, {
      host: "boutique.test", database: "local-mysql", links: [{ name: "Maquette Figma", url: "https://figma.com" }],
    }),
    project("portfolio", "Portfolio", "node", [], "http://localhost:5173", 60 * 26, { editor: "code", npmScript: "dev" }),
    project("gestion-stages", "Gestion des stages", "laravel", ["apache", "mysql"], "http://localhost/gestion-stages", 60 * 24 * 4),
    project("api-meteo", "API météo", "node", ["redis"], "http://localhost:3000", null, { editor: "code" }),
  ],
  project_inspect: {
    exists: true, kind: "symfony", readme: "# Boutique Symfony\n\nProjet de fin de module : boutique en ligne avec panier et paiement de test.",
    scripts: [], nodeSpec: null, nodeSource: null, envFiles: [".env", ".env.local"],
    git: {
      branch: "feature/panier", changes: 3, tracking: "origin/feature/panier", remote: "https://github.com/lea/boutique-symfony",
      lastCommit: { hash: "a1b2c3d", subject: "feat: calcul du total du panier", author: "Léa", time: now() - 3600 * 2 },
    },
  },
  agenda_list: [],
  project_editors: [{ id: "phpstorm", name: "PhpStorm" }, { id: "code", name: "VS Code" }],
  db_list: [
    db("local-mysql", "MySQL local", "mysql", "127.0.0.1", 3306, null), db("local-pg", "PostgreSQL local", "postgres", "127.0.0.1", 5432, "postgres"),
    db("ecole", "Serveur de l'école", "mysql", "sql.campus.example", 3306, "lea_bdd", true),
  ],
  db_status: { "local-mysql": true, "local-pg": false, ecole: true },
  db_schemas: ["boutique", "gestion_stages"],
  db_tables: ["category", "customer", "order", "order_line", "product", "user"].map((name) => ({ name, view: false })),
  db_table: {
    columns: ["id", "name", "category_id", "price", "stock", "created_at"],
    rows: [
      ["1", "Clavier mécanique", "2", "89.90", "14", "2026-10-02 10:14:00"],
      ["2", "Souris sans fil", "2", "34.50", "52", "2026-10-02 10:15:12"],
      ["3", "Écran 27 pouces", "1", "249.00", "6", "2026-10-05 16:40:31"],
      ["4", "Casque audio", "3", "59.99", "21", "2026-10-11 09:02:47"],
      ["5", "Webcam HD", "3", "45.00", "0", "2026-10-18 14:25:09"],
      ["6", "Support d'écran", "1", "29.90", "33", "2026-10-20 11:11:58"],
      ["7", "Hub USB-C", "2", "39.00", "18", "2026-11-03 08:47:20"],
      ["8", "Tapis de souris XL", "2", "19.90", "75", "2026-11-12 17:30:02"],
    ],
    affected: 0, truncated: false, elapsedMs: 4,
  },
};

export const invoke = (cmd: string, args?: unknown) => {
  if (cmd in data) return Promise.resolve(structuredClone(data[cmd]));
  console.debug("démo : sans réponse", cmd, args);
  return never();
};
export const listen = () => Promise.resolve(() => {});
export const emit = never;
export const load = () => Promise.resolve({ get: (k: string) => Promise.resolve(store[k]), set: () => Promise.resolve(), save: () => Promise.resolve() });
export const getVersion = () => Promise.resolve("0.6.0");
export const homeDir = () => Promise.resolve("C:\\Users\\lea");
export const openUrl = never;
export const revealItemInDir = never;
export const sendNotification = () => {};
export const isPermissionGranted = () => Promise.resolve(false);
export const requestPermission = never;
// Fenêtre et webview : on…/listen renvoient un désabonnement, le reste ne fait rien
const handle = new Proxy({} as Record<string, unknown>, {
  get: (_, k) => (k === "then" ? undefined : String(k).startsWith("on") || k === "listen" ? listen : () => Promise.resolve(false)),
});
export const getCurrentWindow = () => handle;
export const getCurrentWebview = () => handle;
export class LogicalSize { constructor(public width: number, public height: number) {} }
export class LogicalPosition { constructor(public x: number, public y: number) {} }
