import { useEffect, useState } from "react";
import { RefreshCw, Search, X } from "lucide-react";
import { toast, useApp } from "../../lib/store";
import { killPortOwner, portsList, type PortEntry } from "../../lib/tauri";
import type { ModuleDef } from "../registry";

const btn =
  "h-[32px] inline-flex items-center gap-1.5 px-3 rounded-[7px] font-semibold border border-border bg-surface text-text hover:bg-surface-2 disabled:opacity-40 disabled:pointer-events-none";

/** Ports réservés à ce PC (pas joignables depuis le réseau). */
const isLocal = (a: string) => a.startsWith("127.") || a === "[::1]";

/** Ports utilisés (§11.3) : qui écoute sur quel port, arrêt du processus avec confirmation. */
export default function PortsView(_: { module: ModuleDef; sub?: string }) {
  const services = useApp((s) => s.servicesConfig?.services);
  const projects = useApp((s) => s.projects);
  const [list, setList] = useState<PortEntry[] | null>(null);
  const [filter, setFilter] = useState("");
  const [confirm, setConfirm] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const refresh = () => portsList().then(setList, (e) => toast(`Ports : ${e}`));
  useEffect(() => {
    refresh();
    const t = setInterval(refresh, 5000);
    return () => clearInterval(t);
  }, []);

  const rucheName = (id: string) =>
    id.startsWith("project:")
      ? (projects.find((p) => `project:${p.id}` === id)?.name ?? "projet")
      : (services?.find((s) => s.id === id)?.name ?? id);

  const kill = async (e: PortEntry) => {
    setBusy(true);
    try {
      await killPortOwner(e.port, e.pid);
      toast(`${e.name} (PID ${e.pid}) arrêté`);
      setConfirm(null);
      refresh();
    } catch (err) {
      toast(String(err));
    } finally {
      setBusy(false);
    }
  };

  const q = filter.trim().toLowerCase();
  const shown = (list ?? []).filter((e) => !q || String(e.port).startsWith(q) || e.name.toLowerCase().includes(q) || String(e.pid) === q);

  return (
    <div className="flex flex-col gap-5">
      <div className="flex items-center gap-2">
        <h1 className="flex-1 text-[26px] font-bold tracking-[-0.02em]">Ports utilisés</h1>
        <label className="w-[260px] h-[32px] flex items-center gap-2 px-2.5 rounded-[7px] border border-border bg-surface text-text-3 focus-within:border-border-strong">
          <Search size={14} className="flex-none" />
          <input
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
            placeholder="Port, programme ou PID"
            className="flex-1 min-w-0 bg-transparent outline-none text-text placeholder:text-text-3"
          />
          {filter && (
            <button className="text-text-3 hover:text-text" onClick={() => setFilter("")}>
              <X size={14} />
            </button>
          )}
        </label>
        <button className={btn} onClick={refresh} title="Actualiser (automatique toutes les 5 s)">
          <RefreshCw size={14} />
          Actualiser
        </button>
      </div>

      {list === null ? (
        <p className="text-text-3">Chargement…</p>
      ) : (
        <div className="rounded-[10px] border border-border overflow-hidden">
          <table className="w-full border-separate border-spacing-0 text-[13px]">
            <thead className="bg-surface-2 text-left">
              <tr>
                {["Port", "Adresse", "Programme", "PID", ""].map((h, i) => (
                  <th key={i} className="px-3 py-2 font-semibold border-b border-border">
                    {h}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {shown.map((e) => {
                const key = `${e.port}/${e.pid}`;
                const local = e.addresses.every(isLocal);
                return (
                  <tr key={key} className="hover:bg-hover">
                    <td className="px-3 py-2 border-b border-border font-mono font-semibold">{e.port}</td>
                    <td className="px-3 py-2 border-b border-border text-text-2" title={e.addresses.join(", ")}>
                      {local ? "Ce PC seulement" : "Réseau"}
                      <span className="ml-2 text-[12px] text-text-3 font-mono">{e.addresses.join(", ")}</span>
                    </td>
                    <td className="px-3 py-2 border-b border-border">
                      {e.name}
                      {e.ruche && <span className="ml-2 px-1.5 py-0.5 rounded-[5px] bg-accent-soft text-accent text-[12px] font-medium">Ruche · {rucheName(e.ruche)}</span>}
                    </td>
                    <td className="px-3 py-2 border-b border-border font-mono text-text-2">{e.pid}</td>
                    <td className="px-3 py-1.5 border-b border-border text-right whitespace-nowrap">
                      {e.ruche || e.pid <= 4 ? null : confirm === key ? (
                        <span className="inline-flex items-center gap-3 text-[12.5px]">
                          <span className="text-text-2">Arrêter {e.name} et ses sous-processus ?</span>
                          <button className="font-semibold text-red hover:underline" disabled={busy} onClick={() => kill(e)}>
                            Arrêter
                          </button>
                          <button className="text-text-2 hover:underline" onClick={() => setConfirm(null)}>
                            Annuler
                          </button>
                        </span>
                      ) : (
                        <button className="text-[12.5px] font-medium text-text-2 hover:text-red" onClick={() => setConfirm(key)}>
                          Arrêter
                        </button>
                      )}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
          {!shown.length && <p className="p-4 text-text-3">{q ? "Aucun port ne correspond." : "Aucun port en écoute."}</p>}
        </div>
      )}
      <p className="text-[12.5px] text-text-3">
        Ports TCP en écoute. Les services lancés par Ruche s'arrêtent depuis Services ou Projets ; le port de Windows (PID 4) depuis services.msc.
      </p>
    </div>
  );
}
