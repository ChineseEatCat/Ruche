import { useEffect, useMemo, useState } from "react";
import { Copy, ExternalLink, FolderOpen, Globe, QrCode as QrIcon, Square } from "lucide-react";
import QrCode from "../../components/QrCode";
import { openUrl } from "@tauri-apps/plugin-opener";
import { forProfile, toast, useApp } from "../../lib/store";
import { tunnelConfig, tunnelPickNgrok, tunnelSetProvider, tunnelSetToken, tunnelStop, type TunnelConfig, type TunnelProvider } from "../../lib/tauri";
import { copyLink, share } from "./tunnels";

const btn =
  "h-[30px] inline-flex items-center gap-1.5 px-3 rounded-[7px] font-semibold border border-border bg-surface hover:bg-surface-2 disabled:opacity-40 disabled:pointer-events-none";
const primary = `${btn} bg-accent border-accent text-white hover:bg-accent hover:brightness-110`;
const input = "h-[30px] px-2.5 rounded-[7px] border border-border bg-bg text-text outline-none focus:border-border-strong";

const PROVIDERS: { id: TunnelProvider; name: string; dashboard: string; hint: string }[] = [
  { id: "pinggy", name: "Pinggy", dashboard: "https://dashboard.pinggy.io", hint: "Passe par le client SSH de Windows, rien à installer. Jeton requis." },
  { id: "ngrok", name: "ngrok", dashboard: "https://dashboard.ngrok.com/get-started/your-authtoken", hint: "Demande ngrok.exe installé sur le PC." },
];

/** Partage sur Internet : un projet (son URL locale) ou un port, avec Pinggy ou ngrok. */
export default function TunnelCard() {
  const tunnels = useApp((s) => s.tunnels);
  const allProjects = useApp((s) => s.projects);
  const profile = useApp((s) => s.activeProfile);
  const projects = useMemo(() => forProfile(allProjects, profile).filter((p) => p.localUrl), [allProjects, profile]);
  const [config, setConfig] = useState<TunnelConfig | null>(null);
  const [token, setToken] = useState("");
  const [target, setTarget] = useState("port");
  const [port, setPort] = useState("8000");
  const [busy, setBusy] = useState(false);
  const [qr, setQr] = useState<string | null>(null);
  const reload = () => tunnelConfig().then(setConfig, () => {});
  useEffect(() => {
    reload();
  }, []);
  if (!config) return null;

  const provider = PROVIDERS.find((p) => p.id === config.provider)!;
  const ready = config.provider === "pinggy" ? config.tokens.pinggy : !!config.ngrokPath;
  const choose = (id: TunnelProvider) => tunnelSetProvider(id).then(reload, (e) => toast(String(e)));
  const saveToken = (value: string | null) =>
    tunnelSetToken(config.provider, value).then(
      () => (setToken(""), reload(), toast(value ? "Jeton enregistré" : "Jeton retiré")),
      (e) => toast(String(e)),
    );
  const start = async () => {
    setBusy(true);
    await share(target === "port" ? { port: Number(port) } : { project: target });
    setBusy(false);
  };

  return (
    <section className="flex flex-col gap-3 p-4 bg-surface border border-border rounded-[10px]">
      <div className="flex items-center gap-2">
        <Globe size={16} className="text-text-2" />
        <h2 className="flex-1 font-semibold">Partage sur Internet</h2>
        <div className="flex rounded-[7px] border border-border overflow-hidden">
          {PROVIDERS.map((p) => (
            <button key={p.id} onClick={() => choose(p.id)} className={`h-[28px] px-3 text-[13px] ${p.id === config.provider ? "bg-surface-2 text-text font-semibold" : "text-text-2 hover:text-text"}`}>
              {p.name}
            </button>
          ))}
        </div>
      </div>
      <p className="text-[12.5px] text-text-3">
        Donne une adresse publique en https à un projet ou à un port local, le temps du partage. {provider.hint}
      </p>

      <div className="flex flex-wrap items-center gap-2">
        <span className="w-[90px] text-[13px] text-text-2">Jeton</span>
        {config.tokens[config.provider] ? (
          <>
            <span className="text-[13px] text-text-2">Enregistré dans le Gestionnaire d'identification Windows</span>
            <button className={btn} onClick={() => saveToken(null)}>
              Retirer
            </button>
          </>
        ) : (
          <form
            className="flex gap-2"
            onSubmit={(e) => {
              e.preventDefault();
              saveToken(token);
            }}
          >
            <input type="password" className={`${input} w-[260px]`} placeholder={config.provider === "ngrok" ? "Facultatif si ngrok est déjà configuré" : "Jeton Pinggy"} value={token} onChange={(e) => setToken(e.target.value)} />
            <button className={btn} disabled={!token.trim()}>
              Enregistrer
            </button>
          </form>
        )}
        <button className="text-[13px] text-text-3 hover:text-text" onClick={() => openUrl(provider.dashboard)}>
          Obtenir un jeton
        </button>
      </div>

      {config.provider === "ngrok" && (
        <div className="flex flex-wrap items-center gap-2">
          <span className="w-[90px] text-[13px] text-text-2">ngrok.exe</span>
          <span className="text-[13px] text-text-2 truncate max-w-[360px]" title={config.ngrokPath ?? ""}>
            {config.ngrokPath ?? "Introuvable"}
          </span>
          <button className={btn} onClick={() => tunnelPickNgrok().then(setConfig, (e) => toast(String(e)))}>
            <FolderOpen size={13} />
            Choisir
          </button>
          {!config.ngrokPath && (
            <button className="text-[13px] text-text-3 hover:text-text" onClick={() => openUrl("https://ngrok.com/download")}>
              Télécharger ngrok
            </button>
          )}
        </div>
      )}

      <div className="flex flex-wrap items-center gap-2">
        <span className="w-[90px] text-[13px] text-text-2">Partager</span>
        <select className={input} value={target} onChange={(e) => setTarget(e.target.value)}>
          <option value="port">Un port</option>
          {projects.map((p) => (
            <option key={p.id} value={p.id}>
              {p.name} ({p.localUrl})
            </option>
          ))}
        </select>
        {target === "port" && (
          <input type="number" min={1} max={65535} className={`${input} w-[100px]`} value={port} onChange={(e) => setPort(e.target.value)} />
        )}
        <button className={primary} disabled={!ready || busy || (target === "port" && !(Number(port) > 0 && Number(port) < 65536))} onClick={start}>
          {busy ? "Ouverture…" : "Partager"}
        </button>
      </div>

      {tunnels.length > 0 && (
        <div className="flex flex-col border-t border-border pt-2">
          {tunnels.map((t) => (
            <div key={t.id}>
            <div className="flex items-center gap-3 h-9">
              <span className="w-2 h-2 rounded-full bg-green flex-none" />
              <span className="font-medium w-[160px] truncate">{t.label}</span>
              <button className="flex-1 text-left text-[13px] text-accent truncate hover:underline" title="Copier le lien" onClick={() => copyLink(t.url)}>
                {t.url}
              </button>
              <button className={btn} title="Copier le lien" onClick={() => copyLink(t.url)}>
                <Copy size={13} />
              </button>
              <button className={btn} title="QR code (ouvrir sur le téléphone)" aria-pressed={qr === t.id} onClick={() => setQr(qr === t.id ? null : t.id)}>
                <QrIcon size={13} />
              </button>
              <button className={btn} title="Ouvrir dans le navigateur" onClick={() => openUrl(t.url)}>
                <ExternalLink size={13} />
              </button>
              <button className={btn} onClick={() => tunnelStop(t.id)}>
                <Square size={12} />
                Arrêter
              </button>
            </div>
            {qr === t.id && (
              <div className="py-2 pl-5">
                <QrCode text={t.url} />
              </div>
            )}
            </div>
          ))}
        </div>
      )}
    </section>
  );
}
