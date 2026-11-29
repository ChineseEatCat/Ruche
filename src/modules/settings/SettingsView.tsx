import { useEffect, useRef, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { ArrowDown, ArrowUp, Check, Search, Upload, X } from "lucide-react";
import { ACCENTS, FONTS, FONT_SIZES, THEMES, type Theme } from "../../lib/appearance";
import { deleteUserFile, saveUserFile, type UserFileKind } from "../../lib/files";
import { getState, setState, setUI, setUser, toast, useApp } from "../../lib/store";
import { AppLogo, Avatar } from "../../components/Identity";
import { modules, orderedSections } from "../registry";
import { configure } from "../services/services";
import { AddServiceCard, NodeCard, ServiceCard } from "../services/ServiceCards";
import { configBackupInfo, configBundle, configLoad, configRestore, configSave, servicesDetect, servicesSetKeepRunning, systemGet, systemSet, uiErrorClear, uiErrorRead, updateCheck, updateInstall, type SystemSettings } from "../../lib/tauri";
import { syncPull } from "../../lib/sync";
import { defaults, flushStore, type Data } from "../../lib/store";
import { ago } from "../projects/projects";
import { LockSection, TrashSection } from "./PrivacySections";
import UsageSection from "./UsageSection";
import AgentSection from "./AgentSection";
import ProfilesSection from "../profiles/ProfilesSection";
import {
  applyWindowProfile,
  profileSize,
  screenInfo,
  SCREEN_PROFILES,
  snapInches,
  type ScreenInfo,
  type WindowSize,
} from "../../lib/window";

const btn =
  "h-[34px] inline-flex items-center gap-2 px-3.5 rounded-[8px] font-semibold border border-border bg-surface text-text hover:bg-surface-2";
const input =
  "h-[34px] px-3 rounded-[8px] border border-border bg-surface text-text outline-none focus:border-border-strong";

/** Système (§6.14) : démarrage avec Windows, zone de notification. Réglages gardés côté Rust (system.json, registre). */
function SystemSection() {
  const closeCheck = useApp((s) => s.closeCheck);
  const idle = useApp((s) => s.ui.webIdleMinutes);
  const [sys, setSys] = useState<SystemSettings | null>(null);
  useEffect(() => {
    systemGet().then(setSys, () => {});
  }, []);
  if (!sys) return null;
  const change = (patch: Partial<SystemSettings>) => systemSet({ ...sys, ...patch }).then(setSys, (e) => toast(String(e)));
  return (
    <Section title="Système">
      <Row label="Démarrer avec Windows" hint="Ruche s'ouvre à la connexion à ta session (réduite, ou cachée près de l'horloge avec l'option ci-dessous).">
        <Switch on={sys.autostart} label="Démarrer avec Windows" onToggle={() => change({ autostart: !sys.autostart })} />
      </Row>
      <Row label="Rester dans la zone de notification" hint="Le bouton ✕ cache Ruche près de l'horloge (Mail, Discord restent connectés). « Quitter » ferme vraiment.">
        <Switch on={sys.closeToTray} label="Rester dans la zone de notification" onToggle={() => change({ closeToTray: !sys.closeToTray })} />
      </Row>
      <Row label="Vérifier avant de fermer" hint="En quittant, Ruche signale les projets avec des fichiers modifiés ou des commits pas encore poussés.">
        <Switch on={closeCheck} label="Vérifier avant de fermer" onToggle={() => setState({ closeCheck: !closeCheck })} />
      </Row>
      <Row label="Fermer les sites inutilisés" hint="Un site caché est mis en pause au bout d'1 min (Mail et Chat exceptés), puis fermé après ce délai. La connexion est gardée.">
        <select className={select} value={idle} onChange={(e) => setState((s) => ({ ui: { ...s.ui, webIdleMinutes: +e.target.value } }))}>
          {[5, 15, 30, 60, 0].map((m) => (
            <option key={m} value={m}>
              {m ? `Après ${m} min` : "Jamais"}
            </option>
          ))}
        </select>
      </Row>
      <UpdateRow />
      <ErrorLogRow />
      <Row label="Raccourci global" hint="Ouvre Ruche et la recherche, même quand Ruche est en arrière-plan.">
        <select className={select} value={sys.shortcut} onChange={(e) => change({ shortcut: e.target.value })}>
          {SHORTCUTS.map(([v, label]) => (
            <option key={v} value={v}>
              {label}
            </option>
          ))}
        </select>
      </Row>
    </Section>
  );
}

/** Mise à jour depuis les releases GitHub : l'installeur est signé, Ruche redémarre après l'installation. */
function UpdateRow() {
  const [version, setVersion] = useState("");
  const [state, setStep] = useState<"idle" | "checking" | "latest" | "installing" | { version: string }>("idle");
  useEffect(() => {
    getVersion().then(setVersion, () => {});
  }, []);
  const check = () => {
    setStep("checking");
    updateCheck().then(
      (u) => setStep(u ? { version: u.version } : "latest"),
      (e) => {
        setStep("idle");
        toast(`Vérification impossible : ${e}`);
      },
    );
  };
  const install = () => {
    setStep("installing");
    updateInstall().catch((e) => {
      setStep("idle");
      toast(`Mise à jour impossible : ${e}`);
    });
  };
  const btn = "h-[34px] px-3.5 rounded-[8px] font-semibold border border-border bg-surface hover:bg-surface-2 disabled:opacity-60";
  return (
    <Row label="Mises à jour" hint={`Version ${version}. ${state === "latest" ? "Ruche est à jour." : "Les nouvelles versions viennent des releases GitHub du dépôt (connexion au module GitHub requise)."}`}>
      {typeof state === "object" ? (
        <button className="h-[34px] px-3.5 rounded-[8px] font-semibold bg-accent text-white" onClick={install}>
          Installer la {state.version} et redémarrer
        </button>
      ) : (
        <button className={btn} disabled={state === "checking" || state === "installing"} onClick={check}>
          {state === "checking" ? "Vérification…" : state === "installing" ? "Installation…" : "Rechercher une mise à jour"}
        </button>
      )}
    </Row>
  );
}

/** Journal des erreurs de l'interface (logs/interface.log), lisible sans chercher le fichier. */
function ErrorLogRow() {
  const [log, setLog] = useState<string | null>(null);
  const show = () => uiErrorRead().then(setLog, (e) => toast(String(e)));
  const small = "h-[30px] px-3 rounded-[7px] text-[13px] font-semibold border border-border bg-surface hover:bg-surface-2";
  return (
    <>
      <Row label="Journal des erreurs" hint="Erreurs de l'interface notées par Ruche (pages qui plantent). Utile pour signaler un problème.">
        <button className={btn} onClick={() => (log === null ? show() : setLog(null))}>
          {log === null ? "Afficher" : "Masquer"}
        </button>
      </Row>
      {log !== null && (
        <div className="flex flex-col gap-2 px-5 py-4">
          <pre className="max-h-[320px] overflow-auto p-3 rounded-[8px] border border-border bg-bg text-[12px] text-text-2 whitespace-pre-wrap break-all">
            {log.trim() || "Aucune erreur notée."}
          </pre>
          {log.trim() && (
            <div className="flex gap-2 justify-end">
              <button className={small} onClick={() => navigator.clipboard.writeText(log).then(() => toast("Journal copié"))}>
                Copier
              </button>
              <button className={small} onClick={() => uiErrorClear().then(() => setLog(""), (e) => toast(String(e)))}>
                Vider
              </button>
            </div>
          )}
        </div>
      )}
    </>
  );
}

const SHORTCUTS: [string, string][] = [
  ["Alt+Space", "Alt + Espace"],
  ["Ctrl+Alt+Space", "Ctrl + Alt + Espace"],
  ["Ctrl+Shift+Space", "Ctrl + Maj + Espace"],
  ["", "Aucun"],
];
const select = "h-[34px] px-3 rounded-[8px] border border-border bg-bg text-text outline-none focus:border-border-strong";

/** Export complet : données de l'interface + fichiers JSON de Rust. Jamais de secret (§9). */
async function exportConfig() {
  const s = getState();
  const data = Object.fromEntries(Object.keys(defaults).map((k) => [k, s[k as keyof Data]]));
  return JSON.stringify({ app: "ruche", version: 1, date: new Date().toISOString(), data, files: await configBundle() }, null, 2);
}

async function importConfig(content: string) {
  const parsed = JSON.parse(content);
  if (parsed?.app !== "ruche" || typeof parsed.data !== "object") throw new Error("ce fichier n'est pas une sauvegarde de Ruche");
  await configRestore(parsed.files ?? {});
  const data = Object.fromEntries(Object.entries(parsed.data).filter(([k]) => k in defaults));
  setState(data as Partial<Data>);
  await flushStore();
  // Recharge : chaque module relit sa configuration
  window.location.reload();
}

/** Paramètres > Données (§6.14) et sauvegarde sur OneDrive (§11.1). */
function DataSection() {
  const [info, setInfo] = useState<{ path: string; modified: number | null } | null | undefined>(undefined);
  const [confirm, setConfirm] = useState<"file" | "onedrive" | null>(null);
  const refresh = () => configBackupInfo().then(setInfo, () => setInfo(null));
  useEffect(() => {
    refresh();
  }, []);

  const save = async (onedrive: boolean) => {
    try {
      const path = await configSave(await exportConfig(), onedrive);
      if (path) toast(onedrive ? "Configuration sauvegardée sur OneDrive" : "Configuration exportée");
      refresh();
    } catch (e) {
      toast(String(e));
    }
  };
  const restore = async (onedrive: boolean) => {
    setConfirm(null);
    try {
      const content = await configLoad(onedrive);
      if (content) await importConfig(content);
    } catch (e) {
      toast(`Restauration impossible : ${e instanceof Error ? e.message : e}`);
    }
  };
  // Restaurer remplace la configuration actuelle : second clic pour confirmer
  const restoreBtn = (from: "file" | "onedrive", label: string) =>
    confirm === from ? (
      <button className={`${btn} text-red`} onClick={() => restore(from === "onedrive")}>
        Remplacer la configuration ?
      </button>
    ) : (
      <button className={btn} onClick={() => setConfirm(from)}>
        {label}
      </button>
    );

  return (
    <Section title="Données">
      <Row label="Exporter / importer" hint="Toute la configuration en JSON : profils, espaces, projets, services, connexions… Sans mot de passe ni jeton, ni fichier .env.">
        <button className={btn} onClick={() => save(false)}>
          Exporter
        </button>
        {restoreBtn("file", "Importer")}
      </Row>
      {info && <SyncRow />}
      {info !== undefined && (
        <Row
          label="Sauvegarde sur OneDrive"
          hint={
            info === null
              ? "OneDrive n'est pas synchronisé sur ce PC."
              : info.modified
                ? `Dernière sauvegarde ${ago(info.modified)} · ${info.path}`
                : `Pas encore de sauvegarde · ${info.path}`
          }
        >
          {info && (
            <>
              <button className={btn} onClick={() => save(true)}>
                Sauvegarder
              </button>
              {info.modified && restoreBtn("onedrive", "Restaurer")}
            </>
          )}
        </Row>
      )}
    </Section>
  );
}

/** Synchronisation avec les autres PC (src/lib/sync.ts). */
function SyncRow() {
  const on = useApp((s) => s.sync);
  const [busy, setBusy] = useState(false);
  const now = () => {
    setBusy(true);
    syncPull()
      .then(async (changed) => {
        if (!changed) return toast("Déjà à jour avec tes autres PC");
        await flushStore();
        window.location.reload(); // chaque module relit sa configuration
      }, (e) => toast(`Synchronisation impossible : ${e}`))
      .finally(() => setBusy(false));
  };
  return (
    <Row
      label="Synchroniser avec mes autres PC"
      hint="Par OneDrive : profils, comptes, espaces, projets, connexions, agenda… fusionnés au démarrage. Ni mots de passe, ni apparence, ni chemins des services. Les projets doivent être au même endroit sur chaque PC."
    >
      {on && (
        <button className={btn} disabled={busy} onClick={now}>
          {busy ? "Synchronisation…" : "Maintenant"}
        </button>
      )}
      <Switch on={on} label="Synchroniser avec mes autres PC" onToggle={() => (on ? setState({ sync: false }) : (setState({ sync: true }), now()))} />
    </Row>
  );
}

function Section({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section className="mt-8">
      <h2 className="text-[11px] font-semibold uppercase tracking-[.06em] text-text-3 mb-2.5">{title}</h2>
      <div className="bg-surface border border-border rounded-[10px] divide-y divide-border">{children}</div>
    </section>
  );
}

/** Ordre des sections de la barre latérale (commun à tous les profils). */
function SectionOrder() {
  const s = useApp((s) => s);
  const list = orderedSections(s);
  const move = (i: number, by: number) => {
    const ids = list.map((x) => x.id);
    [ids[i], ids[i + by]] = [ids[i + by], ids[i]];
    setUI({ sectionOrder: ids });
  };
  const arrow = "w-[30px] h-[30px] rounded-[6px] grid place-items-center text-text-2 hover:bg-hover hover:text-text disabled:opacity-30 disabled:pointer-events-none";
  return (
    <Section title="Barre latérale · ordre des sections">
      {list.map((x, i) => (
        <Row key={x.id} label={x.label}>
          <button className={arrow} title="Monter" aria-label={`Monter ${x.label}`} disabled={i === 0} onClick={() => move(i, -1)}>
            <ArrowUp size={15} />
          </button>
          <button className={arrow} title="Descendre" aria-label={`Descendre ${x.label}`} disabled={i === list.length - 1} onClick={() => move(i, 1)}>
            <ArrowDown size={15} />
          </button>
        </Row>
      ))}
    </Section>
  );
}

function Row({ label, hint, children }: { label: string; hint?: string; children: React.ReactNode }) {
  return (
    <div className="flex items-center gap-6 px-5 py-4 min-h-[64px]">
      <div className="flex-1 min-w-0">
        <div className="font-medium">{label}</div>
        {hint && <div className="text-[13px] text-text-3 mt-0.5 [overflow-wrap:anywhere]">{hint}</div>}
      </div>
      <div className="flex items-center gap-2 flex-none">{children}</div>
    </div>
  );
}

function Segmented<T extends string | number>({
  value,
  options,
  onChange,
}: {
  value: T;
  options: { value: T; label: string }[];
  onChange: (v: T) => void;
}) {
  return (
    <div className="flex gap-1.5">
      {options.map((o) => (
        <button
          key={o.value}
          onClick={() => onChange(o.value)}
          className={`h-[34px] px-3.5 rounded-[8px] border font-medium ${
            o.value === value ? "bg-surface-2 text-text border-border-strong" : "border-border text-text-2 hover:text-text"
          }`}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}

/** Bouton qui ouvre le sélecteur de fichier natif et enregistre le fichier dans le dossier de données. */
function ImportButton({ kind, accept, onSaved }: { kind: UserFileKind; accept: string; onSaved: (path: string, file: File) => void }) {
  const ref = useRef<HTMLInputElement>(null);
  return (
    <>
      <button className={btn} onClick={() => ref.current?.click()}>
        <Upload size={15} />
        Importer
      </button>
      <input
        ref={ref}
        type="file"
        accept={accept}
        hidden
        onChange={async (e) => {
          const file = e.target.files?.[0];
          e.target.value = "";
          if (!file) return;
          try {
            onSaved(await saveUserFile(kind, file), file);
          } catch (err) {
            toast(`Import impossible : ${err}`);
          }
        }}
      />
    </>
  );
}

function RemoveButton({ kind, onRemoved }: { kind: UserFileKind; onRemoved: () => void }) {
  return (
    <button
      className={`${btn} px-2.5`}
      title="Retirer"
      onClick={async () => {
        await deleteUserFile(kind).catch(() => {});
        onRemoved();
      }}
    >
      <X size={15} />
    </button>
  );
}

const IMAGES = ".png,.jpg,.jpeg,.webp,.gif,.svg";

/** Modules qui envoient des notifications (§6.16). */
const NATIVE_MODULES = ["mail", "chat", "services", "docker"];

const fmt = (n: number) => n.toLocaleString("fr-FR");
const sizeText = (s: WindowSize) => (s.maximized ? "plein écran" : `${s.width} × ${s.height}`);

/** Taille de la fenêtre : profils selon la diagonale, la résolution et le zoom Windows. */
function WindowSizeRow() {
  const profile = useApp((s) => s.ui.windowProfile);
  const [screen, setScreen] = useState<ScreenInfo | null>(null);
  useEffect(() => {
    screenInfo().then(setScreen).catch(() => setScreen(null));
  }, []);

  const detected = screen
    ? `${screen.inches ? `${fmt(snapInches(screen.inches))}" · ` : ""}${screen.width} × ${screen.height} · zoom ${Math.round(screen.scale * 100)} %`
    : "Écran non détecté";
  const choose = (id: string) => {
    const windowProfile = id || null;
    setUI({ windowProfile });
    // Le profil est appliqué par useAppearance ; « par défaut » n'y passe pas
    if (!windowProfile) applyWindowProfile(null).catch((e) => toast(String(e)));
  };

  return (
    <Row label="Taille de la fenêtre" hint={`Ton écran : ${detected}.`}>
      <select value={profile ?? ""} onChange={(e) => choose(e.target.value)} className={`${input} max-w-[330px]`} aria-label="Taille de la fenêtre">
        <option value="">Par défaut · 1280 × 800</option>
        {screen && <option value="auto">Adaptée à ton écran · {sizeText(profileSize("auto", screen))}</option>}
        <option value="max">Plein écran (agrandie)</option>
        <optgroup label="Écrans types : diagonale · résolution · zoom">
          {SCREEN_PROFILES.map((p) => (
            <option key={p.id} value={p.id}>
              {fmt(p.inches)}" · {p.width} × {p.height} · {Math.round(p.scale * 100)} % → {screen ? sizeText(profileSize(p.id, screen)) : ""}
            </option>
          ))}
        </optgroup>
      </select>
    </Row>
  );
}

function Switch({ on, label, onToggle }: { on: boolean; label: string; onToggle: () => void }) {
  return (
    <button
      role="switch"
      aria-checked={on}
      aria-label={label}
      onClick={onToggle}
      className={`w-10 h-[22px] rounded-full p-0.5 transition-colors ${on ? "bg-accent" : "bg-border"}`}
    >
      <span className={`block w-[18px] h-[18px] rounded-full bg-white transition-transform ${on ? "translate-x-[18px]" : ""}`} />
    </button>
  );
}

export default function SettingsView() {
  const ui = useApp((s) => s.ui);
  const user = useApp((s) => s.user);
  const activeProfile = useApp((s) => s.activeProfile);
  const profileName = useApp((s) => s.profiles.find((p) => p.id === s.activeProfile)?.name);
  const allModules = useApp((s) => s.modules);
  const notifications = useApp((s) => s.notifications);
  const services = useApp((s) => s.servicesConfig);
  const enabled = allModules[activeProfile] ?? {};

  const toggleModule = (id: string) => {
    const current = getState().modules[activeProfile] ?? {};
    setState((s) => ({ modules: { ...s.modules, [activeProfile]: { ...current, [id]: current[id] === false } } }));
  };

  return (
    <div className="max-w-[760px]">
      <h1 className="text-[26px] font-bold tracking-[-0.02em]">Paramètres</h1>

      <Section title="Apparence">
        <Row label="Thème">
          <select value={ui.theme} onChange={(e) => setUI({ theme: e.target.value as Theme })} className={input}>
            {THEMES.map((t) => (
              <option key={t.id} value={t.id}>
                {t.name}
              </option>
            ))}
          </select>
        </Row>
        <Row label="Couleur d'accent">
          {ACCENTS.map((c) => (
            <button
              key={c}
              title={c}
              onClick={() => setUI({ accent: c })}
              className="w-6 h-6 rounded-full grid place-items-center text-white"
              style={{ background: c }}
            >
              {ui.accent.toLowerCase() === c && <Check size={14} strokeWidth={3} />}
            </button>
          ))}
          <input
            type="color"
            title="Couleur personnalisée"
            value={ui.accent}
            onChange={(e) => setUI({ accent: e.target.value })}
            className="w-8 h-8 bg-transparent cursor-pointer"
          />
        </Row>
        <Row label="Police" hint={ui.customFont ? "Police importée disponible dans la liste." : "Ou importe un fichier .ttf, .otf, .woff2."}>
          <select value={ui.font} onChange={(e) => setUI({ font: e.target.value })} className={input}>
            {FONTS.map((f) => (
              <option key={f} value={f}>
                {f}
              </option>
            ))}
            {ui.customFont && <option value="custom">Police importée</option>}
          </select>
          <ImportButton
            kind="font"
            accept=".ttf,.otf,.woff,.woff2"
            onSaved={(customFont) => setUI({ customFont, font: "custom" })}
          />
          {ui.customFont && (
            <RemoveButton
              kind="font"
              onRemoved={() => setUI({ customFont: null, font: ui.font === "custom" ? "Inter" : ui.font })}
            />
          )}
        </Row>
        <Row label="Taille du texte">
          <Segmented
            value={ui.fontSize}
            options={FONT_SIZES.map((s) => ({ value: s, label: `${s} px` }))}
            onChange={(fontSize) => setUI({ fontSize })}
          />
        </Row>
        <Row label="Densité" hint="Compacte : lignes et marges resserrées, plus de contenu à l'écran.">
          <Segmented
            value={ui.density}
            options={[
              { value: "comfortable" as const, label: "Confortable" },
              { value: "compact" as const, label: "Compacte" },
            ]}
            onChange={(density) => setUI({ density })}
          />
        </Row>
        <WindowSizeRow />
      </Section>

      <Section title="Identité">
        <Row label="Logo de l'application" hint="Affiché en haut de la barre latérale.">
          <AppLogo size={34} />
          <ImportButton kind="logo" accept={IMAGES} onSaved={(appLogo) => setUI({ appLogo })} />
          {ui.appLogo && <RemoveButton kind="logo" onRemoved={() => setUI({ appLogo: null })} />}
        </Row>
        <Row label="Avatar">
          <Avatar size={34} />
          <ImportButton kind="avatar" accept={IMAGES} onSaved={(avatar) => setUser({ avatar })} />
          {user.avatar && <RemoveButton kind="avatar" onRemoved={() => setUser({ avatar: null })} />}
        </Row>
        <Row label="Prénom">
          <input className={`${input} w-[220px]`} value={user.name} onChange={(e) => setUser({ name: e.target.value })} />
        </Row>
        <Row label="Pseudo">
          <input
            className={`${input} w-[220px]`}
            value={user.handle}
            onChange={(e) => setUser({ handle: e.target.value.replace(/^@/, "") })}
          />
        </Row>
      </Section>

      <ProfilesSection />

      {services && (
        <section className="mt-8">
          <h2 className="text-[11px] font-semibold uppercase tracking-[.06em] text-text-3 mb-2.5">Développement · services</h2>
          <div className="grid grid-cols-2 gap-3">
            {services.services.map((svc) => (
              <ServiceCard key={svc.id} svc={svc} />
            ))}
            <NodeCard />
            <AddServiceCard present={services.services.map((s) => s.kind)} />
          </div>
        </section>
      )}

      {services && (
        <Section title="Services · général">
          <Row label="Détection automatique" hint="XAMPP, Laragon, WAMP ou Program Files : complète les chemins manquants.">
            <button className={btn} onClick={() => configure(servicesDetect)}>
              <Search size={15} />
              Détecter
            </button>
          </Row>
          <Row label="Laisser tourner les services" hint="Ne pas arrêter les services à la fermeture de Ruche.">
            <Switch
              on={services.keepRunning}
              label="Laisser tourner les services à la fermeture"
              onToggle={() => configure(() => servicesSetKeepRunning(!services.keepRunning))}
            />
          </Row>
        </Section>
      )}

      <SystemSection />
      <UsageSection />
      <AgentSection />

      <DataSection />

      <LockSection />

      <TrashSection />

      <Section title="Notifications">
        <Row label="Ne pas déranger" hint="Les notifications restent dans le centre, sans notification Windows.">
          <Switch
            on={notifications.dnd}
            label="Ne pas déranger"
            onToggle={() => setState((s) => ({ notifications: { ...s.notifications, dnd: !s.notifications.dnd } }))}
          />
        </Row>
        {NATIVE_MODULES.map((id) => {
          const m = modules.find((x) => x.id === id)!;
          return (
            <Row key={id} label={`Notifications Windows : ${m.name}`} hint="Quand l'application est en arrière-plan.">
              <Switch
                on={notifications.native[id] !== false}
                label={`Notifications Windows ${m.name}`}
                onToggle={() =>
                  setState((s) => ({
                    notifications: {
                      ...s.notifications,
                      native: { ...s.notifications.native, [id]: s.notifications.native[id] === false },
                    },
                  }))
                }
              />
            </Row>
          );
        })}
      </Section>

      <SectionOrder />

      <Section title={`Modules · profil ${profileName}`}>
        {modules
          .filter((m) => !m.required)
          .map((m) => {
            const on = enabled[m.id] !== false;
            const Icon = m.icon;
            return (
              <Row key={m.id} label={m.name}>
                <Icon size={16} className="text-text-3" />
                <Switch on={on} label={m.name} onToggle={() => toggleModule(m.id)} />
              </Row>
            );
          })}
      </Section>
    </div>
  );
}
