import { useState } from "react";
import { Lock, Plus, Save, Send, Trash2, X } from "lucide-react";
import { getState, setState, toast, useApp, type ApiRequest } from "../../lib/store";
import { apiSend, type ApiResponse } from "../../lib/tauri";
import { profileProjects } from "../projects/projects";
import { scrub, sensitiveHeader } from "./api";

const METHODS = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];
const HISTORY = 30;
const input = "h-[34px] px-3 rounded-[8px] border border-border bg-bg text-text outline-none focus:border-border-strong min-w-0";
const btn = "h-[32px] inline-flex items-center gap-2 px-3 rounded-[7px] font-medium border border-border bg-surface text-text hover:bg-surface-2 disabled:opacity-40";
const iconBtn = "w-[30px] h-[30px] rounded-[6px] grid place-items-center text-text-3 hover:bg-hover hover:text-text flex-none";
const seg = (on: boolean) => `h-[30px] px-3 rounded-[7px] border text-[13px] ${on ? "border-border bg-surface-2 text-text" : "border-transparent text-text-2 hover:text-text"}`;

const blank = (): ApiRequest => ({ id: "", name: "", method: "GET", url: "http://localhost:8000/", headers: [["Accept", "application/json"]], body: "", projectId: null });

/** Corps lisible : JSON indenté s'il en est un. */
const pretty = (body: string) => {
  try {
    return JSON.stringify(JSON.parse(body), null, 2);
  } catch {
    return body;
  }
};

const statusColor = (n: number) => (n < 300 ? "text-green" : n < 400 ? "text-yellow" : "text-red");
const kb = (n: number) => (n < 1024 ? `${n} o` : `${(n / 1024).toFixed(1)} Ko`);

/** Mini testeur d'API : méthode, adresse, en-têtes, corps JSON, historique et requêtes enregistrées par projet. */
export default function ApiTool() {
  const s = useApp((s) => s);
  const projects = profileProjects(s);
  const [req, setReq] = useState<ApiRequest>(blank);
  const [res, setRes] = useState<ApiResponse | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [view, setView] = useState<"body" | "headers">("body");
  const set = (patch: Partial<ApiRequest>) => setReq((r) => ({ ...r, ...patch }));
  const setHeader = (i: number, k: string, v: string) => set({ headers: req.headers.map((h, j) => (j === i ? [k, v] : h)) });
  const hasBody = !["GET", "HEAD"].includes(req.method);

  // Requêtes du profil : celles de ses projets et celles sans projet
  const saved = s.apiRequests.filter((r) => !r.projectId || projects.some((p) => p.id === r.projectId));
  const groups = [{ id: null as string | null, name: "Sans projet" }, ...projects.map((p) => ({ id: p.id as string | null, name: p.name }))]
    .map((g) => ({ ...g, items: saved.filter((r) => r.projectId === g.id) }))
    .filter((g) => g.items.length);

  const send = () => {
    setBusy(true);
    setError(null);
    const headers = req.headers.filter(([k]) => k.trim()).map(([k, v]) => [k.trim(), v] as [string, string]);
    apiSend({ method: req.method, url: req.url.trim(), headers, body: hasBody ? req.body : null })
      .then(setRes, (e) => {
        setRes(null);
        setError(String(e));
      })
      .finally(() => setBusy(false));
    const entry = scrub({ ...req, id: String(Date.now()) });
    setState({ apiHistory: [entry, ...getState().apiHistory.filter((h) => h.method !== entry.method || h.url !== entry.url)].slice(0, HISTORY) });
  };

  const save = () => {
    const name = req.name.trim() || `${req.method} ${req.url.replace(/^https?:\/\/[^/]+/, "") || "/"}`;
    const entry = scrub({ ...req, name, id: req.id && s.apiRequests.some((r) => r.id === req.id) ? req.id : String(Date.now()) });
    setState({ apiRequests: [...s.apiRequests.filter((r) => r.id !== entry.id), entry] });
    set({ id: entry.id, name });
    toast("Requête enregistrée (sans les valeurs sensibles)");
  };

  const remove = () => {
    setState({ apiRequests: s.apiRequests.filter((r) => r.id !== req.id) });
    set({ id: "" });
  };

  const load = (id: string) => {
    const r = [...s.apiRequests, ...s.apiHistory].find((x) => x.id === id);
    if (r) setReq({ ...r, id: s.apiRequests.some((x) => x.id === id) ? id : "" });
  };

  return (
    <>
      <div className="flex gap-2 items-center">
        <select className={`${input} flex-1`} value="" onChange={(e) => load(e.target.value)} aria-label="Ouvrir une requête">
          <option value="">Ouvrir une requête enregistrée ou récente…</option>
          {groups.map((g) => (
            <optgroup key={g.id ?? ""} label={g.name}>
              {g.items.map((r) => (
                <option key={r.id} value={r.id}>
                  {r.name}
                </option>
              ))}
            </optgroup>
          ))}
          {s.apiHistory.length > 0 && (
            <optgroup label="Récentes">
              {s.apiHistory.map((r) => (
                <option key={r.id} value={r.id}>
                  {r.method} {r.url}
                </option>
              ))}
            </optgroup>
          )}
        </select>
        <button className={btn} onClick={() => setReq(blank())}>
          <Plus size={14} />
          Nouvelle
        </button>
      </div>

      <div className="flex gap-2">
        <select className={`${input} w-[110px] font-semibold`} value={req.method} onChange={(e) => set({ method: e.target.value })} aria-label="Méthode">
          {METHODS.map((m) => (
            <option key={m}>{m}</option>
          ))}
        </select>
        <input
          className={`${input} flex-1 font-mono text-[13px]`}
          value={req.url}
          placeholder="http://localhost:8000/api/users"
          aria-label="Adresse"
          onChange={(e) => set({ url: e.target.value })}
          onKeyDown={(e) => e.key === "Enter" && !busy && send()}
        />
        <button className="h-[34px] inline-flex items-center gap-2 px-4 rounded-[8px] font-semibold bg-accent text-white disabled:opacity-50" disabled={busy || !req.url.trim()} onClick={send}>
          <Send size={14} />
          {busy ? "Envoi…" : "Envoyer"}
        </button>
      </div>

      <div className="flex flex-col gap-1.5">
        <span className="text-[11px] font-semibold uppercase tracking-[.06em] text-text-3">En-têtes</span>
        {req.headers.map(([k, v], i) => (
          <div key={i} className="flex gap-1.5 items-center">
            <input className={`${input} w-[220px] font-mono text-[12.5px]`} value={k} placeholder="Nom" aria-label="Nom de l'en-tête" onChange={(e) => setHeader(i, e.target.value, v)} />
            <input
              className={`${input} flex-1 font-mono text-[12.5px]`}
              type={sensitiveHeader(k) ? "password" : "text"}
              autoComplete="off"
              value={v}
              placeholder="Valeur"
              aria-label={`Valeur de ${k || "l'en-tête"}`}
              onChange={(e) => setHeader(i, k, e.target.value)}
            />
            {sensitiveHeader(k) ? (
              <span className="w-[30px] grid place-items-center text-text-3" title="Valeur sensible : jamais enregistrée (historique, collections)">
                <Lock size={13} />
              </span>
            ) : (
              <span className="w-[30px]" />
            )}
            <button className={iconBtn} title="Retirer" aria-label={`Retirer ${k}`} onClick={() => set({ headers: req.headers.filter((_, j) => j !== i) })}>
              <X size={14} />
            </button>
          </div>
        ))}
        <button className="self-start text-[13px] text-text-2 hover:text-text inline-flex items-center gap-1.5" onClick={() => set({ headers: [...req.headers, ["", ""]] })}>
          <Plus size={13} />
          En-tête
        </button>
      </div>

      {hasBody && (
        <div className="flex flex-col gap-1.5">
          <div className="flex items-center gap-2">
            <span className="flex-1 text-[11px] font-semibold uppercase tracking-[.06em] text-text-3">Corps</span>
            <button className="text-[12.5px] text-text-2 hover:text-text" onClick={() => set({ body: pretty(req.body) })}>
              Indenter le JSON
            </button>
          </div>
          <textarea
            className="w-full min-h-[120px] p-3 rounded-[8px] border border-border bg-bg font-mono text-[13px] text-text outline-none focus:border-border-strong resize-y"
            value={req.body}
            spellCheck={false}
            placeholder={'{ "nom": "Ada" }'}
            onChange={(e) => set({ body: e.target.value })}
          />
        </div>
      )}

      <div className="flex gap-2 items-center flex-wrap">
        <input className={`${input} w-[240px]`} value={req.name} placeholder="Nom de la requête" aria-label="Nom de la requête" onChange={(e) => set({ name: e.target.value })} />
        <select className={`${input} w-[200px]`} value={req.projectId ?? ""} aria-label="Projet" onChange={(e) => set({ projectId: e.target.value || null })}>
          <option value="">Sans projet</option>
          {projects.map((p) => (
            <option key={p.id} value={p.id}>
              {p.name}
            </option>
          ))}
        </select>
        <button className={btn} onClick={save}>
          <Save size={14} />
          Enregistrer
        </button>
        {req.id && (
          <button className={btn} onClick={remove}>
            <Trash2 size={14} />
            Supprimer
          </button>
        )}
      </div>

      {error && <p className="text-red select-text">{error}</p>}
      {res && (
        <div className="flex flex-col gap-2 rounded-[10px] border border-border bg-surface p-3">
          <div className="flex items-center gap-3 text-[13px]">
            <span className={`font-semibold ${statusColor(res.status)}`}>
              {res.status} {res.statusText}
            </span>
            <span className="text-text-3">{res.elapsedMs} ms</span>
            <span className="text-text-3">{kb(res.size)}</span>
            <span className="flex-1" />
            <button className={seg(view === "body")} onClick={() => setView("body")}>
              Corps
            </button>
            <button className={seg(view === "headers")} onClick={() => setView("headers")}>
              En-têtes ({res.headers.length})
            </button>
          </div>
          {view === "body" ? (
            <pre className="max-h-[420px] overflow-auto p-3 rounded-[8px] bg-bg font-mono text-[12.5px] whitespace-pre-wrap break-all select-text [scrollbar-width:thin]">
              {pretty(res.body) || "(corps vide)"}
              {res.truncated && "\n… (réponse tronquée à 2 Mo)"}
            </pre>
          ) : (
            <div className="max-h-[420px] overflow-auto p-3 rounded-[8px] bg-bg font-mono text-[12.5px] select-text">
              {res.headers.map(([k, v], i) => (
                <div key={i}>
                  <span className="text-text-2">{k}:</span> {v}
                </div>
              ))}
            </div>
          )}
        </div>
      )}
    </>
  );
}
