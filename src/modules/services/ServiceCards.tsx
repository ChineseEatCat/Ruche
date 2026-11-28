import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Download, FolderOpen, Plus, Trash2, X } from "lucide-react";
import { toast, useApp } from "../../lib/store";
import {
  serviceAdd,
  serviceDownload,
  serviceDownloadCancel,
  serviceInstalls,
  servicePickBinary,
  servicePickDir,
  serviceReleases,
  serviceRemove,
  serviceSetBinary,
  serviceSetPort,
  nodeDownload,
  nodeInstalls,
  nodeRemove,
  type DownloadKind,
  type Install,
  type NodeInstall,
  type Release,
  type ServiceConfig,
  type ServiceKind,
} from "../../lib/tauri";
import { configure, SERVICE_KINDS, statusOf } from "./services";
import { DOT } from "./ServicesView";

const btn =
  "h-[32px] inline-flex items-center justify-center gap-1.5 px-3 rounded-[7px] font-semibold border border-border bg-surface text-text hover:bg-surface-2 disabled:opacity-40";
const iconBtn = `${btn} w-[32px] px-0`;
const input = "h-[32px] px-2.5 rounded-[7px] border border-border bg-bg text-text outline-none focus:border-border-strong";
const primary = `${btn} bg-accent border-accent text-white hover:bg-accent hover:brightness-110`;

const mb = (bytes: number) => Math.round(bytes / 1_048_576);

/** Dossier propre au type : (libellé, texte quand il n'est pas choisi). */
const DIR_LABEL: Partial<Record<ServiceKind, [string, string]>> = {
  php: ["Dossier servi", "Non choisi"],
  postgres: ["Données", "Non choisi (dossier créé avec initdb)"],
  mongodb: ["Données", "Par défaut : dossier de Ruche"],
  redis: ["Données", "Par défaut : dossier de Ruche"],
};

function Field({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="flex flex-col gap-1.5 min-w-0">
      <span className="text-[11px] font-semibold uppercase tracking-[.06em] text-text-3">{label}</span>
      {children}
    </div>
  );
}

/** Chemin long : une ligne, coupée, complet au survol. */
function PathText({ path, fallback }: { path: string | null; fallback: string }) {
  return (
    <span className="min-w-0 text-[12.5px] text-text-3 truncate" title={path ?? undefined}>
      {path ?? fallback}
    </span>
  );
}

/** Progression du téléchargement en cours pour ce type (événement `service-download`). */
export function useDownloadProgress(kind: DownloadKind) {
  const [progress, setProgress] = useState<{ received: number; total: number } | null>(null);
  useEffect(() => {
    const off = listen<{ kind: string; received: number; total: number }>("service-download", ({ payload }) => {
      if (payload.kind === kind) setProgress(payload);
    });
    return () => {
      off.then((f) => f());
    };
  }, [kind]);
  return [progress, setProgress] as const;
}

/** Barre de progression, avec Annuler tant que l'archive arrive. */
export function DownloadProgress({ kind, progress }: { kind: DownloadKind; progress: { received: number; total: number } }) {
  const pct = Math.min(100, Math.floor((progress.received / Math.max(progress.total, 1)) * 100));
  const done = pct >= 100;
  return (
    <div className="flex items-center gap-2.5">
      <div className="flex-1 h-1.5 rounded-full bg-border overflow-hidden">
        <div className="h-full bg-accent transition-[width]" style={{ width: `${pct}%` }} />
      </div>
      <span className="text-[12.5px] text-text-2 tabular-nums whitespace-nowrap">
        {done ? "Installation…" : `${mb(progress.received)} / ${mb(progress.total)} Mo`}
      </span>
      {!done && (
        <button className={btn} onClick={() => serviceDownloadCancel(kind)}>
          Annuler
        </button>
      )}
    </div>
  );
}

/** Télécharger une version officielle choisie dans la liste de l'éditeur. */
function DownloadPanel({ kind, have, onDownload }: { kind: DownloadKind; have: (version: string) => boolean; onDownload: (version: string) => Promise<unknown> }) {
  const [releases, setReleases] = useState<Release[] | "loading" | null>(null);
  const [version, setVersion] = useState("");
  const [progress, setProgress] = useDownloadProgress(kind);

  const open = () => {
    setReleases("loading");
    serviceReleases(kind)
      .then((list) => {
        setReleases(list);
        setVersion(list[0]?.version ?? "");
      })
      .catch((e) => {
        setReleases(null);
        toast(String(e));
      });
  };

  const start = () => {
    setProgress({ received: 0, total: 1 });
    onDownload(version).finally(() => {
      setProgress(null);
      setReleases(null);
    });
  };

  if (progress) return <DownloadProgress kind={kind} progress={progress} />;

  if (releases === null) {
    return (
      <button className={`${btn} self-start`} onClick={open}>
        <Download size={14} />
        Télécharger une version
      </button>
    );
  }
  if (releases === "loading") return <span className="text-[12.5px] text-text-3">Recherche des versions officielles…</span>;

  const picked = releases.find((r) => r.version === version);
  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex gap-1.5">
        <select value={version} onChange={(e) => setVersion(e.target.value)} className={`${input} flex-1 min-w-0`} aria-label="Version à télécharger">
          {releases.map((r) => (
            <option key={r.version} value={r.version}>
              {r.version}
              {r.note ? ` · ${r.note}` : ""} · {mb(r.size)} Mo{have(r.version) ? " · déjà téléchargée" : ""}
            </option>
          ))}
        </select>
        <button className={primary} disabled={!picked} onClick={start}>
          Télécharger
        </button>
        <button className={iconBtn} title="Fermer" onClick={() => setReleases(null)}>
          <X size={14} />
        </button>
      </div>
      {picked && <span className="text-[12px] text-text-3">Depuis {picked.host}, installée dans le dossier de Ruche.</span>}
    </div>
  );
}

/** Carte d'un service : état, version, port, dossier, téléchargement, retrait. */
export function ServiceCard({ svc }: { svc: ServiceConfig }) {
  const state = useApp((s) => statusOf(s, svc.id));
  const [installs, setInstalls] = useState<Install[]>([]);
  const [confirm, setConfirm] = useState(false);

  useEffect(() => {
    serviceInstalls(svc.kind).then(setInstalls).catch(() => setInstalls([]));
  }, [svc.kind, svc.binary]);

  const dirLabel = DIR_LABEL[svc.kind];
  const known = installs.some((i) => i.binary === svc.binary);
  const downloaded = installs.some((i) => i.downloaded);

  return (
    <div className="flex flex-col gap-3.5 p-4 bg-surface border border-border rounded-[10px] min-w-0">
      <header className="flex items-center gap-2.5">
        <span className={`w-2 h-2 rounded-full flex-none ${DOT[state]}`} />
        <span className="font-semibold text-[15px]">{svc.name}</span>
        <span className="flex-1" />
        <button
          className={iconBtn}
          title={downloaded ? `Retirer ${svc.name} et supprimer ses fichiers téléchargés` : `Retirer ${svc.name} de Ruche (rien n'est désinstallé)`}
          onClick={() => setConfirm(true)}
        >
          <Trash2 size={14} />
        </button>
      </header>

      <Field label="Version">
        <div className="flex gap-1.5">
          {installs.length > 0 ? (
            <select
              value={known ? svc.binary! : ""}
              aria-label={`Version de ${svc.name}`}
              onChange={(e) => e.target.value && configure(() => serviceSetBinary(svc.id, e.target.value))}
              className={`${input} flex-1 min-w-0`}
            >
              {!known && <option value="">{svc.binary ? "Autre programme" : "Aucune"}</option>}
              {[...installs].reverse().map((i) => (
                <option key={i.binary} value={i.binary}>
                  {i.label}
                </option>
              ))}
            </select>
          ) : (
            <span className="flex-1 h-[32px] flex items-center text-[13px] text-text-3">Aucune installation trouvée</span>
          )}
          <button className={iconBtn} title="Choisir un autre .exe" onClick={() => configure(() => servicePickBinary(svc.id))}>
            <FolderOpen size={14} />
          </button>
        </div>
        <PathText path={svc.binary} fallback="Programme non configuré" />
      </Field>

      <div className="flex gap-4">
        <Field label="Port">
          <input
            key={svc.port}
            type="number"
            min={1}
            max={65535}
            defaultValue={svc.port}
            disabled={svc.kind === "apache"}
            title={svc.kind === "apache" ? "Port défini dans httpd.conf (Listen)" : undefined}
            aria-label={`Port de ${svc.name}`}
            onBlur={(e) => {
              const port = Number(e.target.value);
              if (port !== svc.port) configure(() => serviceSetPort(svc.id, port));
            }}
            onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
            className={`${input} w-[96px] disabled:opacity-50`}
          />
        </Field>
        {dirLabel && (
          <div className="flex-1 min-w-0">
            <Field label={dirLabel[0]}>
              <div className="flex items-center gap-1.5">
                <span className="flex-1 min-w-0 flex">
                  <PathText path={svc.dir} fallback={dirLabel[1]} />
                </span>
                <button className={iconBtn} title="Choisir le dossier" onClick={() => configure(() => servicePickDir(svc.id))}>
                  <FolderOpen size={14} />
                </button>
              </div>
            </Field>
          </div>
        )}
      </div>

      <div className="pt-3.5 border-t border-border flex flex-col">
        {confirm ? (
          <div className="flex flex-col gap-2">
            <span className="text-[13px]">
              Retirer {svc.name} de Ruche ?
              {downloaded && <span className="text-text-2"> Ses fichiers téléchargés et leurs bases seront supprimés.</span>}
            </span>
            <div className="flex gap-1.5">
              <button className={`${btn} text-red`} onClick={() => configure(() => serviceRemove(svc.id))}>
                Retirer
              </button>
              <button className={btn} onClick={() => setConfirm(false)}>
                Annuler
              </button>
            </div>
          </div>
        ) : svc.kind === "redis" ? (
          <span className="text-[13px] text-text-3">
            Pas de version Windows officielle de Redis. Docker : image redis téléchargée au premier démarrage, Docker Desktop lancé. WSL2 : <code>sudo apt install redis-server</code> dans ta distribution, puis{" "}
            <code>sudo systemctl disable --now redis-server</code> pour libérer le port. Sinon Memurai ou Laragon.
          </span>
        ) : (
          <DownloadPanel
            kind={svc.kind}
            have={(v) => installs.some((i) => i.downloaded && i.label === `${svc.kind}${v} · Ruche`)}
            onDownload={(v) => configure(() => serviceDownload(svc.kind, v))}
          />
        )}
      </div>
    </div>
  );
}

export const NODE_SOURCES: Record<NodeInstall["source"], string> = { ruche: "Ruche", nvm: "NVM", system: "Système" };

/** Node.js : versions installées et téléchargement. Chaque projet utilise celle qu'il demande (.nvmrc, package.json). */
export function NodeCard() {
  const [installs, setInstalls] = useState<NodeInstall[]>([]);
  const [confirm, setConfirm] = useState<string | null>(null);

  useEffect(() => {
    nodeInstalls().then(setInstalls).catch(() => setInstalls([]));
  }, []);

  const remove = (version: string) => {
    setConfirm(null);
    nodeRemove(version).then(setInstalls).catch((e) => toast(String(e)));
  };

  return (
    <div className="flex flex-col gap-3.5 p-4 bg-surface border border-border rounded-[10px] min-w-0">
      <header>
        <div className="font-semibold text-[15px]">Node.js</div>
        <div className="text-[12.5px] text-text-3 mt-0.5">Chaque projet utilise la version demandée par son .nvmrc ou son package.json.</div>
      </header>

      <Field label="Versions installées">
        {installs.length ? (
          <div className="flex flex-col">
            {installs.map((i) => (
              <div key={i.version} className="h-8 flex items-center gap-2 text-[13px]">
                <span className="font-medium tabular-nums">{i.version}</span>
                <span className="flex-1 text-text-3 truncate" title={i.dir}>
                  {NODE_SOURCES[i.source]}
                </span>
                {i.source === "ruche" &&
                  (confirm === i.version ? (
                    <>
                      <button className="font-semibold text-red hover:underline" onClick={() => remove(i.version)}>
                        Supprimer
                      </button>
                      <button className="text-text-2 hover:underline" onClick={() => setConfirm(null)}>
                        Annuler
                      </button>
                    </>
                  ) : (
                    <button className="text-text-3 hover:text-text" title={`Supprimer Node ${i.version}`} onClick={() => setConfirm(i.version)}>
                      <Trash2 size={14} />
                    </button>
                  ))}
              </div>
            ))}
          </div>
        ) : (
          <span className="text-[13px] text-text-3">Aucune version trouvée</span>
        )}
      </Field>

      <div className="pt-3.5 border-t border-border flex flex-col">
        <DownloadPanel
          kind="node"
          have={(v) => installs.some((i) => i.version === v)}
          onDownload={(v) =>
            nodeDownload(v)
              .then(setInstalls)
              .catch((e) => toast(String(e)))
          }
        />
      </div>
    </div>
  );
}

/** Carte en pointillés : ajoute un service optionnel (installation existante, ou téléchargement ensuite). */
export function AddServiceCard({ present }: { present: ServiceKind[] }) {
  const missing = (Object.keys(SERVICE_KINDS) as ServiceKind[]).filter((k) => !present.includes(k));
  const [kind, setKind] = useState<ServiceKind | "">("");
  if (!missing.length) return null;
  const value = kind && missing.includes(kind) ? kind : missing[0];
  return (
    <div className="flex flex-col justify-center gap-3 p-4 border border-dashed border-border-strong rounded-[10px] min-h-[140px]">
      <div>
        <div className="font-semibold">Ajouter un service</div>
        <div className="text-[12.5px] text-text-3 mt-0.5">Ruche utilise une installation existante ou te propose de la télécharger.</div>
      </div>
      <div className="flex gap-1.5">
        <select value={value} onChange={(e) => setKind(e.target.value as ServiceKind)} className={`${input} flex-1`} aria-label="Service à ajouter">
          {missing.map((k) => (
            <option key={k} value={k}>
              {SERVICE_KINDS[k]}
            </option>
          ))}
        </select>
        <button className={btn} onClick={() => configure(() => serviceAdd(value))}>
          <Plus size={14} />
          Ajouter
        </button>
      </div>
    </div>
  );
}
