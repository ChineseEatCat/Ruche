import { useEffect, useState } from "react";
import { Globe, KeyRound, RefreshCw, Send } from "lucide-react";
import { toast } from "../../lib/store";
import { deployGet, deployPickKey, deployPlan, deployRun, deploySet, deploySiteStatus, type DeployTarget, type Project, type SiteStatus } from "../../lib/tauri";

const btn =
  "h-[32px] inline-flex items-center gap-2 px-3 rounded-[7px] font-semibold border border-border bg-surface text-text hover:bg-surface-2 disabled:opacity-40 disabled:pointer-events-none";
const primary = `${btn} border-accent bg-accent text-white hover:bg-accent hover:brightness-110`;
const input = "h-[32px] px-3 rounded-[7px] border border-border bg-bg text-text outline-none focus:border-border-strong min-w-0";
const label = "text-[11px] font-semibold uppercase tracking-[.06em] text-text-3";

const EMPTY: DeployTarget = { protocol: "sftp", host: "", port: 22, user: "", remoteDir: "/", key: null, vendor: false, siteUrl: null };

/** Déploiement sur un hébergeur (SFTP avec clé, ou FTPS) : seuls les fichiers changés depuis le dernier envoi partent. */
export default function DeployCard({ p }: { p: Project }) {
  const [saved, setSaved] = useState<(DeployTarget & { hasPassword: boolean }) | null | undefined>(undefined);
  const [form, setForm] = useState<DeployTarget | null>(null);
  const [password, setPassword] = useState("");
  const [plan, setPlan] = useState<{ changed: string[]; total: number } | null>(null);
  const [busy, setBusy] = useState(false);
  const [site, setSite] = useState<SiteStatus | null>(null);
  const [checking, setChecking] = useState(false);

  const load = () =>
    deployGet(p.id).then((t) => {
      setSaved(t);
      if (t) deployPlan(p.id, false).then(setPlan, () => setPlan(null));
      deploySiteStatus(p.id, false).then(setSite, () => setSite(null));
    }, (e) => toast(String(e)));
  const checkSite = () => {
    setChecking(true);
    deploySiteStatus(p.id, true)
      .then(setSite, (e) => toast(String(e)))
      .finally(() => setChecking(false));
  };
  useEffect(() => {
    setSaved(undefined);
    setForm(null);
    load();
  }, [p.id]);
  if (saved === undefined) return null;

  const set = (patch: Partial<DeployTarget>) => setForm((f) => f && { ...f, ...patch });
  const save = () =>
    form &&
    deploySet(p.id, { ...form, siteUrl: form.siteUrl?.trim() || null, port: +form.port || (form.protocol === "sftp" ? 22 : 21) }, password ? password : null).then(
      () => (setForm(null), setPassword(""), load(), toast("Déploiement enregistré")),
      (e) => toast(String(e)),
    );
  const send = (all: boolean) => {
    setBusy(true);
    deployRun(p.id, all)
      .then((n) => toast(n ? `${n} fichier(s) envoyé(s)` : "Rien de nouveau à envoyer"), (e) => toast(String(e)))
      .finally(() => (setBusy(false), load()));
  };

  return (
    <section className="bg-surface border border-border rounded-[10px]">
      <div className="flex items-center gap-2 px-4 py-2.5 border-b border-border">
        <h2 className={`flex-1 ${label}`}>Déploiement</h2>
        {saved && !form && (
          <span className="text-[12.5px] text-text-3 truncate">
            {saved.protocol.toUpperCase()} · {saved.user}@{saved.host}:{saved.remoteDir}
          </span>
        )}
      </div>
      <div className="p-4 flex flex-col gap-3">
        {form ? (
          <>
            <div className="grid grid-cols-[130px_1fr] items-center gap-x-4 gap-y-2.5">
              <span className="text-text-2">Protocole</span>
              <div className="flex gap-1.5">
                {(["sftp", "ftps"] as const).map((k) => (
                  <button
                    key={k}
                    onClick={() => set({ protocol: k, port: k === "sftp" ? 22 : 21 })}
                    className={`h-[30px] px-3 rounded-[7px] border text-[13px] ${form.protocol === k ? "border-accent bg-accent-soft" : "border-border text-text-2"}`}
                  >
                    {k === "sftp" ? "SFTP (clé SSH)" : "FTPS (mot de passe)"}
                  </button>
                ))}
              </div>
              <span className="text-text-2">Serveur</span>
              <div className="flex gap-2">
                <input className={`${input} flex-1`} placeholder="ssh.cluster0.hosting.fr" value={form.host} onChange={(e) => set({ host: e.target.value.trim() })} />
                <input className={`${input} w-[80px]`} aria-label="Port" value={form.port} onChange={(e) => set({ port: +e.target.value.replace(/\D/g, "") })} />
              </div>
              <span className="text-text-2">Utilisateur</span>
              <input className={input} value={form.user} onChange={(e) => set({ user: e.target.value.trim() })} />
              <span className="text-text-2">Dossier distant</span>
              <input className={input} placeholder="/www" value={form.remoteDir} onChange={(e) => set({ remoteDir: e.target.value.trim() })} />
              {form.protocol === "sftp" ? (
                <>
                  <span className="text-text-2">Clé privée</span>
                  <div className="flex items-center gap-2 min-w-0">
                    <button className={btn} onClick={() => deployPickKey().then((k) => k && set({ key: k }))}>
                      <KeyRound size={14} />
                      Choisir
                    </button>
                    <span className="truncate text-[13px] text-text-3">{form.key ?? "Aucune"}</span>
                  </div>
                </>
              ) : (
                <>
                  <span className="text-text-2">Mot de passe</span>
                  <input
                    type="password"
                    className={input}
                    placeholder={saved?.hasPassword ? "Inchangé" : ""}
                    value={password}
                    onChange={(e) => setPassword(e.target.value)}
                  />
                </>
              )}
              <span className="text-text-2">Site en ligne</span>
              <input
                className={input}
                placeholder="https://mon-site.fr (surveillé toutes les 10 min, facultatif)"
                value={form.siteUrl ?? ""}
                onChange={(e) => set({ siteUrl: e.target.value.trim() || null })}
              />
              <span />
              <label className="flex items-center gap-2 text-text-2">
                <input type="checkbox" checked={form.vendor} onChange={(e) => set({ vendor: e.target.checked })} />
                Envoyer aussi vendor/ (hébergement sans Composer)
              </label>
            </div>
            <p className="text-[12.5px] text-text-3">Jamais de .env : crée-le sur le serveur. Les fichiers supprimés ici ne le sont pas sur le serveur.</p>
            <div className="flex gap-2 justify-end">
              <button className={btn} onClick={() => (setForm(null), setPassword(""))}>
                Annuler
              </button>
              <button className={primary} disabled={!form.host || !form.user} onClick={save}>
                Enregistrer
              </button>
            </div>
          </>
        ) : saved ? (
          <>
          {saved.siteUrl && (
            <div className="flex items-center gap-2 text-[13.5px]">
              <Globe size={14} className="text-text-3" />
              <span className="truncate text-text-2">{saved.siteUrl}</span>
              <span className={`flex-1 ${!site ? "text-text-3" : site.code === 0 || site.code >= 500 ? "text-red" : "text-green"}`}>
                {!site
                  ? "pas encore vérifié"
                  : site.code === 0
                    ? `injoignable${site.error ? ` : ${site.error}` : ""}`
                    : `${site.code >= 500 ? "erreur" : "en ligne"} · HTTP ${site.code} · ${site.ms} ms`}
                {site?.certDays != null && (
                  <span className={site.certDays <= 15 ? "text-yellow" : "text-text-3"}>
                    {" "}· certificat {site.certDays < 0 ? "expiré" : `valide ${site.certDays} j`}
                  </span>
                )}
              </span>
              <button className="text-text-3 hover:text-text disabled:opacity-40" title="Vérifier maintenant" disabled={checking} onClick={checkSite}>
                <RefreshCw size={14} className={checking ? "animate-spin" : ""} />
              </button>
            </div>
          )}
          <div className="flex items-center gap-2 flex-wrap">
            <span className="flex-1 text-text-2">
              {plan ? (plan.changed.length ? `${plan.changed.length} fichier(s) à envoyer sur ${plan.total}` : `À jour (${plan.total} fichiers)`) : "…"}
            </span>
            <button className={btn} onClick={() => setForm({ ...saved })}>
              Modifier
            </button>
            <button className={btn} disabled={busy} onClick={() => send(true)} title="Renvoyer tous les fichiers">
              Tout renvoyer
            </button>
            <button className={primary} disabled={busy || !plan?.changed.length} onClick={() => send(false)}>
              <Send size={14} />
              {busy ? "Envoi…" : "Déployer"}
            </button>
          </div>
          </>
        ) : (
          <div className="flex items-center gap-3">
            <span className="flex-1 text-text-2">Envoie le projet sur un hébergeur (o2switch, Alwaysdata, serveur de l'école…) en SFTP ou FTPS.</span>
            <button className={btn} onClick={() => setForm(EMPTY)}>
              Configurer
            </button>
          </div>
        )}
      </div>
    </section>
  );
}
