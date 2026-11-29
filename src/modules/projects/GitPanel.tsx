import { projectGitSync } from "../../lib/tauri";
import { testsAfterPull } from "./tests";
import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ArrowDown, ArrowUp, GitBranch, GitCommitHorizontal, Plus, RefreshCw } from "lucide-react";
import { toast } from "../../lib/store";
import type { Project } from "../../lib/tauri";

interface Change {
  path: string;
  from: string | null;
  status: "M" | "A" | "D" | "R" | "?" | "U";
  staged: boolean;
}
interface GitState {
  branch: string;
  branches: string[];
  ahead: number | null;
  behind: number | null;
  changes: Change[];
}

const gitState = (id: string) => invoke<GitState>("project_git_state", { id });
const gitDiff = (id: string, path: string) => invoke<string>("project_git_diff", { id, path });
const gitCommit = (id: string, message: string, paths: string[]) => invoke<string>("project_git_commit", { id, message, paths });
const gitCheckout = (id: string, branch: string, create: boolean) => invoke<void>("project_git_checkout", { id, branch, create });

const btn =
  "h-[30px] inline-flex items-center gap-1.5 px-2.5 rounded-[7px] text-[13px] font-medium border border-border bg-surface text-text hover:bg-surface-2 disabled:opacity-40 disabled:pointer-events-none";
const primary = `${btn} border-accent bg-accent text-white hover:bg-accent hover:brightness-110`;
const label = "text-[11px] font-semibold uppercase tracking-[.06em] text-text-3";

const STATUS: Record<Change["status"], { text: string; color: string }> = {
  M: { text: "Modifié", color: "text-yellow" },
  A: { text: "Ajouté", color: "text-green" },
  D: { text: "Supprimé", color: "text-red" },
  R: { text: "Renommé", color: "text-accent" },
  "?": { text: "Nouveau", color: "text-green" },
  U: { text: "En conflit", color: "text-red" },
};

export const lineColor = (l: string) =>
  l.startsWith("+++") || l.startsWith("---") || l.startsWith("diff ") || l.startsWith("index ")
    ? "text-text-3"
    : l.startsWith("+")
      ? "text-green bg-green/10"
      : l.startsWith("-")
        ? "text-red bg-red/10"
        : l.startsWith("@@")
          ? "text-accent"
          : "text-text-2";

/** Git dans la fiche projet : fichiers modifiés, diff, commit, pull / push, branches. */
export default function GitPanel({ p, reload }: { p: Project; reload: () => void }) {
  const [state, setState] = useState<GitState | null>(null);
  const [error, setError] = useState<string | null>(null);
  /** Fichiers exclus du commit (tout est coché par défaut). */
  const [excluded, setExcluded] = useState<Set<string>>(new Set());
  const [current, setCurrent] = useState<string | null>(null);
  const [diff, setDiff] = useState<string | null>(null);
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [newBranch, setNewBranch] = useState<string | null>(null);

  const load = () =>
    gitState(p.id).then(
      (s) => {
        setState(s);
        setError(null);
        // Le fichier affiché a disparu (commité, annulé…) : on passe au premier
        setCurrent((c) => (c && s.changes.some((x) => x.path === c) ? c : (s.changes[0]?.path ?? null)));
      },
      (e) => setError(String(e)),
    );

  useEffect(() => {
    load();
    // Modifications faites dans l'éditeur : relecture quand la fenêtre revient au premier plan
    const onFocus = () => load();
    window.addEventListener("focus", onFocus);
    // Conflits, remises de côté, historique (GitTools) : mêmes fichiers
    window.addEventListener("ruche-git", onFocus);
    return () => {
      window.removeEventListener("focus", onFocus);
      window.removeEventListener("ruche-git", onFocus);
    };
  }, [p.id]);

  useEffect(() => {
    setDiff(null);
    if (current) gitDiff(p.id, current).then(setDiff, (e) => setDiff(String(e)));
  }, [p.id, current, state]);

  const chosen = useMemo(() => state?.changes.filter((c) => !excluded.has(c.path)) ?? [], [state, excluded]);

  /** Action Git avec indicateur, puis rechargement de l'état et de la fiche. */
  const act = async (name: string, fn: () => Promise<unknown>, ok?: (r: unknown) => string) => {
    setBusy(name);
    try {
      const r = await fn();
      if (ok) toast(ok(r));
      return true;
    } catch (e) {
      toast(String(e));
      return false;
    } finally {
      setBusy(null);
      await load();
      window.dispatchEvent(new Event("ruche-git"));
      reload();
    }
  };

  const commit = async (andPush: boolean) => {
    const done = await act("commit", () => gitCommit(p.id, message, chosen.map((c) => c.path)), (r) => `Commit ${r}`);
    if (!done) return;
    setMessage("");
    setExcluded(new Set());
    if (andPush) await act("push", () => projectGitSync(p.id, "push"), () => "Envoyé sur le dépôt distant");
  };

  const toggle = (path: string) =>
    setExcluded((s) => {
      const n = new Set(s);
      if (n.has(path)) n.delete(path);
      else n.add(path);
      return n;
    });
  const all = state && chosen.length === state.changes.length;
  const diverged = !!state?.ahead && !!state?.behind;

  if (error) return null; // pas de dépôt Git : la carte Git le dit déjà
  if (!state) return null;

  return (
    <section className="bg-surface border border-border rounded-[10px]">
      <div className="flex items-center gap-2 px-4 py-2.5 border-b border-border flex-wrap">
        <h2 className={`flex-1 ${label}`}>
          Modifications {state.changes.length > 0 && <span className="text-text-2">({state.changes.length})</span>}
        </h2>
        {/* Branche : changer ou en créer une */}
        {newBranch === null ? (
          <div className="flex items-center gap-1">
            <GitBranch size={14} className="text-text-3" />
            <select
              className="h-[30px] px-2 rounded-[7px] border border-border bg-bg text-text text-[13px] max-w-[200px]"
              value={state.branch}
              disabled={!!busy}
              onChange={(e) => act("checkout", () => gitCheckout(p.id, e.target.value, false), () => `Branche ${e.target.value}`)}
            >
              {state.branches.map((b) => (
                <option key={b}>{b}</option>
              ))}
            </select>
            <button className={btn} title="Nouvelle branche" onClick={() => setNewBranch("")}>
              <Plus size={14} />
            </button>
          </div>
        ) : (
          <form
            className="flex items-center gap-1"
            onSubmit={(e) => {
              e.preventDefault();
              act("checkout", () => gitCheckout(p.id, newBranch.trim(), true), () => `Branche ${newBranch.trim()} créée`).then((ok) => ok && setNewBranch(null));
            }}
          >
            <input
              autoFocus
              className="h-[30px] px-2 w-[180px] rounded-[7px] border border-border bg-bg text-text text-[13px] outline-none focus:border-border-strong"
              placeholder="feature/ma-branche"
              value={newBranch}
              onChange={(e) => setNewBranch(e.target.value)}
              onKeyDown={(e) => e.key === "Escape" && setNewBranch(null)}
            />
            <button className={btn} disabled={!newBranch.trim() || !!busy}>
              Créer
            </button>
          </form>
        )}
        <button
          className={btn}
          disabled={!!busy}
          title={diverged ? "Ta branche et le dépôt distant ont chacun des commits : Pull les fusionne (conflits éventuels à régler ci-dessous)" : "Récupérer les commits du dépôt distant (avance rapide)"}
          onClick={() => act("pull", () => projectGitSync(p.id, diverged ? "pull-merge" : "pull"), (r) => String(r)).then((ok) => void (ok && testsAfterPull(p)))}
        >
          <ArrowDown size={14} />
          {busy === "pull" ? "…" : diverged ? "Pull (fusion)" : "Pull"}
          {!!state.behind && <span className="text-yellow">{state.behind}</span>}
        </button>
        <button className={btn} disabled={!!busy} title="Envoyer les commits sur le dépôt distant" onClick={() => act("push", () => projectGitSync(p.id, "push"), () => "Envoyé sur le dépôt distant")}>
          <ArrowUp size={14} />
          {busy === "push" ? "…" : "Push"}
          {!!state.ahead && <span className="text-accent">{state.ahead}</span>}
        </button>
        <button
          className={btn}
          disabled={!!busy}
          title="Actualiser (et vérifier le dépôt distant)"
          onClick={() => act("fetch", () => projectGitSync(p.id, "fetch"))}
        >
          <RefreshCw size={14} className={busy === "fetch" ? "animate-spin" : ""} />
        </button>
      </div>

      {!state.changes.length ? (
        <p className="p-4 text-text-3">
          Aucune modification.
          {state.ahead === null && " Branche sans dépôt distant : Push la crée sur origin."}
        </p>
      ) : (
        <div className="grid grid-cols-[minmax(240px,340px)_minmax(0,1fr)] max-[1000px]:grid-cols-1">
          <div className="flex flex-col border-r border-border max-[1000px]:border-r-0 max-[1000px]:border-b">
            <label className="flex items-center gap-2 px-4 py-2 border-b border-border text-[12.5px] text-text-2 cursor-pointer">
              <input type="checkbox" checked={!!all} onChange={() => setExcluded(all ? new Set(state.changes.map((c) => c.path)) : new Set())} />
              {chosen.length} / {state.changes.length} fichier{state.changes.length > 1 ? "s" : ""} dans le commit
            </label>
            <div className="max-h-[320px] overflow-auto py-1">
              {state.changes.map((c) => {
                const name = c.path.split("/").pop();
                const dir = c.path.slice(0, c.path.length - (name?.length ?? 0));
                return (
                  <div
                    key={c.path}
                    onClick={() => setCurrent(c.path)}
                    title={`${STATUS[c.status].text}${c.from ? ` (depuis ${c.from})` : ""} : ${c.path}`}
                    className={`flex items-center gap-2 px-4 h-[30px] cursor-pointer text-[13px] ${current === c.path ? "bg-surface-2" : "hover:bg-hover"}`}
                  >
                    <input type="checkbox" checked={!excluded.has(c.path)} onClick={(e) => e.stopPropagation()} onChange={() => toggle(c.path)} />
                    <span className="flex-1 min-w-0 truncate">
                      <span className="text-text">{name}</span> <span className="text-text-3">{dir}</span>
                    </span>
                    <span className={`w-4 text-center font-mono font-semibold ${STATUS[c.status].color}`}>{c.status === "?" ? "N" : c.status}</span>
                  </div>
                );
              })}
            </div>
            <div className="flex flex-col gap-2 p-3 border-t border-border">
              <textarea
                className="min-h-[64px] p-2.5 rounded-[8px] border border-border bg-bg text-text text-[13px] outline-none focus:border-border-strong resize-y"
                placeholder="Message du commit (Ctrl+Entrée pour valider)"
                value={message}
                onChange={(e) => setMessage(e.target.value)}
                onKeyDown={(e) => e.key === "Enter" && e.ctrlKey && message.trim() && chosen.length && commit(false)}
              />
              <div className="flex gap-2">
                <button className={`${primary} flex-1 justify-center`} disabled={!message.trim() || !chosen.length || !!busy} onClick={() => commit(false)}>
                  <GitCommitHorizontal size={14} />
                  {busy === "commit" ? "Commit…" : `Commit (${chosen.length})`}
                </button>
                <button className={btn} disabled={!message.trim() || !chosen.length || !!busy} onClick={() => commit(true)} title="Commit puis push">
                  Commit et push
                </button>
              </div>
            </div>
          </div>
          <div className="min-w-0 max-h-[470px] overflow-auto py-2 font-mono text-[12.5px] leading-[1.55] select-text">
            {current && <div className="px-4 pb-1.5 text-[12px] text-text-3 font-sans">{current}</div>}
            {diff === null ? (
              <p className="px-4 text-text-3 font-sans">Chargement…</p>
            ) : (
              diff.split("\n").map((l, i) => (
                <div key={i} className={`px-4 whitespace-pre-wrap break-all ${lineColor(l)}`}>
                  {l || " "}
                </div>
              ))
            )}
          </div>
        </div>
      )}
    </section>
  );
}
