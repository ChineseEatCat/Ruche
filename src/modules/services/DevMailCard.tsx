import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Copy, ExternalLink, Mail, Paperclip, Trash2 } from "lucide-react";
import { getState, setState, toast, useApp } from "../../lib/store";
import { devmailDelete, devmailGet, devmailStart, devmailStop, projectUseDevmail, type MailDetail } from "../../lib/tauri";
import { profileProjects } from "../projects/projects";
import { loadDevMails } from "./devmail";

const btn = "h-[32px] inline-flex items-center gap-2 px-3 rounded-[7px] font-medium border border-border bg-surface text-text hover:bg-surface-2 disabled:opacity-40";
const seg = (on: boolean) => `h-[28px] px-3 rounded-[7px] border text-[13px] ${on ? "border-accent bg-accent-soft text-text" : "border-border text-text-2 hover:text-text"}`;

const CONFIGS = [
  { label: "Symfony", value: "MAILER_DSN=smtp://localhost:1025" },
  { label: "Laravel", value: "MAIL_MAILER=smtp\nMAIL_HOST=127.0.0.1\nMAIL_PORT=1025" },
];

const copy = (t: string) => navigator.clipboard.writeText(t).then(() => toast("Copié"), () => toast("Copie impossible"));
const when = (ms: number) => new Date(ms).toLocaleString("fr-FR", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit", second: "2-digit" });

/** Règle le .env d'un projet sur la boîte mail (MAILER_DSN ou MAIL_*) et démarre le serveur au besoin. */
function ConnectProject() {
  const s = useApp((s) => s);
  const projects = profileProjects(s).filter((p) => ["php", "symfony", "laravel"].includes(p.kind));
  const [id, setId] = useState("");
  const current = projects.some((p) => p.id === id) ? id : (projects[0]?.id ?? "");
  if (!projects.length) return null;
  const connect = async () => {
    try {
      const file = await projectUseDevmail(current);
      if (!getState().devMail) {
        await devmailStart();
        setState({ devMail: true });
      }
      toast(`Mails de ${projects.find((p) => p.id === current)?.name} envoyés ici (${file} modifié)`);
    } catch (e) {
      toast(String(e));
    }
  };
  return (
    <div className="flex flex-wrap items-center gap-2">
      <select className="h-[32px] px-3 rounded-[8px] border border-border bg-bg text-text outline-none min-w-[200px]" value={current} onChange={(e) => setId(e.target.value)}>
        {projects.map((p) => (
          <option key={p.id} value={p.id}>
            {p.name}
          </option>
        ))}
      </select>
      <button className={btn} onClick={connect} title="Écrit MAILER_DSN (Symfony, dans .env.local) ou MAIL_* (Laravel, dans .env)">
        <Mail size={14} />
        Envoyer ses mails ici
      </button>
    </div>
  );
}

/** Mails envoyés par les projets en local, attrapés par le serveur SMTP de Ruche. */
export default function DevMailCard() {
  const enabled = useApp((s) => s.devMail);
  const mails = useApp((s) => s.devMails);
  const [selected, setSelected] = useState<string | null>(null);
  const [detail, setDetail] = useState<MailDetail | null>(null);
  const [tab, setTab] = useState<"html" | "text" | "raw">("html");

  useEffect(() => {
    loadDevMails();
  }, []);
  useEffect(() => {
    if (!selected) return setDetail(null);
    devmailGet(selected).then((d) => {
      setDetail(d);
      setTab(d.html ? "html" : "text");
    }, (e) => toast(String(e)));
  }, [selected]);

  const toggle = () =>
    (enabled ? devmailStop() : devmailStart()).then(
      () => setState({ devMail: !enabled }),
      (e) => toast(String(e)),
    );
  const remove = (id?: string) =>
    devmailDelete(id ?? null).then(() => {
      if (!id || id === selected) setSelected(null);
      loadDevMails();
    }, (e) => toast(String(e)));

  return (
    <section className="flex flex-col gap-3">
      <h2 className="text-[11px] font-semibold uppercase tracking-[.06em] text-text-3">Boîte mail de dev</h2>
      <div className="flex flex-wrap items-center gap-3 p-3 rounded-[10px] border border-border bg-surface">
        <span className={`w-2 h-2 rounded-full flex-none ${enabled ? "bg-green" : "bg-text-3"}`} />
        <span className="flex-1 min-w-[200px]">
          Serveur SMTP local <span className="font-mono text-[13px] text-text-2">localhost:1025</span>
          <span className="block text-[12.5px] text-text-3">Les mails de tes projets arrivent ici au lieu de partir vraiment. Rien ne sort du PC.</span>
        </span>
        <button className={btn} onClick={toggle}>
          {enabled ? "Arrêter" : "Démarrer"}
        </button>
      </div>
      <ConnectProject />
      <div className="flex flex-wrap gap-2">
        {CONFIGS.map((c) => (
          <button key={c.label} className="flex items-center gap-2 px-3 py-1.5 rounded-[8px] border border-border bg-bg text-left hover:border-border-strong" title="Copier pour le .env du projet" onClick={() => copy(c.value)}>
            <span className="text-[12px] font-semibold text-text-3">{c.label}</span>
            <code className="text-[12.5px] whitespace-pre text-text-2">{c.value}</code>
            <Copy size={13} className="text-text-3" />
          </button>
        ))}
      </div>

      <div className="flex gap-3 min-h-[340px] max-[900px]:flex-col">
        <div className="w-[300px] max-[900px]:w-auto flex-none flex flex-col rounded-[10px] border border-border bg-surface overflow-hidden">
          <div className="flex items-center h-9 px-3 border-b border-border">
            <span className="flex-1 text-[11px] font-semibold uppercase tracking-[.06em] text-text-3">Reçus ({mails?.length ?? 0})</span>
            {!!mails?.length && (
              <button className="text-[12.5px] text-text-3 hover:text-red" onClick={() => remove()}>
                Tout supprimer
              </button>
            )}
          </div>
          <div className="flex-1 overflow-auto">
            {!mails?.length ? (
              <p className="p-3 text-[13px] text-text-3">{enabled ? "Aucun mail pour l'instant." : "Démarre le serveur, puis configure le .env du projet."}</p>
            ) : (
              mails.map((m) => (
                <button key={m.id} onClick={() => setSelected(m.id)} className={`w-full flex flex-col gap-0.5 px-3 py-2 border-b border-border text-left ${m.id === selected ? "bg-surface-2" : "hover:bg-hover"}`}>
                  <span className="font-medium truncate">{m.subject}</span>
                  <span className="text-[12.5px] text-text-3 truncate">
                    {m.to} · {when(m.time)}
                  </span>
                </button>
              ))
            )}
          </div>
        </div>

        <div className="flex-1 min-w-0 flex flex-col rounded-[10px] border border-border bg-surface overflow-hidden">
          {!detail ? (
            <div className="flex-1 grid place-items-center text-text-3">
              <Mail size={28} />
            </div>
          ) : (
            <>
              <div className="flex items-start gap-3 p-3 border-b border-border">
                <div className="flex-1 min-w-0">
                  <div className="font-semibold truncate">{detail.subject}</div>
                  <div className="text-[12.5px] text-text-3 truncate">
                    De {detail.from} · à {detail.to} · {when(detail.time)}
                  </div>
                </div>
                <button className="text-text-3 hover:text-red" title="Supprimer" onClick={() => remove(detail.id)}>
                  <Trash2 size={15} />
                </button>
              </div>
              {(!!detail.links.length || !!detail.attachments.length) && (
                <div className="flex flex-wrap gap-1.5 p-3 border-b border-border">
                  {detail.links.map((l) => (
                    <button key={l} className="max-w-full flex items-center gap-1.5 h-7 px-2.5 rounded-[6px] border border-border text-[12.5px] text-accent hover:bg-hover" title={l} onClick={() => openUrl(l)}>
                      <ExternalLink size={12} className="flex-none" />
                      <span className="truncate max-w-[420px]">{l}</span>
                    </button>
                  ))}
                  {detail.attachments.map(([name, size]) => (
                    <span key={name} className="flex items-center gap-1.5 h-7 px-2.5 rounded-[6px] border border-border text-[12.5px] text-text-2">
                      <Paperclip size={12} />
                      {name} · {Math.max(1, Math.round(size / 1024))} Ko
                    </span>
                  ))}
                </div>
              )}
              <div className="flex gap-1.5 px-3 pt-3">
                {detail.html && <button className={seg(tab === "html")} onClick={() => setTab("html")}>HTML</button>}
                {detail.text && <button className={seg(tab === "text")} onClick={() => setTab("text")}>Texte</button>}
                <button className={seg(tab === "raw")} onClick={() => setTab("raw")}>Source</button>
              </div>
              <div className="flex-1 p-3 min-h-[240px]">
                {tab === "html" && detail.html ? (
                  // sandbox vide : ni scripts, ni formulaires, ni navigation ; les liens sont listés au-dessus
                  <iframe title="Aperçu du mail" sandbox="" srcDoc={detail.html} className="w-full h-full min-h-[240px] rounded-[8px] bg-white border border-border" />
                ) : (
                  <pre className="h-full max-h-[420px] overflow-auto p-3 rounded-[8px] border border-border bg-bg font-mono text-[12.5px] whitespace-pre-wrap break-all select-text">
                    {tab === "raw" ? detail.raw : detail.text}
                  </pre>
                )}
              </div>
            </>
          )}
        </div>
      </div>
    </section>
  );
}
