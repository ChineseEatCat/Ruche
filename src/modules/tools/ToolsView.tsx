import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Check, Download, ExternalLink, LayoutGrid, List, Package, RefreshCw, Wrench } from "lucide-react";
import { tools, type Tool } from "../../data/tools";
import { getState, setState, toast, useApp, type Offer } from "../../lib/store";
import { notify } from "../notifications/bus";
import { wingetInstall, wingetStatus, type PackageState } from "../../lib/tauri";
import DevTools from "./DevTools";

const pill = "text-[11.5px] font-semibold px-2 py-[3px] rounded-[6px] border whitespace-nowrap";
const categoryPill = `${pill} bg-surface-2 text-text-2 border-border`;
const freePill = `${pill} text-yellow bg-yellow/10 border-yellow/25`;

const tab = "h-[34px] flex items-center gap-2 px-3.5 rounded-[8px] border font-medium";
const btn =
  "h-[30px] inline-flex items-center gap-1.5 px-3 rounded-[7px] font-semibold border border-border bg-surface hover:bg-surface-2 whitespace-nowrap disabled:opacity-40 disabled:pointer-events-none";
const primary = `${btn} bg-accent border-accent text-white hover:bg-accent hover:brightness-110`;
const field = "h-[30px] px-2 rounded-[7px] border border-border bg-bg text-text outline-none focus:border-border-strong";

const open = (url: string) => openUrl(url).catch(() => toast(`Impossible d'ouvrir ${url}`));

// État winget gardé entre deux visites de la vue (l'analyse prend quelques secondes)
let cache: Record<string, PackageState> | null = null;

/** Jours avant l'expiration d'une offre (négatif = expirée). */
export const daysLeft = (expires: string) => Math.ceil((new Date(`${expires}T00:00`).getTime() - Date.now()) / 86_400_000);

/** Au démarrage : offres obtenues qui expirent dans 15 jours au plus (une notification par jour et par offre). */
export function remindOffers() {
  const { offers, notificationHistory } = getState();
  for (const [name, o] of Object.entries(offers)) {
    if (o.status !== "obtained" || !o.expires) continue;
    const left = daysLeft(o.expires);
    if (left > 15) continue;
    const title = left < 0 ? `Offre étudiante ${name} expirée` : `Offre étudiante ${name} : plus que ${left} j`;
    if (notificationHistory.some((n) => n.title === title && Date.now() - n.time < 86_400_000)) continue;
    notify({ module: "tools", title, body: "Renouvelle-la depuis Boîte à outils > Logiciels.", action: { module: "tools" }, level: "warning" });
  }
}

/** Boîte à outils : outils de dev intégrés (rien à installer), et catalogue de logiciels (§6.5). */
export default function ToolsView({ sub }: { sub?: string }) {
  const [mode, setMode] = useState<"list" | "grid">("list");
  const [page, setPage] = useState<"dev" | "catalog">("dev");
  const pageTab = (value: typeof page, label: string, Icon: typeof Wrench) => (
    <button
      aria-pressed={page === value}
      onClick={() => setPage(value)}
      className={`${tab} ${page === value ? "bg-surface-2 text-text border-border-strong" : "border-border text-text-2 hover:text-text"}`}
    >
      <Icon size={15} />
      {label}
    </button>
  );

  return (
    <>
      <div className="flex items-center gap-2 mb-4">
        {pageTab("dev", "Outils intégrés", Wrench)}
        {pageTab("catalog", "Logiciels", Package)}
        <div className="flex-1" />
        {page === "catalog" &&
          (
            [
              { value: "list", label: "Liste", Icon: List },
              { value: "grid", label: "Grille", Icon: LayoutGrid },
            ] as const
          ).map(({ value, label, Icon }) => (
            <button
              key={value}
              aria-pressed={mode === value}
              onClick={() => setMode(value)}
              className={`${tab} ${mode === value ? "bg-surface-2 text-text border-border-strong" : "border-border text-text-2 hover:text-text"}`}
            >
              <Icon size={15} />
              {label}
            </button>
          ))}
      </div>
      {page === "dev" ? <DevTools initial={sub} /> : <Catalog mode={mode} />}
    </>
  );
}

function Catalog({ mode }: { mode: "list" | "grid" }) {
  const [status, setStatus] = useState(cache);
  const [scanning, setScanning] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const [selected, setSelected] = useState<string[]>([]);

  const scan = () => {
    setScanning(true);
    wingetStatus()
      .then((s) => setStatus((cache = s)), (e) => toast(String(e)))
      .finally(() => setScanning(false));
  };
  useEffect(() => {
    if (!cache) scan();
  }, []);

  const install = async (t: Tool, upgrade: boolean) => {
    setBusy(t.winget!);
    try {
      await wingetInstall(t.winget!, upgrade);
      const s = cache?.[t.winget!];
      cache = { ...cache, [t.winget!]: { version: (upgrade && s?.available) || s?.version || "installé", available: null } };
      setStatus(cache);
      toast(`${t.name} ${upgrade ? "mis à jour" : "installé"}`);
    } catch (e) {
      toast(`${t.name} : ${e}`);
    }
    setBusy(null);
  };
  const installAll = async (list: Tool[], upgrade: boolean) => {
    for (const t of list) await install(t, upgrade);
    setSelected([]);
  };

  const missing = (t: Tool) => !!t.winget && !!status && !status[t.winget]?.version;
  const updates = tools.filter((t) => t.winget && status?.[t.winget]?.available);
  const toInstall = tools.filter((t) => selected.includes(t.name) && missing(t));
  const toggle = (t: Tool) => setSelected((s) => (s.includes(t.name) ? s.filter((x) => x !== t.name) : [...s, t.name]));

  /** Case à cocher (logiciel absent) ou état, puis bouton d'action. */
  const actions = (t: Tool) => {
    if (!t.winget) return null;
    const s = status?.[t.winget];
    if (busy === t.winget) return <span className="text-[13px] text-text-2 whitespace-nowrap">{s?.version ? "Mise à jour…" : "Installation…"}</span>;
    if (!status) return <span className="text-[13px] text-text-3">…</span>;
    if (s?.available)
      return (
        <button className={btn} disabled={!!busy} onClick={() => install(t, true)} title={`${s.version} → ${s.available}`}>
          <RefreshCw size={13} />
          {s.available}
        </button>
      );
    if (s?.version)
      return (
        <span className="inline-flex items-center gap-1 text-[13px] text-green whitespace-nowrap" title={`Version ${s.version}`}>
          <Check size={14} />
          Installé
        </span>
      );
    return (
      <button className={btn} disabled={!!busy} onClick={() => install(t, false)}>
        <Download size={13} />
        Installer
      </button>
    );
  };
  const checkbox = (t: Tool) =>
    missing(t) ? (
      <input type="checkbox" className="flex-none" checked={selected.includes(t.name)} onChange={() => toggle(t)} title="Ajouter à la sélection" />
    ) : (
      <span className="w-[13px] flex-none" />
    );

  return (
    <div className="flex flex-col gap-4">
      <Offers />

      <div className="flex flex-wrap items-center gap-2">
        <p className="flex-1 min-w-[260px] text-[12.5px] text-text-3">
          Installation avec winget : en installant, tu acceptes la licence du logiciel. Windows peut demander les droits administrateur.
        </p>
        <button className={btn} disabled={scanning || !!busy} onClick={scan}>
          <RefreshCw size={13} className={scanning ? "animate-spin" : ""} />
          {scanning ? "Analyse…" : "Actualiser"}
        </button>
        {updates.length > 0 && (
          <button className={btn} disabled={!!busy} onClick={() => installAll(updates, true)}>
            Tout mettre à jour ({updates.length})
          </button>
        )}
        <button className={primary} disabled={!toInstall.length || !!busy} onClick={() => installAll(toInstall, false)}>
          <Download size={13} />
          Installer la sélection{toInstall.length ? ` (${toInstall.length})` : ""}
        </button>
      </div>

      {mode === "list" ? (
        <div className="-mx-3">
          {tools.map((t) => (
            <div key={t.name} className="group h-[52px] flex items-center gap-3.5 px-3 border-b border-border hover:bg-hover">
              {checkbox(t)}
              <button className="w-40 flex-none flex items-center gap-1.5 font-semibold text-left truncate hover:underline" title={t.url} onClick={() => open(t.url)}>
                {t.name}
                <ExternalLink size={13} className="flex-none text-text-3 opacity-0 group-hover:opacity-100" />
              </button>
              <span className="flex-1 min-w-0 truncate text-text-2">{t.description}</span>
              <span className={categoryPill}>{t.category}</span>
              {t.studentFree && <span className={freePill}>Gratuit étudiant</span>}
              <span className="w-[110px] flex-none flex justify-end">{actions(t)}</span>
            </div>
          ))}
        </div>
      ) : (
        <div className="grid gap-3.5 grid-cols-[repeat(auto-fill,minmax(240px,1fr))]">
          {tools.map((t) => (
            <div key={t.name} className="group flex flex-col items-start gap-2 p-3.5 rounded-[10px] bg-surface border border-border hover:bg-surface-2 hover:border-border-strong">
              <div className="w-full flex items-center gap-2">
                {checkbox(t)}
                <button className="flex-1 flex items-center gap-1.5 font-semibold text-left truncate hover:underline" title={t.url} onClick={() => open(t.url)}>
                  {t.name}
                  <ExternalLink size={13} className="flex-none text-text-3 opacity-0 group-hover:opacity-100" />
                </button>
              </div>
              <p className="flex-1 text-[13px] text-text-2">{t.description}</p>
              <div className="w-full flex flex-wrap items-center gap-1.5">
                <span className={categoryPill}>{t.category}</span>
                {t.studentFree && <span className={freePill}>Gratuit étudiant</span>}
                <span className="flex-1" />
                {actions(t)}
              </div>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

const STATUS: { value: Offer["status"]; label: string }[] = [
  { value: "todo", label: "À demander" },
  { value: "requested", label: "Demandée" },
  { value: "obtained", label: "Obtenue" },
];

/** Offres étudiantes à demander : statut et date d'expiration notés à la main, rappel avant la fin. */
function Offers() {
  const offers = useApp((s) => s.offers);
  const update = (name: string, patch: Partial<Offer>) =>
    setState((s) => ({ offers: { ...s.offers, [name]: { ...(s.offers[name] ?? { status: "todo", expires: "" }), ...patch } } }));

  return (
    <section className="flex flex-col gap-1 p-4 bg-surface border border-border rounded-[10px]">
      <h2 className="font-semibold">Offres étudiantes</h2>
      <p className="text-[12.5px] text-text-3 mb-1">Note la date de fin de chaque offre : Ruche te prévient 15 jours avant pour la renouveler.</p>
      {tools
        .filter((t) => t.offer)
        .map((t) => {
          const o = offers[t.name] ?? { status: "todo", expires: "" };
          const left = o.status === "obtained" && o.expires ? daysLeft(o.expires) : null;
          return (
            <div key={t.name} className="flex flex-wrap items-center gap-3 min-h-9">
              <span className="w-[100px] font-medium">{t.name}</span>
              <select className={field} value={o.status} onChange={(e) => update(t.name, { status: e.target.value as Offer["status"] })}>
                {STATUS.map((s) => (
                  <option key={s.value} value={s.value}>
                    {s.label}
                  </option>
                ))}
              </select>
              {o.status === "obtained" && (
                <label className="flex items-center gap-2 text-[13px] text-text-2">
                  Expire le
                  <input type="date" className={field} value={o.expires} onChange={(e) => update(t.name, { expires: e.target.value })} />
                </label>
              )}
              {left !== null && (
                <span className={`text-[13px] ${left <= 15 ? "text-yellow" : "text-text-3"}`}>
                  {left < 0 ? "Expirée" : left === 0 ? "Expire aujourd'hui" : `Encore ${left} j`}
                </span>
              )}
              <span className="flex-1" />
              <button className={btn} onClick={() => open(t.offer!)}>
                <ExternalLink size={13} />
                {o.status === "obtained" ? "Renouveler" : "Faire la demande"}
              </button>
            </div>
          );
        })}
    </section>
  );
}
