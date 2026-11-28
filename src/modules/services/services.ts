import { scanLines } from "../projects/errors";
import { listen } from "@tauri-apps/api/event";
import { getState, setState, toast, type State } from "../../lib/store";
import {
  serviceLogs,
  serviceRestart,
  serviceStart,
  serviceStatus,
  serviceStop,
  servicesConfig,
  type ServiceKind,
  type ServiceStatus,
  type ServicesConfig,
} from "../../lib/tauri";

const MAX_LINES = 500;

/** Types de services que l'on peut ajouter (même liste que `KINDS` côté Rust). */
/** Couleur du point de statut d'un service. */
export const DOT = { running: "bg-green", stopped: "bg-text-3", error: "bg-red" };

export const SERVICE_KINDS: Record<ServiceKind, string> = {
  apache: "Apache",
  php: "PHP",
  mysql: "MySQL",
  mariadb: "MariaDB",
  postgres: "PostgreSQL",
  mongodb: "MongoDB",
  redis: "Redis",
};

export async function loadServices() {
  try {
    const [config, status] = await Promise.all([servicesConfig(), serviceStatus()]);
    setState({ servicesConfig: config, serviceStatus: status });
  } catch (e) {
    toast(`Services : ${e}`);
  }
}

export const setServicesConfig = (config: ServicesConfig) => setState({ servicesConfig: config });

/** Exécute une action de configuration, met l'état à jour, affiche l'erreur éventuelle. */
export const configure = (action: () => Promise<ServicesConfig>) =>
  action()
    .then(setServicesConfig)
    .catch((e) => toast(String(e)));

export const statusOf = (s: State, id: string): ServiceStatus["state"] =>
  s.serviceStatus.find((x) => x.id === id)?.state ?? "stopped";

// Les scripts npm des projets (`project:<id>`) ne comptent pas parmi les services
export const runningCount = (s: State) => s.serviceStatus.filter((x) => x.state === "running" && !x.id.startsWith("project:")).length;

const run = (fn: (id: string) => Promise<void>, id: string) => fn(id).catch((e) => toast(String(e)));
export const start = (id: string) => run(serviceStart, id);
export const stop = (id: string) => run(serviceStop, id);
export const restart = (id: string) => run(serviceRestart, id);

export async function loadLogs(id: string) {
  const lines = await serviceLogs(id);
  setState((s) => ({ serviceLogs: { ...s.serviceLogs, [id]: lines } }));
}

/** Statuts et logs en direct envoyés par Rust. */
export const listenServices = () => [
  listen<ServiceStatus[]>("service-status", ({ payload }) => setState({ serviceStatus: payload })),
  listen<{ id: string; line: string }>("service-log", ({ payload: { id, line } }) => {
    const lines = getState().serviceLogs[id] ?? [];
    scanLines([line]); // erreurs de php -S
    setState((s) => ({ serviceLogs: { ...s.serviceLogs, [id]: [...lines.slice(-(MAX_LINES - 1)), line] } }));
  }),
];
