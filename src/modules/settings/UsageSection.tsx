import { useState } from "react";
import { Activity } from "lucide-react";
import { getState, toast, useApp } from "../../lib/store";
import { projectStop, resourceUsage, serviceStop, type UsageGroup } from "../../lib/tauri";
import { closeSites } from "../webspaces/WebView";

const btn = "h-[34px] inline-flex items-center gap-2 px-3.5 rounded-[8px] font-semibold border border-border bg-surface text-text hover:bg-surface-2 disabled:opacity-60";
const small = "h-[28px] px-2.5 rounded-[7px] text-[12.5px] font-semibold border border-border bg-surface hover:bg-surface-2";
const mb = (bytes: number) => (bytes >= 1 << 30 ? `${(bytes / (1 << 30)).toFixed(1)} Go` : `${Math.round(bytes / (1 << 20))} Mo`);

function Section({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section className="mt-8">
      <h2 className="text-[11px] font-semibold uppercase tracking-[.06em] text-text-3 mb-2.5">{title}</h2>
      <div className="bg-surface border border-border rounded-[10px] divide-y divide-border">{children}</div>
    </section>
  );
}

/** Nom lisible d'un groupe et action pour le libérer. */
function describe(g: UsageGroup): { name: string; action?: [string, () => Promise<unknown>] } {
  const s = getState();
  if (g.key === "core") return { name: "Ruche" };
  if (g.key === "ui") return { name: "Interface de Ruche" };
  if (g.key.startsWith("site:")) {
    const session = g.key.slice(5);
    if (session === "shared") return { name: "Sites intégrés (Chat, espaces, Drive…)", action: ["Fermer", async () => closeSites((k) => !k.startsWith("mail/"))] };
    const id = session.replace(/^mail-/, "");
    const name = s.mailAccounts.find((a) => a.id === id)?.name ?? session;
    return { name: `Mail · ${name}`, action: ["Fermer", async () => closeSites((k) => k === `mail/${id}`)] };
  }
  // Processus lancé par Ruche : service, script d'un projet, terminal…
  const status = s.serviceStatus.find((x) => x.pid === g.pid);
  const service = status && s.servicesConfig?.services.find((c) => c.id === status.id);
  if (service) return { name: service.name, action: ["Arrêter", () => serviceStop(service.id)] };
  const project = status && s.projects.find((p) => status.id.startsWith(`project:${p.id}`));
  if (project) return { name: `Projet · ${project.name}`, action: ["Arrêter", () => projectStop(project.id)] };
  return { name: /^(powershell|pwsh|cmd)\.exe$/i.test(g.name) ? `Terminal (${g.name})` : g.name };
}

/** Consommation de Ruche : mémoire et processeur de tout ce qu'elle a lancé, avec de quoi libérer le plus gourmand. */
export default function UsageSection() {
  useApp((s) => s.serviceStatus); // noms à jour quand un service s'arrête
  const [groups, setGroups] = useState<UsageGroup[] | null>(null);
  const [busy, setBusy] = useState(false);
  const measure = () => {
    setBusy(true);
    resourceUsage()
      .then(setGroups, (e) => toast(String(e)))
      .finally(() => setBusy(false));
  };
  const total = groups?.reduce((n, g) => n + g.memory, 0) ?? 0;
  return (
    <Section title="Consommation">
      <div className="flex items-center gap-3 px-5 py-4">
        <p className="flex-1 text-[13px] text-text-3">
          {groups ? `${mb(total)} en mémoire au total, ${groups.reduce((n, g) => n + g.cpu, 0).toFixed(1)} % du processeur.` : "Mémoire et processeur de Ruche, des sites intégrés, des services et des terminaux."}
        </p>
        <button className={btn} disabled={busy} onClick={measure}>
          <Activity size={15} />
          {busy ? "Mesure…" : groups ? "Actualiser" : "Mesurer"}
        </button>
      </div>
      {groups && (
        <div className="flex flex-col px-5 py-1 divide-y divide-border">
          {groups.map((g) => {
            const { name, action } = describe(g);
            return (
              <div key={`${g.key}-${g.pid}`} className="flex items-center gap-3 py-2 text-[13.5px]">
                <span className="flex-1 min-w-0 truncate" title={`${g.processes} processus`}>
                  {name}
                </span>
                <span className="w-[120px] flex items-center gap-2">
                  <span className="flex-1 h-[6px] rounded-full bg-surface-2 overflow-hidden">
                    <span className="block h-full bg-accent" style={{ width: `${total ? (g.memory / total) * 100 : 0}%` }} />
                  </span>
                </span>
                <span className="w-[64px] text-right text-text-2">{mb(g.memory)}</span>
                <span className="w-[56px] text-right text-text-3">{g.cpu.toFixed(1)} %</span>
                <span className="w-[84px] text-right">
                  {action && (
                    <button className={small} onClick={() => action[1]().then(() => setTimeout(measure, 1500), (e) => toast(String(e)))}>
                      {action[0]}
                    </button>
                  )}
                </span>
              </div>
            );
          })}
        </div>
      )}
    </Section>
  );
}
