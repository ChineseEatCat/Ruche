import { useState } from "react";
import { FolderOpen } from "lucide-react";
import { navigate, setState, toast, useApp } from "../../lib/store";
import { dbPickFile, dbRemove, dbSave, dbTest, type DbConnection, type DbDriver } from "../../lib/tauri";
import { DRIVERS, isLocal } from "./databases";

const btn =
  "h-[34px] inline-flex items-center justify-center gap-2 px-3.5 rounded-[8px] font-semibold border border-border bg-surface text-text hover:bg-surface-2 disabled:opacity-40";
const primary = `${btn} border-accent bg-accent text-white hover:bg-accent hover:brightness-110`;
const input = "h-[34px] px-3 rounded-[8px] border border-border bg-bg text-text outline-none focus:border-border-strong min-w-0";
const label = "text-text-2";

function PathPicker({ value, placeholder, onPick }: { value: string | null; placeholder: string; onPick: () => void }) {
  return (
    <div className="flex gap-1.5 min-w-0">
      <span className={`${input} flex-1 flex items-center truncate ${value ? "" : "text-text-3"}`} title={value ?? undefined}>
        {value ?? placeholder}
      </span>
      <button className={`${btn} w-[34px] px-0`} title="Choisir le fichier" onClick={onPick}>
        <FolderOpen size={15} />
      </button>
    </div>
  );
}

/** Nouvelle connexion ou modification : mot de passe envoyé à Rust, rangé dans le Gestionnaire d'identification. */
export default function ConnectionForm({ initial, onClose }: { initial: DbConnection; onClose: () => void }) {
  const profiles = useApp((s) => s.profiles);
  const [c, setC] = useState(initial);
  const [password, setPassword] = useState("");
  const [clearPassword, setClearPassword] = useState(false);
  const [roTouched, setRoTouched] = useState(!!initial.id);
  const [confirm, setConfirm] = useState(false);
  const [busy, setBusy] = useState(false);
  const isNew = !initial.id;

  // Lecture seule proposée d'office pour une base distante (ou derrière SSH), tant qu'on n'y a pas touché
  const set = (patch: Partial<DbConnection>) =>
    setC((prev) => {
      const next = { ...prev, ...patch };
      if (!roTouched && next.driver !== "sqlite") next.readOnly = !isLocal(next.host) || !!next.ssh;
      return next;
    });

  const setDriver = (driver: DbDriver) =>
    set({ driver, port: c.port === DRIVERS[c.driver].port ? DRIVERS[driver].port : c.port, user: driver === "postgres" && c.user === "root" ? "postgres" : c.user });

  const pick = async (kind: "sqlite" | "key") => {
    const path = await dbPickFile(kind).catch(() => null);
    if (!path) return;
    if (kind === "sqlite") set({ file: path, name: c.name || path.split(/[\\/]/).pop()!.replace(/\.\w+$/, "") });
    else set({ ssh: { ...c.ssh!, key: path } });
  };

  const save = async () => {
    setBusy(true);
    try {
      const list = await dbSave({ ...c, name: c.name.trim() || c.host || "Base" }, password || null, clearPassword);
      setState({ dbConnections: list });
      // Nouvelle connexion : la dernière de la liste
      const saved = isNew ? list[list.length - 1] : list.find((x) => x.id === c.id)!;
      onClose();
      navigate({ module: "databases", sub: saved.id });
      dbTest(saved.id)
        .then((v) => toast(`Connexion réussie · ${v}`))
        .catch((e) => toast(`Connexion impossible : ${e}`));
    } catch (e) {
      toast(String(e));
    } finally {
      setBusy(false);
    }
  };

  const remove = () =>
    dbRemove(c.id)
      .then((list) => {
        setState({ dbConnections: list });
        onClose();
        navigate({ module: "databases" });
      })
      .catch((e) => toast(String(e)));

  const toggle = (list: string[], id: string) => (list.includes(id) ? list.filter((x) => x !== id) : [...list, id]);
  const chip = (on: boolean) =>
    `h-[30px] px-3 rounded-[7px] border text-[13px] font-medium ${on ? "border-accent bg-accent-soft text-text" : "border-border text-text-2 hover:bg-surface-2"}`;

  return (
    <div className="fixed inset-0 z-40 grid place-items-center bg-black/50 anim-overlay" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div role="dialog" aria-label="Connexion" className="w-[560px] max-h-[90vh] overflow-y-auto flex flex-col gap-4 p-5 bg-surface border border-border rounded-[10px]">
        <h2 className="text-[17px] font-semibold">{isNew ? "Nouvelle connexion" : `Modifier ${initial.name}`}</h2>

        <div className="grid grid-cols-[120px_1fr] items-center gap-x-4 gap-y-3">
          <span className={label}>Type</span>
          <select className={input} value={c.driver} onChange={(e) => setDriver(e.target.value as DbDriver)}>
            {(Object.keys(DRIVERS) as DbDriver[]).map((d) => (
              <option key={d} value={d}>
                {DRIVERS[d].name}
              </option>
            ))}
          </select>

          <span className={label}>Nom</span>
          <input className={input} value={c.name} maxLength={80} placeholder="Ma base locale" onChange={(e) => set({ name: e.target.value })} />

          {c.driver === "sqlite" ? (
            <>
              <span className={label}>Fichier</span>
              <PathPicker value={c.file} placeholder="Choisir une base SQLite…" onPick={() => pick("sqlite")} />
            </>
          ) : (
            <>
              <span className={label}>Hôte</span>
              <div className="flex gap-1.5 min-w-0">
                <input className={`${input} flex-1`} value={c.host} onChange={(e) => set({ host: e.target.value })} />
                <input
                  className={`${input} w-[90px]`}
                  type="number"
                  min={1}
                  max={65535}
                  value={c.port}
                  aria-label="Port"
                  onChange={(e) => set({ port: Number(e.target.value) })}
                />
              </div>

              <span className={label}>Utilisateur</span>
              <input
                className={input}
                value={c.user}
                placeholder={c.driver === "mssql" ? "Vide : authentification Windows" : undefined}
                onChange={(e) => set({ user: e.target.value })}
              />

              <span className={label}>Mot de passe</span>
              <div className="flex flex-col gap-1.5 min-w-0">
                <input
                  className={input}
                  type="password"
                  autoComplete="new-password"
                  value={password}
                  disabled={clearPassword}
                  placeholder={c.hasPassword ? "Enregistré · laisser vide pour le garder" : "Aucun"}
                  onChange={(e) => setPassword(e.target.value)}
                />
                {c.hasPassword && (
                  <label className="flex items-center gap-2 text-[12.5px] text-text-2">
                    <input type="checkbox" checked={clearPassword} onChange={(e) => setClearPassword(e.target.checked)} />
                    Effacer le mot de passe enregistré
                  </label>
                )}
                <span className="text-[12px] text-text-3">Rangé dans le Gestionnaire d'identification Windows, jamais dans les fichiers de Ruche.</span>
              </div>

              <span className={label}>Base</span>
              <input
                className={input}
                value={c.database ?? ""}
                placeholder={c.driver === "postgres" ? "postgres" : c.driver === "mssql" ? "Base par défaut du compte" : "Toutes"}
                onChange={(e) => set({ database: e.target.value || null })}
              />

              <span className={label}>Tunnel SSH</span>
              <label className="flex items-center gap-2 text-[13px] text-text-2">
                <input type="checkbox" checked={!!c.ssh} onChange={(e) => set({ ssh: e.target.checked ? { host: "", port: 22, user: "", key: null } : null })} />
                Passer par un serveur SSH (base distante)
              </label>

              {c.ssh && (
                <>
                  <span className={label}>Serveur SSH</span>
                  <div className="flex gap-1.5 min-w-0">
                    <input className={`${input} w-[110px]`} placeholder="utilisateur" value={c.ssh.user} onChange={(e) => set({ ssh: { ...c.ssh!, user: e.target.value } })} />
                    <span className="self-center text-text-3">@</span>
                    <input className={`${input} flex-1`} placeholder="serveur.example.com" value={c.ssh.host} onChange={(e) => set({ ssh: { ...c.ssh!, host: e.target.value } })} />
                    <input
                      className={`${input} w-[70px]`}
                      type="number"
                      aria-label="Port SSH"
                      value={c.ssh.port}
                      onChange={(e) => set({ ssh: { ...c.ssh!, port: Number(e.target.value) } })}
                    />
                  </div>
                  <span className={label}>Clé privée</span>
                  <PathPicker value={c.ssh.key} placeholder="Agent SSH ou clé par défaut" onPick={() => pick("key")} />
                </>
              )}
            </>
          )}

          <span className={label}>Sécurité</span>
          <label className="flex items-center gap-2 text-[13px] text-text-2">
            <input
              type="checkbox"
              checked={c.readOnly}
              onChange={(e) => {
                setRoTouched(true);
                setC({ ...c, readOnly: e.target.checked });
              }}
            />
            Lecture seule (conseillé pour une base distante)
          </label>

          <span className={`${label} self-start mt-1.5`}>Profils</span>
          <div className="flex flex-wrap gap-1.5">
            {profiles.map((p) => (
              <button key={p.id} className={chip(c.profileIds.includes(p.id))} onClick={() => setC({ ...c, profileIds: toggle(c.profileIds, p.id) })}>
                <span className="inline-block w-2 h-2 rounded-full mr-1.5" style={{ background: p.color }} />
                {p.name}
              </button>
            ))}
          </div>
        </div>

        <div className="flex items-center gap-2 pt-1">
          {!isNew &&
            (confirm ? (
              <span className="flex items-center gap-3 text-[13px]">
                <span className="text-text-2">Supprimer la connexion et son mot de passe ?</span>
                <button className="font-semibold text-red hover:underline" onClick={remove}>
                  Supprimer
                </button>
                <button className="text-text-2 hover:underline" onClick={() => setConfirm(false)}>
                  Non
                </button>
              </span>
            ) : (
              <button className="text-[13px] font-semibold text-red hover:underline" onClick={() => setConfirm(true)}>
                Supprimer
              </button>
            ))}
          <span className="flex-1" />
          <button className={btn} onClick={onClose}>
            Annuler
          </button>
          <button className={primary} disabled={busy} onClick={save}>
            {busy ? "Enregistrement…" : "Enregistrer et tester"}
          </button>
        </div>
      </div>
    </div>
  );
}
