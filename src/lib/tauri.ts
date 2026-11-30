// Wrappers typés des commandes Rust
import { invoke } from "@tauri-apps/api/core";

export interface InstalledApp {
  id: string;
  name: string;
  path: string;
  /** Nom de l'exe cible (vide pour les apps du Store). */
  exe: string;
  source: "startmenu" | "manual";
}

export const appsList = () => invoke<InstalledApp[]>("apps_list");
export const appsScan = () => invoke<InstalledApp[]>("apps_scan");
export const appsAddExe = () => invoke<InstalledApp | null>("apps_add_exe");
export const appIcon = (id: string) => invoke<ArrayBuffer>("app_icon", { id });
/** Icône d'un site, téléchargée et mise en cache par Rust (octets de l'image). */
export const siteIcon = (url: string) => invoke<ArrayBuffer>("site_icon", { url });
export const launchApp = (id: string) => invoke<void>("launch_app", { id });

// ---------- Webviews (espaces web, Mail, Chat, Drive) ----------

export interface Bounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** Une seule file pour les webviews : sans elle, un « masquer » peut doubler un « afficher » encore en cours. */
let webQueue: Promise<unknown> = Promise.resolve();
const queued = <T>(fn: () => Promise<T>): Promise<T> => {
  const p = webQueue.then(fn);
  webQueue = p.catch(() => {});
  return p;
};

export const showWebSpace = (id: string, url: string, partition: string, bounds: Bounds) =>
  queued(() => invoke<void>("show_web_space", { id, url, partition, bounds }));
export const hideWebSpace = (id: string) => queued(() => invoke<void>("hide_web_space", { id }));
export const setWebSpaceBounds = (id: string, bounds: Bounds) =>
  queued(() => invoke<void>("set_web_space_bounds", { id, bounds }));
export const webSpaceNavigate = (id: string, action: "back" | "forward" | "reload") =>
  queued(() => invoke<void>("web_space_navigate", { id, action }));
/** Ferme la webview pour libérer la mémoire ; la session reste (dossier de données). */
export const closeWebSpace = (id: string) => queued(() => invoke<void>("close_web_space", { id }));
export const suspendWebSpace = (id: string) => queued(() => invoke<void>("suspend_web_space", { id }));
/** Démarre Merise Studio (MCD / MLD) si besoin ; renvoie son adresse locale. */
export const closeWebSpaces = () => queued(() => invoke<void>("close_web_spaces"));
export const mcdStart = () => invoke<string>("mcd_start");

// ---------- Services (Apache, PHP, MySQL, MariaDB, PostgreSQL, MongoDB, Redis) ----------

export type ServiceKind = "apache" | "php" | "mysql" | "mariadb" | "postgres" | "mongodb" | "redis";

export interface ServiceConfig {
  id: string;
  kind: ServiceKind;
  name: string;
  binary: string | null;
  port: number;
  /** Dossier servi par PHP, ou dossier de données (PostgreSQL, MongoDB, Redis). */
  dir: string | null;
}

export interface Install {
  label: string;
  binary: string;
  /** Téléchargée par Ruche (dans son dossier). */
  downloaded: boolean;
}

export interface ServicesConfig {
  services: ServiceConfig[];
  keepRunning: boolean;
}

export interface ServiceStatus {
  id: string;
  state: "running" | "stopped" | "error";
  pid: number | null;
  message: string | null;
}

export interface ProcessInfo {
  pid: number;
  name: string;
}

export const servicesConfig = () => invoke<ServicesConfig>("services_config");
export const servicesDetect = () => invoke<ServicesConfig>("services_detect");
export const servicePickBinary = (id: string) => invoke<ServicesConfig>("service_pick_binary", { id });
export const servicePickDir = (id: string) => invoke<ServicesConfig>("service_pick_dir", { id });
export const serviceInstalls = (kind: ServiceKind) => invoke<Install[]>("service_installs", { kind });
export const serviceSetBinary = (id: string, binary: string) => invoke<ServicesConfig>("service_set_binary", { id, binary });
export const serviceAdd = (kind: ServiceKind) => invoke<ServicesConfig>("service_add", { kind });
export const serviceRemove = (id: string) => invoke<ServicesConfig>("service_remove", { id });

/** Version officielle téléchargeable. */
export interface Release {
  version: string;
  /** Taille de l'archive en octets. */
  size: number;
  host: string;
  /** Précision (« LTS Jod »). */
  note: string | null;
}
/** Types téléchargeables : services, et Node.js (versions pour les projets). */
export type DownloadKind = ServiceKind | "node";
export const serviceReleases = (kind: DownloadKind) => invoke<Release[]>("service_releases", { kind });
export const serviceDownload = (kind: ServiceKind, version: string) =>
  invoke<ServicesConfig>("service_download", { kind, version });
export const serviceDownloadCancel = (kind: DownloadKind) => invoke<void>("service_download_cancel", { kind });
export const serviceSetPort = (id: string, port: number) => invoke<ServicesConfig>("service_set_port", { id, port });
export const servicesSetKeepRunning = (keep: boolean) => invoke<ServicesConfig>("services_set_keep_running", { keep });
export const serviceStatus = () => invoke<ServiceStatus[]>("service_status");
export const serviceLogs = (id: string) => invoke<string[]>("service_logs", { id });
export const serviceStart = (id: string) => invoke<void>("service_start", { id });
export const serviceStop = (id: string) => invoke<void>("service_stop", { id });
export const serviceRestart = (id: string) => invoke<void>("service_restart", { id });
export const portOwner = (port: number) => invoke<ProcessInfo | null>("port_owner", { port });
export const killPortOwner = (port: number, pid: number) => invoke<void>("kill_port_owner", { port, pid });
export interface PortEntry {
  port: number;
  addresses: string[];
  pid: number;
  name: string;
  /** Id du service (ou `project:<id>`) lancé par Ruche qui tient ce port. */
  ruche: string | null;
}
export const portsList = () => invoke<PortEntry[]>("ports_list");

// ---------- Docker (§11.3) ----------

export interface DockerInfo {
  installed: boolean;
  running: boolean;
  version: string | null;
}
export interface Container {
  id: string;
  name: string;
  image: string;
  state: string;
  status: string;
  ports: string[];
  compose: string | null;
}
export const dockerInfo = () => invoke<DockerInfo>("docker_info");
export const dockerStartDesktop = () => invoke<void>("docker_start_desktop");
export const dockerContainers = () => invoke<Container[]>("docker_containers");
export const dockerAction = (id: string, action: "start" | "stop" | "restart") => invoke<void>("docker_action", { id, action });
export const dockerLogs = (id: string) => invoke<string>("docker_logs", { id });
/** Arrêts inattendus depuis `since` (secondes Unix) ; renvoie aussi le `since` du prochain appel. */
export const dockerDied = (since: number) => invoke<[{ name: string; exitCode: string }[], number]>("docker_died", { since });

// ---------- Projets (§6.12) ----------

export interface Project {
  id: string;
  name: string;
  path: string;
  kind: string;
  editor: string | null;
  services: string[];
  localUrl: string | null;
  /** Script de package.json lancé avec le projet. */
  npmScript: string | null;
  /** Scripts npm lancés en plus (ex. server). */
  extraScripts: string[];
  /** Version de Node.js choisie ; null = celle demandée par le projet. */
  nodeVersion: string | null;
  /** php.exe choisi ; null = celui du service PHP. */
  php: string | null;
  /** JDK (JAVA_HOME) choisi ; null = celui de la version demandée par pom.xml / Gradle. */
  java?: string | null;
  /** Adresse locale servie par Apache : mon-projet.test ou .local. */
  host: string | null;
  /** Port du serveur du projet (Vite, Next…) derrière l'adresse locale ; null = Apache sert le dossier. */
  proxyPort?: number | null;
  /** Connexion du module Databases liée au projet. */
  database: string | null;
  /** Conteneurs Docker (noms) démarrés au lancement du projet. */
  containers: string[];
  profileIds: string[];
  /** Secondes Unix. */
  lastOpened: number | null;
  /** Liens rapides : maquette, tableau de tâches, doc… */
  links: { name: string; url: string }[];
}

export interface GitInfo {
  branch: string;
  changes: number;
  tracking: string;
  lastCommit: { hash: string; subject: string; author: string; time: number } | null;
  remote: string | null;
}

export interface ProjectInfo {
  exists: boolean;
  kind: string;
  git: GitInfo | null;
  readme: string | null;
  scripts: string[];
  nodeSpec: string | null;
  nodeSource: string | null;
  /** Fichiers .env* à la racine du projet. */
  envFiles: string[];
  /** Version majeure de Java demandée par le projet ou son back. */
  javaSpec: number | null;
}

export type ProjectFields = Pick<Project, "name" | "editor" | "services" | "localUrl" | "npmScript" | "extraScripts" | "nodeVersion" | "php" | "java" | "host" | "proxyPort" | "database" | "containers" | "profileIds">;

/** Part d'un auteur dans un projet de groupe. */
export interface Contributor {
  name: string;
  commits: number;
  added: number;
  removed: number;
  files: number;
}
export const projectContributors = (id: string, since: number | null) => invoke<Contributor[]>("project_contributors", { id, since });
export const projectsList = () => invoke<Project[]>("projects_list");
export const profileForget = (id: string, fallback: string) => invoke<void>("profile_forget", { id, fallback });
export const projectAdd = (profileId: string) => invoke<Project | null>("project_add", { profileId });
export const projectUpdate = (id: string, f: ProjectFields) => invoke<Project[]>("project_update", { id, ...f });
/** Redémarre Apache (si lancé par Ruche) et met à jour le fichier hosts (fenêtre UAC si besoin). */
export const vhostsApply = () => invoke<void>("vhosts_apply");
export interface SupabaseState {
  initialized: boolean;
  node: boolean;
  docker: boolean;
  running: boolean;
  apiUrl: string | null;
  studioUrl: string | null;
  mailUrl: string | null;
  dbPort: number | null;
  connection: string | null;
}
/** Supabase local du projet (dossier supabase/, npx supabase, Docker). */
export const supabaseState = (id: string) => invoke<SupabaseState>("supabase_state", { id });
export const supabaseAction = (id: string, action: "init" | "start" | "stop" | "reset" | "migration", name: string | null = null) =>
  invoke<void>("supabase_action", { id, action, name });
export const supabaseEnv = (id: string) => invoke<string>("supabase_env", { id });
export const supabaseConnect = (id: string) => invoke<string>("supabase_connect", { id });
/** HTTPS des adresses .test / .local : autorité locale de Ruche acceptée par Windows. */
export const httpsStatus = () => invoke<{ enabled: boolean; available: boolean }>("https_status");
export const httpsEnable = () => invoke<void>("https_enable");
export const httpsDisable = () => invoke<void>("https_disable");
export const projectLogs = (id: string) => invoke<string[]>("project_logs", { id });
export const projectLogTail = (id: string, file: string, from: number | null) =>
  invoke<{ text: string; size: number; reset: boolean }>("project_log_tail", { id, file, from });
export const mcdStop = () => invoke<void>("mcd_stop");
export const projectEnvRead = (id: string, name: string) => invoke<string>("project_env_read", { id, name });
export const projectEnvWrite = (id: string, name: string, content: string) => invoke<void>("project_env_write", { id, name, content });
export const projectSetLinks = (id: string, links: { name: string; url: string }[]) => invoke<Project>("project_set_links", { id, links });
/** Projet avec du travail Git non poussé (fichiers modifiés, commits en avance). */
export interface Pending {
  id: string;
  name: string;
  changes: number;
  ahead: number;
}
/** Base décrite dans le .env du projet : aperçu (`create` faux) ou création de la connexion, reliée au projet. */
export const projectEnvDb = (id: string, create: boolean) => invoke<DbConnection | null>("project_env_db", { id, create });
/** Commits distants pas encore récupérés (après un fetch de 6 s au plus) ; null si inconnu. */
export const projectGitBehind = (id: string) => invoke<number | null>("project_git_behind", { id });
export const projectGitSync = (id: string, action: "pull" | "pull-merge" | "push" | "fetch") => invoke<string>("project_git_sync", { id, action });
/** Dépendances à réinstaller (`composer`, `npm`) : verrou plus récent que l'installation. */
export const projectDepsStatus = (id: string) => invoke<string[]>("project_deps_status", { id });
export const projectEnvMissing = (id: string) => invoke<string[]>("project_env_missing", { id });
export const projectEnvComplete = (id: string) => invoke<string[]>("project_env_complete", { id });
export interface TestCase {
  /** Chemin absolu. */
  file: string;
  suite: string;
  name: string;
  id: string;
  status: "passed" | "failed" | "skipped";
  message: string;
  line: number | null;
  ms: number;
}
export const projectTestRunners = (id: string) => invoke<string[]>("project_test_runners", { id });
export const projectTests = (id: string, runner: string, only: [string, string][] = []) => invoke<TestCase[]>("project_tests", { id, runner, only });
export interface CodeHit {
  projectId: string;
  file: string;
  rel: string;
  line: number;
  text: string;
}
export const codeSearch = (ids: string[], text: string) => invoke<CodeHit[]>("code_search", { ids, text });
export interface PathEntry {
  raw: string;
  expanded: string;
  exists: boolean;
  duplicate: boolean;
}
export interface PathReport {
  system: PathEntry[];
  user: PathEntry[];
  tools: { name: string; found: string[] }[];
  backups: number;
}
export const pathReport = () => invoke<PathReport>("path_report");
export const pathUserSet = (entries: string[]) => invoke<void>("path_user_set", { entries });
export const pathUserUndo = () => invoke<void>("path_user_undo");
export const projectInstallDeps = (id: string, tool: string) => invoke<void>("project_install_deps", { id, tool });
export const projectsPending = () => invoke<Pending[]>("projects_pending");
export const quitCancel = () => invoke<void>("quit_cancel");
export const projectRemove = (id: string) => invoke<Project[]>("project_remove", { id });
/** Dossier du projet sur ce PC seulement (null = annulé). */
export const projectRelocate = (id: string) => invoke<Project | null>("project_relocate", { id });
export const projectInspect = (id: string) => invoke<ProjectInfo>("project_inspect", { id });
export const projectEditors = () => invoke<{ id: string; name: string }[]>("project_editors");
export const projectLaunch = (id: string) => invoke<string[]>("project_launch", { id });
/** Script npm du projet (suivi comme un service, id `project:<id>`). */
export const projectStop = (id: string) => invoke<void>("project_stop", { id });
export const projectRestart = (id: string) => invoke<void>("project_restart", { id });
export const projectOpenEditor = (id: string) => invoke<void>("project_open_editor", { id });
export const projectOpenFolder = (id: string) => invoke<void>("project_open_folder", { id });
export const projectOpenTerminal = (id: string) => invoke<void>("project_open_terminal", { id });

// ---------- Node.js (versions pour les projets) ----------

export interface NodeInstall {
  version: string;
  dir: string;
  source: "ruche" | "nvm" | "system";
}

export interface NodeCheck {
  spec: string | null;
  source: string | null;
  resolved: NodeInstall | null;
  installed: NodeInstall[];
  candidate: string | null;
}

export const nodeInstalls = () => invoke<NodeInstall[]>("node_installs");
export interface Jdk {
  version: string;
  home: string;
}
export const javaInstalls = () => invoke<Jdk[]>("java_installs");
export const nodeDownload = (version: string) => invoke<NodeInstall[]>("node_download", { version });
export const nodeRemove = (version: string) => invoke<NodeInstall[]>("node_remove", { version });
export const projectNode = (id: string) => invoke<NodeCheck>("project_node", { id });

// ---------- Databases (§6.13) ----------

export type DbDriver = "mysql" | "postgres" | "sqlite" | "mssql";

export interface DbConnection {
  id: string;
  name: string;
  driver: DbDriver;
  host: string;
  port: number;
  user: string;
  database: string | null;
  /** SQLite : fichier de la base. */
  file: string | null;
  ssh: { host: string; port: number; user: string; key: string | null } | null;
  readOnly: boolean;
  profileIds: string[];
  /** Mot de passe dans le Gestionnaire d'identification Windows (jamais renvoyé). */
  hasPassword: boolean;
}

export interface QueryResult {
  columns: string[];
  rows: (string | null)[][];
  affected: number;
  /** D'autres lignes existent (limite atteinte, ou page suivante). */
  truncated: boolean;
  elapsedMs: number;
}

export type TableView = "data" | "structure" | "indexes";

export const dbList = () => invoke<DbConnection[]>("db_list");
/** Connexion → serveur joignable (TCP, ou fichier SQLite présent). */
export const dbStatus = () => invoke<Record<string, boolean>>("db_status");
/** password : nouveau mot de passe (vide = inchangé) ; clearPassword : l'effacer. */
export const dbSave = (conn: DbConnection, password: string | null, clearPassword: boolean) =>
  invoke<DbConnection[]>("db_save", { conn, password, clearPassword });
export const dbRemove = (id: string) => invoke<DbConnection[]>("db_remove", { id });
export const dbDisconnect = (id: string) => invoke<void>("db_disconnect", { id });
export const dbPickFile = (kind: "sqlite" | "key") => invoke<string | null>("db_pick_file", { kind });
export const dbTest = (id: string) => invoke<string>("db_test", { id });
export const dbSchemas = (id: string) => invoke<string[]>("db_schemas", { id });
export const dbTables = (id: string, schema: string) => invoke<{ name: string; view: boolean }[]>("db_tables", { id, schema });
export const dbTable = (id: string, schema: string, table: string, view: TableView, page: number) =>
  invoke<QueryResult>("db_table", { id, schema, table, view, page });
export interface ApiResponse {
  status: number;
  statusText: string;
  headers: [string, string][];
  body: string;
  truncated: boolean;
  elapsedMs: number;
  size: number;
}
/** Testeur d'API : requête HTTP envoyée par le curl.exe de Windows (redirections non suivies, 30 s au plus). */
export const apiSend = (call: { method: string; url: string; headers: [string, string][]; body: string | null }) => invoke<ApiResponse>("api_send", { call });

export type DbRelations = {
  tables: { name: string; columns: { name: string; kind: string; pk: boolean }[] }[];
  links: { from: string; fromCol: string; to: string; toCol: string }[];
};
/** Tables du schéma et clés étrangères entre elles (schéma relationnel). */
export const dbRelations = (id: string, schema: string) => invoke<DbRelations>("db_relations", { id, schema });
/** Colonnes de la clé primaire (vide : vue ou table sans clé, non modifiable). */
export const dbPrimaryKey = (id: string, schema: string, table: string) => invoke<string[]>("db_primary_key", { id, schema, table });
/** Paires colonne / valeur (null = NULL). */
export type DbValues = [string, string | null][];
/** Modifie (`update`), ajoute (`insert`) ou supprime (`delete`) une ligne repérée par sa clé primaire (`key` : valeurs d'origine). */
export const dbEdit = (id: string, schema: string, table: string, kind: "update" | "insert" | "delete", key: DbValues, values: DbValues) =>
  invoke<number>("db_edit", { id, schema, table, kind, key, values });
/** Erreur `CONFIRM:<raison>` : requête destructive, à relancer avec confirmed = true. */
export const dbQuery = (id: string, schema: string | null, sql: string, confirmed: boolean) =>
  invoke<QueryResult>("db_query", { id, schema, sql, confirmed });
export const dbExport = (id: string, schema: string | null, sql: string, format: "csv" | "json") =>
  invoke<string | null>("db_export", { id, schema, sql, format });
export const dbDump = (id: string, schema: string) => invoke<string | null>("db_dump", { id, schema });
/** Importe un .sql (choisi, ou déposé sur la fenêtre : `dropped`) ; instantané pris avant. */
export const dbImport = (id: string, schema: string, dropped: number | null = null) => invoke<string | null>("db_import", { id, schema, dropped });
/** Copie `schema` de `source` dans la connexion locale `target` (même moteur) ; instantané de la cible pris avant. */
export const dbCopyToLocal = (source: string, schema: string, target: string) => invoke<void>("db_copy_to_local", { source, schema, target });

// ---------- Notes ----------

export interface NoteNode {
  name: string;
  /** Chemin relatif au dossier des notes, avec des `/`. */
  path: string;
  dir: boolean;
  children: NoteNode[];
}
export interface NotesTree {
  folder: string;
  tree: NoteNode[];
}
export interface NoteHit {
  path: string;
  name: string;
  /** 0 = trouvé dans le nom. */
  line: number;
  text: string;
}
export const notesTree = () => invoke<NotesTree | null>("notes_tree");
export const notesPickFolder = () => invoke<NotesTree | null>("notes_pick_folder");
export const noteRead = (path: string) => invoke<string>("note_read", { path });
export const noteWrite = (path: string, content: string) => invoke<void>("note_write", { path, content });
export const noteCreate = (parent: string, name: string, dir: boolean) => invoke<string>("note_create", { parent, name, dir });
export const noteRename = (path: string, name: string) => invoke<string>("note_rename", { path, name });
export const noteTrash = (path: string) => invoke<void>("note_trash", { path });
export const notesSearch = (text: string) => invoke<NoteHit[]>("notes_search", { text });

// ---------- Drive local ----------

export interface DriveRoot {
  id: string;
  name: string;
  path: string;
}
export interface DriveEntry {
  name: string;
  path: string;
  dir: boolean;
  size: number;
  /** Secondes Unix. */
  modified: number;
  /** OneDrive : en ligne uniquement, toujours conservé sur l'appareil, ou téléchargé. */
  sync: "cloud" | "pinned" | "local" | null;
}
export const driveRoots = () => invoke<DriveRoot[]>("drive_roots");
export const driveList = (rootId: string, path: string) => invoke<DriveEntry[]>("drive_list", { rootId, path });
export const driveSearch = (rootId: string, text: string) => invoke<DriveEntry[]>("drive_search", { rootId, text });
export const driveOpen = (rootId: string, path: string) => invoke<void>("drive_open", { rootId, path });
export const driveReveal = (rootId: string, path: string) => invoke<void>("drive_reveal", { rootId, path });

// ---------- Système ----------

export interface SystemSettings {
  autostart: boolean;
  closeToTray: boolean;
  /** Raccourci global : "Alt+Space", "Ctrl+Alt+Space", "Ctrl+Shift+Space" ou "" (aucun). */
  shortcut: string;
}
/** Partage sur Internet (tunnels Pinggy / ngrok). */
export type TunnelProvider = "pinggy" | "ngrok";
export interface TunnelConfig {
  provider: TunnelProvider;
  ngrokPath: string | null;
  tokens: Record<TunnelProvider, boolean>;
}
export interface TunnelInfo {
  id: string;
  provider: TunnelProvider;
  label: string;
  projectId: string | null;
  port: number;
  url: string;
}
export const tunnelConfig = () => invoke<TunnelConfig>("tunnel_config");
export const tunnelSetProvider = (provider: TunnelProvider) => invoke<void>("tunnel_set_provider", { provider });
export const tunnelPickNgrok = () => invoke<TunnelConfig>("tunnel_pick_ngrok");
export const tunnelSetToken = (provider: TunnelProvider, token: string | null) => invoke<void>("tunnel_set_token", { provider, token });
export const tunnelStart = (target: { project?: string; port?: number }) => invoke<TunnelInfo>("tunnel_start", target);
export const tunnelStop = (id: string) => invoke<void>("tunnel_stop", { id });
export const tunnelList = () => invoke<TunnelInfo[]>("tunnel_list");

/** Mises à jour depuis les releases GitHub : null si Ruche est à jour. */
/** Instantanés d'une base (sauvegarde avant migration, restaurée en un clic). */
export interface DbSnapshot {
  name: string;
  size: number;
  time: number;
}
export const dbSnapshots = (id: string) => invoke<DbSnapshot[]>("db_snapshots", { id });
export const dbSnapshot = (id: string) => invoke<DbSnapshot[]>("db_snapshot", { id });
export const dbSnapshotDelete = (id: string, name: string) => invoke<void>("db_snapshot_delete", { id, name });
export const dbSnapshotRestore = (id: string, name: string) => invoke<DbSnapshot[]>("db_snapshot_restore", { id, name });
/** Installer un projet : dépôt Git ou archive ZIP, .env depuis le modèle, base, migrations. */
export interface EnvInit {
  created: string | null;
  file: string | null;
  changed: string[];
}
export const projectImportGit = (profileId: string, url: string) => invoke<Project | null>("project_import_git", { profileId, url });
export type ProjectTemplate = "symfony" | "laravel" | "react" | "vue" | "php";
export const projectCreate = (profileId: string, template: ProjectTemplate, name: string) => invoke<Project | null>("project_create", { profileId, template, name });
export const projectRucheApply = (id: string) => invoke<{ messages: string[]; host: boolean } | null>("project_ruche_apply", { id });
export const projectRucheWrite = (id: string) => invoke<string>("project_ruche_write", { id });
export const projectGitInit = (id: string) => invoke<string>("project_git_init", { id });
export const projectImportZip = (profileId: string) => invoke<Project | null>("project_import_zip", { profileId });
export const projectEnvInit = (id: string, server: string | null) => invoke<EnvInit>("project_env_init", { id, server });
export const projectMissingDeps = (id: string) => invoke<string[]>("project_missing_deps", { id });
export const projectMigrate = (id: string) => invoke<string>("project_migrate", { id });
export const dbCreateDatabase = (id: string) => invoke<void>("db_create_database", { id });

export const projectUseDevmail = (id: string) => invoke<string>("project_use_devmail", { id });

/** Ménage du disque : dossiers recréables des projets (node_modules, vendor, caches…). */
export interface Heavy {
  projectId: string;
  project: string;
  folder: string;
  size: number;
  lastUsed: number | null;
}
export const cleanupScan = () => invoke<Heavy[]>("cleanup_scan");
export const cleanupDelete = (projectId: string, folder: string) => invoke<void>("cleanup_delete", { projectId, folder });

/** Diagnostic de l'environnement de dev. */
export interface DoctorCheck {
  group: string;
  title: string;
  level: "ok" | "warn" | "error";
  detail: string;
  /** Extension PHP activable en un clic. */
  fix: string | null;
}
export const envDoctor = () => invoke<DoctorCheck[]>("env_doctor");
export const phpEnableExtension = (ext: string) => invoke<string>("php_enable_extension", { ext });

/** Données de test : tables d'une base locale et remplissage d'après le schéma. */
export interface FillTable {
  name: string;
  rows: number;
  /** Table technique d'un framework (migrations, sessions…). */
  system: boolean;
}
export interface FillResult {
  table: string;
  inserted: number;
  error: string | null;
}
export const dbFillTables = (id: string, schema: string | null) => invoke<FillTable[]>("db_fill_tables", { id, schema });
export const dbFill = (id: string, schema: string | null, tables: string[], count: number) => invoke<FillResult[]>("db_fill", { id, schema, tables, count });

/** Zip du rendu (fichiers du projet sans dépendances ni .env, base en option). */
export const projectExportZip = (id: string, withDb: boolean) => invoke<string | null>("project_export_zip", { id, withDb });
/** Erreurs PHP : nouvelles lignes des journaux du projet en cours ; ouvrir un fichier à la ligne. */
export const projectErrorTail = (id: string, from: Record<string, number>) => invoke<{ lines: string[]; from: Record<string, number> }>("project_error_tail", { id, from });
export const projectOpenAt = (id: string, file: string, line: number) => invoke<void>("project_open_at", { id, file, line });

/** Route Symfony / Laravel ; `file` relatif au projet (`/`). */
export interface ProjectRoute {
  method: string;
  path: string;
  name: string | null;
  controller: string | null;
  file: string | null;
  line: number | null;
}
export const projectRoutes = (id: string) => invoke<ProjectRoute[]>("project_routes", { id });

/** Webhooks reçus sur 127.0.0.1:8890 (gardés en mémoire seulement). */
export interface Hook {
  id: number;
  time: number;
  method: string;
  path: string;
  headers: [string, string][];
  body: string;
  size: number;
}
export const webhooksStart = () => invoke<void>("webhooks_start");
export const webhooksStop = () => invoke<void>("webhooks_stop");
export const webhooksState = () => invoke<{ running: boolean; port: number; hooks: Hook[] }>("webhooks_state");
export const webhooksClear = () => invoke<void>("webhooks_clear");

/** Vérification avant rendu : `file` relatif au projet (`/`). */
export interface PrecheckFinding {
  level: "error" | "warning";
  title: string;
  file: string | null;
  line: number | null;
}
export const projectPrecheck = (id: string) => invoke<PrecheckFinding[]>("project_precheck", { id });
/** Mode soutenance : code HTTP de l'adresse locale, affichage en plein écran. */
export const projectHttpCheck = (id: string) => invoke<number>("project_http_check", { id });
export const projectPresent = (id: string) => invoke<void>("project_present", { id });
/** Captures des pages (chemins commençant par /) dans docs/captures du projet ; renvoie les fichiers créés. */
export const projectScreenshots = (id: string, pages: string[], mobile: boolean) => invoke<string[]>("project_screenshots", { id, pages, mobile });

/** Page du site local vérifiée : code HTTP, temps, erreurs de la console, images cassées ou sans alt. */
export interface PageReport {
  path: string;
  status: number;
  ms: number;
  errors: string[];
  brokenImages: string[];
  missingAlt: number;
  linkedFrom: string[];
}
export const projectSiteCheck = (id: string) => invoke<PageReport[]>("project_site_check", { id });

/** Fenêtre des dumps : dump() / dd() reçus par le serveur de dumps de VarDumper. */
export interface Dump {
  time: number;
  file: string | null;
  line: number | null;
  name: string | null;
  origin: string | null;
  text: string;
}
/** Démarre l'écoute ; renvoie le fichier du projet modifié pour y envoyer ses dumps, s'il y en a un. */
export const dumpsStart = (id: string) => invoke<string | null>("dumps_start", { id });
export const dumpsStop = () => invoke<void>("dumps_stop");
export const dumpsState = () => invoke<{ project: string | null; dumps: Dump[] }>("dumps_state");
export const dumpsClear = () => invoke<void>("dumps_clear");

/** Requêtes SQL du projet en cours (journal du MySQL / MariaDB local). */
export interface SqlQuery {
  time: string;
  thread: number;
  db: string | null;
  ms: number;
  rows: number;
  sql: string;
}
export interface SqlLogState {
  project: string | null;
  queries: SqlQuery[];
  repeated: { thread: number; count: number; example: string }[];
  error: string | null;
}
export const sqlLogStart = (id: string) => invoke<void>("sql_log_start", { id });
export const sqlLogStop = () => invoke<void>("sql_log_stop");
export const sqlLogState = () => invoke<SqlLogState>("sql_log_state");

/** Compétence « ruche » des assistants de code (Agent Skills). */
export interface SkillTarget {
  name: string;
  path: string;
  installed: boolean;
}
export const agentSkillStatus = () => invoke<SkillTarget[]>("agent_skill_status");
export const agentSkillInstall = () => invoke<SkillTarget[]>("agent_skill_install");
export const agentSkillRemove = () => invoke<SkillTarget[]>("agent_skill_remove");
export const agentExe = () => invoke<string>("agent_exe");

/** Boîte mail de dev : serveur SMTP local (localhost:1025). */
export interface MailSummary {
  id: string;
  from: string;
  to: string;
  subject: string;
  time: number;
  size: number;
}
export interface MailDetail extends MailSummary {
  html: string | null;
  text: string | null;
  links: string[];
  attachments: [string, number][];
  raw: string;
}
export const devmailStatus = () => invoke<boolean>("devmail_status");
export const devmailStart = () => invoke<void>("devmail_start");
export const devmailStop = () => invoke<void>("devmail_stop");
export const devmailList = () => invoke<MailSummary[]>("devmail_list");
export const devmailGet = (id: string) => invoke<MailDetail>("devmail_get", { id });
export const devmailDelete = (id: string | null) => invoke<void>("devmail_delete", { id });

/** Boîte à outils : logiciels du catalogue via winget, QR codes. */
export interface PackageState {
  version: string | null;
  available: string | null;
}
export const wingetStatus = () => invoke<Record<string, PackageState>>("winget_status");
export const wingetInstall = (id: string, upgrade: boolean) => invoke<void>("winget_install", { id, upgrade });
export const qrCode = (text: string) => invoke<{ size: number; dark: boolean[] }>("qr_code", { text });

export const updateCheck = () => invoke<{ version: string; notes: string | null } | null>("update_check");
/** Groupe de processus de Ruche : `core`, `ui`, `site:<session>` ou `proc` (pid = processus lancé par Ruche). */
export interface UsageGroup {
  key: string;
  name: string;
  pid: number;
  memory: number;
  cpu: number;
  processes: number;
}
export const resourceUsage = () => invoke<UsageGroup[]>("resource_usage");
export const releaseNotes = () => invoke<string | null>("release_notes");
export const uiErrorRead = () => invoke<string>("ui_error_read");
export const uiErrorClear = () => invoke<void>("ui_error_clear");
export const updateInstall = () => invoke<void>("update_install");
export const systemGet = () => invoke<SystemSettings>("system_get");
// ---------- Déploiement ----------

export interface DeployTarget {
  protocol: "sftp" | "ftps";
  host: string;
  port: number;
  user: string;
  remoteDir: string;
  key: string | null;
  vendor: boolean;
  /** Adresse publique surveillée (site tombé, certificat qui expire). */
  siteUrl: string | null;
}
export interface SiteStatus {
  code: number;
  error: string | null;
  certDays: number | null;
  ms: number;
  checked: number;
}
export const deploySiteStatus = (id: string, now: boolean) => invoke<SiteStatus | null>("deploy_site_status", { id, now });
export const deployGet = (id: string) => invoke<(DeployTarget & { hasPassword: boolean }) | null>("deploy_get", { id });
/** `password` : null = inchangé, "" = retiré. */
export const deploySet = (id: string, target: DeployTarget, password: string | null) => invoke<void>("deploy_set", { id, target, password });
export const deployPlan = (id: string, all: boolean) => invoke<{ changed: string[]; total: number }>("deploy_plan", { id, all });
export const deployRun = (id: string, all: boolean) => invoke<number>("deploy_run", { id, all });
export const deployPickKey = () => invoke<string | null>("deploy_pick_key");

export const syncState = () =>
  invoke<{ machine: string; base: string | null; others: { machine: string; modified: number; content: string }[] } | null>("sync_state");
export const syncPush = (content: string, base: boolean) => invoke<void>("sync_push", { content, base });
export const logUiError = (text: string) => invoke<void>("ui_error_log", { text });
export const systemSet = (s: SystemSettings) =>
  invoke<SystemSettings>("system_set", { autostart: s.autostart, closeToTray: s.closeToTray, shortcut: s.shortcut });
/** Applications favorites du profil actif, pour le menu de la zone de notification. */
export const traySetFavorites = (items: [string, string][]) => invoke<void>("tray_set_favorites", { items });

// ---------- Sauvegarde de la configuration (§6.14, §11.1) ----------

export const configBundle = () => invoke<Record<string, unknown>>("config_bundle");
export const configRestore = (files: Record<string, unknown>) => invoke<void>("config_restore", { files });
/** null = sélecteur annulé ; sinon le chemin écrit. */
export const configSave = (content: string, onedrive: boolean) => invoke<string | null>("config_save", { content, onedrive });
export const configLoad = (onedrive: boolean) => invoke<string | null>("config_load", { onedrive });
export const configBackupInfo = () => invoke<{ path: string; modified: number | null } | null>("config_backup_info");
/** Ferme vraiment Ruche (même avec la zone de notification). */
export const appQuit = () => invoke<void>("app_quit");

// ---------- Terminal ----------

export type Shell = "powershell" | "cmd";
export const termOpen = (shell: Shell, project: string | null, cols: number, rows: number) =>
  invoke<{ id: number; title: string; cwd: string }>("term_open", { shell, project, cols, rows });
export const termWrite = (id: number, data: string) => invoke<void>("term_write", { id, data });
export const termResize = (id: number, cols: number, rows: number) => invoke<void>("term_resize", { id, cols, rows });
export const termClose = (id: number) => invoke<void>("term_close", { id });
