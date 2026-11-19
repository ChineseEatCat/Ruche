import { useEffect, useState } from "react";
import { Calendar, Database, FolderGit2, FolderOpen, Globe, RotateCcw, Trash2 } from "lucide-react";
import { setState, toast, useApp } from "../../lib/store";
import { LOCKABLE, lockSetPin, lockStatus, restore, trashDelete, trashList, type TrashItem, type TrashKind } from "../../lib/features";
import { loadProjects } from "../projects/projects";
import { loadDatabases } from "../databases/databases";
import { ago } from "../projects/projects";

const btn =
  "h-[32px] inline-flex items-center gap-1.5 px-3 rounded-[7px] text-[13px] font-medium border border-border bg-surface text-text hover:bg-surface-2 disabled:opacity-40 disabled:pointer-events-none";
const input = "h-[32px] px-3 rounded-[7px] border border-border bg-bg text-text outline-none focus:border-border-strong";

function Section({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section className="mt-8">
      <h2 className="text-[11px] font-semibold uppercase tracking-[.06em] text-text-3 mb-2.5">{title}</h2>
      <div className="bg-surface border border-border rounded-[10px] divide-y divide-border">{children}</div>
    </section>
  );
}

function Row({ label, hint, children }: { label: string; hint?: string; children: React.ReactNode }) {
  return (
    <div className="flex items-center gap-6 px-5 py-4 min-h-[64px]">
      <div className="flex-1 min-w-0">
        <div className="font-medium">{label}</div>
        {hint && <div className="text-[13px] text-text-3 mt-0.5">{hint}</div>}
      </div>
      {children}
    </div>
  );
}

// ---------- Verrouillage ----------

export function LockSection() {
  const lock = useApp((s) => s.lock);
  const [status, setStatus] = useState<{ hello: boolean; pin: boolean } | null>(null);
  const [pin, setPin] = useState("");
  const reload = () => lockStatus().then(setStatus, () => {});
  useEffect(() => {
    reload();
  }, []);
  const set = (patch: Partial<typeof lock>) => setState((s) => ({ lock: { ...s.lock, ...patch } }));
  const canLock = !!status && (status.hello || status.pin);

  return (
    <Section title="Verrouillage">
      <Row
        label="Verrouiller les sections sensibles"
        hint={
          status?.hello
            ? "Déverrouillage par Windows Hello (visage, empreinte ou code PIN de Windows)."
            : "Windows Hello n'est pas configuré sur ce PC : définis un code ci-dessous."
        }
      >
        <button
          role="switch"
          aria-checked={lock.enabled}
          disabled={!canLock && !lock.enabled}
          onClick={() => setState((s) => ({ lock: { ...s.lock, enabled: !s.lock.enabled }, unlocked: true }))}
          className={`w-10 h-[22px] rounded-full p-0.5 transition-colors disabled:opacity-40 ${lock.enabled ? "bg-accent" : "bg-border"}`}
        >
          <span className={`block w-[18px] h-[18px] rounded-full bg-white transition-transform ${lock.enabled ? "translate-x-[18px]" : ""}`} />
        </button>
      </Row>
      <div className="px-5 py-4 flex flex-col gap-2.5">
        <div className="font-medium">Sections verrouillées</div>
        <div className="flex flex-wrap gap-2">
          {LOCKABLE.map(([id, name]) => {
            const on = lock.sections.includes(id);
            return (
              <button
                key={id}
                onClick={() => set({ sections: on ? lock.sections.filter((x) => x !== id) : [...lock.sections, id] })}
                className={`h-[30px] px-3 rounded-[7px] border text-[13px] ${on ? "border-accent bg-accent-soft text-text" : "border-border text-text-2 hover:text-text"}`}
              >
                {name}
              </button>
            );
          })}
        </div>
      </div>
      <Row label="Reverrouiller après" hint="Sans activité (souris, clavier). Le bouton cadenas de la barre de titre verrouille tout de suite.">
        <select className={input} value={lock.minutes} onChange={(e) => set({ minutes: Number(e.target.value) })}>
          {[0, 5, 10, 15, 30, 60].map((m) => (
            <option key={m} value={m}>
              {m ? `${m} min` : "Jamais"}
            </option>
          ))}
        </select>
      </Row>
      <Row label="Code de Ruche" hint={status?.pin ? "Un code est défini (rangé dans le Gestionnaire d'identification Windows)." : "4 à 12 chiffres, utile sans Windows Hello."}>
        <form
          className="flex gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            lockSetPin(pin).then(() => (setPin(""), reload(), toast("Code enregistré")), (e) => toast(String(e)));
          }}
        >
          <input type="password" inputMode="numeric" maxLength={12} placeholder="Nouveau code" className={`${input} w-[140px]`} value={pin} onChange={(e) => setPin(e.target.value.replace(/\D/g, ""))} />
          <button className={btn} disabled={pin.length < 4}>
            Enregistrer
          </button>
          {status?.pin && (
            <button type="button" className={btn} onClick={() => lockSetPin(null).then(reload)}>
              Retirer
            </button>
          )}
        </form>
      </Row>
    </Section>
  );
}

// ---------- Corbeille ----------

const ICONS: Record<TrashKind, typeof Globe> = { project: FolderGit2, db: Database, webspace: Globe, category: FolderOpen, event: Calendar };
const KINDS: Record<TrashKind, string> = { project: "Projet", db: "Connexion", webspace: "Espace web", category: "Catégorie", event: "Événement" };

export function TrashSection() {
  const [items, setItems] = useState<TrashItem[] | null>(null);
  const [confirm, setConfirm] = useState(false);
  const load = () => trashList().then(setItems, (e) => toast(String(e)));
  useEffect(() => {
    load();
  }, []);

  const back = (i: TrashItem) =>
    restore(i.id).then(async () => {
      if (i.kind === "project") await loadProjects();
      if (i.kind === "db") await loadDatabases();
      toast(`${i.label} restauré`);
      load();
    }, (e) => toast(String(e)));

  return (
    <Section title="Corbeille">
      {!items?.length ? (
        <p className="px-5 py-4 text-text-3">Vide. Les projets, connexions, espaces, catégories et événements supprimés restent ici 30 jours.</p>
      ) : (
        <>
          {items.map((i) => {
            const Icon = ICONS[i.kind];
            return (
              <div key={i.id} className="group flex items-center gap-3 px-5 py-2.5">
                <Icon size={16} className="text-text-2 flex-none" />
                <div className="flex-1 min-w-0">
                  <div className="font-medium truncate">{i.label}</div>
                  <div className="text-[12.5px] text-text-3">
                    {KINDS[i.kind]} · supprimé {ago(i.deleted)}
                    {i.kind === "project" && " · le dossier n'a pas été touché"}
                  </div>
                </div>
                <button className={btn} onClick={() => back(i)}>
                  <RotateCcw size={13} />
                  Restaurer
                </button>
                <button className={`${btn} opacity-0 group-hover:opacity-100`} title="Supprimer définitivement" onClick={() => trashDelete(i.id).then(load)}>
                  <Trash2 size={13} />
                </button>
              </div>
            );
          })}
          <div className="flex items-center px-5 py-3">
            <span className="flex-1 text-[12.5px] text-text-3">Supprimés définitivement après 30 jours.</span>
            {confirm ? (
              <button className={`${btn} text-red`} onClick={() => trashDelete().then(() => (setConfirm(false), load()))}>
                Tout supprimer définitivement ?
              </button>
            ) : (
              <button className={btn} onClick={() => setConfirm(true)}>
                Vider la corbeille
              </button>
            )}
          </div>
        </>
      )}
    </Section>
  );
}
