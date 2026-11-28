import { Fragment, useEffect, useRef, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Container as ContainerIcon, Play, RefreshCw, RotateCw, ScrollText, Square } from "lucide-react";
import { toast } from "../../lib/store";
import { dockerAction, dockerContainers, dockerInfo, dockerLogs, dockerStartDesktop, type Container, type DockerInfo } from "../../lib/tauri";
import type { ModuleDef } from "../registry";

const btn =
  "h-[32px] inline-flex items-center gap-1.5 px-3 rounded-[7px] font-semibold border border-border bg-surface text-text hover:bg-surface-2 disabled:opacity-40 disabled:pointer-events-none";
const primary = `${btn} border-accent bg-accent text-white hover:bg-accent hover:brightness-110`;
const iconBtn = "w-[30px] h-[30px] rounded-[6px] grid place-items-center text-text-2 hover:bg-hover hover:text-text disabled:opacity-40 disabled:pointer-events-none";

const dot = (state: string) => (state === "running" ? "bg-green" : state === "paused" || state === "restarting" ? "bg-yellow" : "bg-text-3");

/** Logs d'un conteneur, rafraîchis toutes les 2 s tant qu'ils sont ouverts. */
function Logs({ id }: { id: string }) {
  const [text, setText] = useState<string | null>(null);
  const box = useRef<HTMLPreElement>(null);
  useEffect(() => {
    // Pas de nouvelle demande tant que la précédente attend : un moteur Docker figé bloquerait une tâche à chaque tour
    let pending = false;
    const load = () => {
      if (pending) return;
      pending = true;
      dockerLogs(id)
        .then(setText, (e) => setText(String(e)))
        .finally(() => (pending = false));
    };
    load();
    const t = setInterval(load, 2000);
    return () => clearInterval(t);
  }, [id]);
  useEffect(() => {
    const el = box.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [text]);
  return (
    <pre ref={box} className="max-h-[300px] overflow-auto px-4 py-3 bg-bg text-[12px] leading-[1.5] font-mono text-text-2 whitespace-pre-wrap select-text">
      {text === null ? "Chargement…" : text.trim() || "Aucun log."}
    </pre>
  );
}

/** Conteneurs Docker (§11.3) : liste, démarrer / arrêter / redémarrer, logs. */
export default function DockerView(_: { module: ModuleDef; sub?: string }) {
  const [info, setInfo] = useState<DockerInfo | null>(null);
  const [list, setList] = useState<Container[] | null>(null);
  const [logs, setLogs] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);

  const pending = useRef(false);
  const refresh = async () => {
    if (pending.current) return; // demande précédente encore en attente (moteur figé)
    pending.current = true;
    try {
      const i = await dockerInfo().catch(() => null);
      setInfo(i);
      if (i?.running) await dockerContainers().then(setList, (e) => toast(`Docker : ${e}`));
    } finally {
      pending.current = false;
    }
  };
  useEffect(() => {
    refresh();
    const t = setInterval(refresh, 4000);
    return () => clearInterval(t);
  }, []);

  const act = async (c: Container, action: "start" | "stop" | "restart") => {
    setBusy(c.id);
    try {
      await dockerAction(c.id, action);
      await refresh();
    } catch (e) {
      toast(`${c.name} : ${e}`);
    } finally {
      setBusy(null);
    }
  };

  if (!info) return <p className="text-text-3">Recherche de Docker…</p>;

  const header = (
    <div className="flex items-center gap-2">
      <h1 className="flex-1 text-[26px] font-bold tracking-[-0.02em]">Docker</h1>
      {info.version && <span className="text-[12.5px] text-text-3">Moteur {info.version}</span>}
      <button className={btn} onClick={refresh}>
        <RefreshCw size={14} />
        Actualiser
      </button>
    </div>
  );

  if (!info.running) {
    return (
      <div className="flex flex-col gap-5">
        {header}
        <div className="flex items-center gap-4 p-5 rounded-[10px] border border-border bg-surface">
          <ContainerIcon size={26} className="text-text-3 flex-none" />
          <div className="flex-1">
            <div className="font-semibold">{info.installed ? "Docker Desktop n'est pas lancé" : "Docker Desktop n'est pas installé"}</div>
            <div className="text-[13px] text-text-2">
              {info.installed ? "Lance-le : la liste des conteneurs apparaîtra dès que le moteur répond." : "Il faut Docker Desktop pour gérer des conteneurs (gratuit pour les étudiants)."}
            </div>
          </div>
          {info.installed ? (
            <button className={primary} onClick={() => dockerStartDesktop().then(() => toast("Docker Desktop démarre…"), (e) => toast(String(e)))}>
              <Play size={14} />
              Lancer Docker Desktop
            </button>
          ) : (
            <button className={primary} onClick={() => openUrl("https://www.docker.com/products/docker-desktop/")}>
              Télécharger Docker Desktop
            </button>
          )}
        </div>
      </div>
    );
  }

  // Regroupement par projet Docker Compose ; les conteneurs isolés à la fin
  const groups = new Map<string, Container[]>();
  for (const c of list ?? []) groups.set(c.compose ?? "", [...(groups.get(c.compose ?? "") ?? []), c]);
  const order = [...groups.keys()].sort((a, b) => (a === "" ? 1 : b === "" ? -1 : a.localeCompare(b)));

  return (
    <div className="flex flex-col gap-5">
      {header}
      {list === null ? (
        <p className="text-text-3">Chargement…</p>
      ) : !list.length ? (
        <p className="text-text-3">Aucun conteneur. Crée-en un avec docker run ou docker compose up.</p>
      ) : (
        order.map((g) => (
          <section key={g || "_"}>
            <h2 className="text-[11px] font-semibold uppercase tracking-[.06em] text-text-3 mb-2">{g ? `Compose · ${g}` : "Conteneurs"}</h2>
            <div className="rounded-[10px] border border-border bg-surface divide-y divide-border overflow-hidden">
              {groups.get(g)!.map((c) => {
                const running = c.state === "running";
                return (
                  <Fragment key={c.id}>
                    <div className="flex items-center gap-3 px-4 py-2.5">
                      <span className={`w-2 h-2 rounded-full flex-none ${dot(c.state)}`} title={c.state} />
                      <div className="flex-1 min-w-0">
                        <div className="font-semibold truncate">{c.name}</div>
                        <div className="text-[12.5px] text-text-3 truncate">
                          {c.image} · {c.status}
                        </div>
                      </div>
                      <div className="flex flex-wrap justify-end gap-1 max-w-[260px]">
                        {c.ports.map((p) => (
                          <span key={p} className="px-1.5 py-0.5 rounded-[5px] bg-surface-2 text-[12px] font-mono text-text-2">
                            {p}
                          </span>
                        ))}
                      </div>
                      <div className="flex gap-0.5">
                        {running ? (
                          <button className={iconBtn} title="Arrêter" disabled={busy === c.id} onClick={() => act(c, "stop")}>
                            <Square size={14} />
                          </button>
                        ) : (
                          <button className={iconBtn} title="Démarrer" disabled={busy === c.id} onClick={() => act(c, "start")}>
                            <Play size={15} />
                          </button>
                        )}
                        <button className={iconBtn} title="Redémarrer" disabled={busy === c.id} onClick={() => act(c, "restart")}>
                          <RotateCw size={14} />
                        </button>
                        <button
                          className={`${iconBtn} ${logs === c.id ? "bg-surface-2 text-text" : ""}`}
                          title="Logs"
                          onClick={() => setLogs(logs === c.id ? null : c.id)}
                        >
                          <ScrollText size={15} />
                        </button>
                      </div>
                    </div>
                    {logs === c.id && <Logs id={c.id} />}
                  </Fragment>
                );
              })}
            </div>
          </section>
        ))
      )}
    </div>
  );
}
