import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Archive, History, Undo2 } from "lucide-react";
import { toast } from "../../lib/store";
import { projectOpenAt, type Project } from "../../lib/tauri";
import { lineColor } from "./GitPanel";

type Part = { kind: "text"; text: string } | { kind: "conflict"; ours: string; theirs: string };
interface Conflicts {
  operation: "merge" | "rebase" | "cherry-pick" | "revert" | null;
  files: { path: string; parts: Part[] | null }[];
}
interface Stash {
  index: number;
  message: string;
  date: string;
}
interface Commit {
  hash: string;
  author: string;
  date: string;
  subject: string;
  refs: string;
  merge: boolean;
}

const gitConflicts = (id: string) => invoke<Conflicts>("project_git_conflicts", { id });
const gitResolve = (id: string, path: string, choices: string[]) => invoke<void>("project_git_resolve", { id, path, choices });
const gitOperation = (id: string, action: "continue" | "abort") => invoke<void>("project_git_operation", { id, action });
const gitStash = (id: string, action: string, index?: number, message?: string) => invoke<Stash[]>("project_git_stash", { id, action, index, message });
const gitLog = (id: string, skip: number) => invoke<Commit[]>("project_git_log", { id, skip });
const gitShow = (id: string, hash: string) => invoke<{ files: string[]; diff: string }>("project_git_show", { id, hash });
const gitRevert = (id: string, hash: string) => invoke<string>("project_git_revert", { id, hash });
const gitRestore = (id: string, hash: string, path: string) => invoke<void>("project_git_restore", { id, hash, path });

const small = "h-[28px] inline-flex items-center gap-1.5 px-2.5 rounded-[7px] text-[12.5px] font-semibold border border-border bg-surface hover:bg-surface-2 disabled:opacity-40";
const label = "text-[11px] font-semibold uppercase tracking-[.06em] text-text-3";
const card = "bg-surface border border-border rounded-[10px]";
const head = "flex items-center gap-2 px-4 py-2.5 border-b border-border";

/** Prévient le panneau Git et les cartes ci-dessous qu'il faut relire l'état du dépôt. */
export const gitChanged = () => window.dispatchEvent(new Event("ruche-git"));

const OPERATION: Record<NonNullable<Conflicts["operation"]>, { name: string; ours: string; theirs: string }> = {
  merge: { name: "Fusion", ours: "Ta version", theirs: "Version reçue" },
  rebase: { name: "Rebase", ours: "Version de base", theirs: "Ton commit" },
  "cherry-pick": { name: "Cherry-pick", ours: "Ta version", theirs: "Commit appliqué" },
  revert: { name: "Annulation de commit", ours: "Ta version", theirs: "Annulation" },
};

/** Conflits, remises de côté et historique du dépôt du projet. */
export default function GitTools({ p, reload }: { p: Project; reload: () => void }) {
  const [conflicts, setConflicts] = useState<Conflicts | null>(null);
  const [stashes, setStashes] = useState<Stash[]>([]);
  const [load, setLoad] = useState(0);

  useEffect(() => {
    gitConflicts(p.id).then(setConflicts, () => setConflicts(null));
    gitStash(p.id, "list").then(setStashes, () => setStashes([]));
  }, [p.id, load]);
  useEffect(() => {
    const again = () => setLoad((n) => n + 1);
    window.addEventListener("ruche-git", again);
    window.addEventListener("focus", again);
    return () => {
      window.removeEventListener("ruche-git", again);
      window.removeEventListener("focus", again);
    };
  }, []);

  /** Action Git puis relecture de tout (panneau Git compris) ; true si réussie. */
  const act = async (fn: () => Promise<unknown>, ok?: string) => {
    try {
      await fn();
      if (ok) toast(ok);
      return true;
    } catch (e) {
      toast(String(e));
      return false;
    } finally {
      gitChanged();
      reload();
    }
  };

  return (
    <>
      {conflicts && (conflicts.operation || conflicts.files.length > 0) && <ConflictsCard p={p} c={conflicts} act={act} />}
      <StashCard p={p} stashes={stashes} act={act} setStashes={setStashes} />
      <HistoryCard p={p} act={act} load={load} />
    </>
  );
}

type Act = (fn: () => Promise<unknown>, ok?: string) => Promise<boolean>;

function ConflictsCard({ p, c, act }: { p: Project; c: Conflicts; act: Act }) {
  const op = c.operation ? OPERATION[c.operation] : OPERATION.merge;
  /** Choix par fichier, un par bloc. */
  const [choices, setChoices] = useState<Record<string, string[]>>({});
  const pick = (path: string, i: number, v: string) => setChoices((s) => ({ ...s, [path]: Object.assign([...(s[path] ?? [])], { [i]: v }) }));

  return (
    <section className={`${card} border-red/40`}>
      <div className={head}>
        <h2 className={`flex-1 ${label} text-red`}>
          {c.operation ? `${op.name} en cours` : "Conflits"} {c.files.length > 0 && `: ${c.files.length} fichier${c.files.length > 1 ? "s" : ""} en conflit`}
        </h2>
        {c.operation && (
          <>
            <button className={small} disabled={c.files.length > 0} title={c.files.length ? "Règle d'abord chaque fichier" : ""} onClick={() => act(() => gitOperation(p.id, "continue"), `${op.name} terminée.`)}>
              Terminer
            </button>
            <button className={small} onClick={() => act(() => gitOperation(p.id, "abort"), `${op.name} annulée : dépôt remis comme avant.`)}>
              Annuler
            </button>
          </>
        )}
      </div>
      <div className="p-4 flex flex-col gap-4 text-[13px]">
        {!c.files.length && <p className="text-text-3">Tous les fichiers sont réglés : termine l'opération.</p>}
        {c.files.map((f) => {
          const blocks = f.parts?.filter((x) => x.kind === "conflict") ?? [];
          const mine = choices[f.path] ?? [];
          const ready = blocks.length > 0 && blocks.every((_, i) => mine[i]);
          let n = -1;
          return (
            <div key={f.path} className="border border-border rounded-[8px] overflow-hidden">
              <div className="flex items-center gap-2 px-3 py-1.5 bg-surface-2">
                <span className="flex-1 font-mono text-[12.5px] truncate">{f.path}</span>
                <button className={small} onClick={() => projectOpenAt(p.id, `${p.path}\\${f.path}`, 1).catch((e) => toast(String(e)))}>
                  Éditeur
                </button>
                {f.parts ? (
                  <button className={small} disabled={!ready} onClick={() => act(() => gitResolve(p.id, f.path, mine), `${f.path} réglé.`)}>
                    Appliquer
                  </button>
                ) : (
                  <button className={small} title="Le fichier a été corrigé à la main" onClick={() => act(() => gitResolve(p.id, f.path, []), `${f.path} marqué résolu.`)}>
                    Marquer résolu
                  </button>
                )}
              </div>
              {!f.parts ? (
                <p className="px-3 py-2 text-text-3">Pas de blocs à choisir (fichier binaire, supprimé d'un côté, ou déjà corrigé) : règle-le dans l'éditeur, puis marque-le résolu.</p>
              ) : (
                <div className="divide-y divide-border">
                  {f.parts.map((part, j) => {
                    if (part.kind === "text") {
                      const lines = part.text.split("\n");
                      return (
                        <pre key={j} className="px-3 py-1 font-mono text-[12px] text-text-3 whitespace-pre-wrap break-all">
                          {lines.length > 4 ? `${lines.slice(0, 2).join("\n")}\n…\n${lines.slice(-3).join("\n")}` : part.text}
                        </pre>
                      );
                    }
                    const i = ++n;
                    return (
                      <div key={j} className="p-2 flex flex-col gap-2">
                        <div className="grid grid-cols-2 gap-2 max-[900px]:grid-cols-1">
                          {(["ours", "theirs"] as const).map((side) => (
                            <div key={side} className={`rounded-[7px] border ${mine[i] === side || mine[i] === "both" ? "border-accent" : "border-border"}`}>
                              <div className="px-2 py-1 text-[11.5px] text-text-3 border-b border-border">{side === "ours" ? op.ours : op.theirs}</div>
                              <pre className="px-2 py-1 font-mono text-[12px] text-text-2 whitespace-pre-wrap break-all select-text">{part[side] || " "}</pre>
                            </div>
                          ))}
                        </div>
                        <div className="flex gap-1.5">
                          {[
                            ["ours", `Garder « ${op.ours} »`],
                            ["theirs", `Garder « ${op.theirs} »`],
                            ["both", "Garder les deux"],
                          ].map(([v, text]) => (
                            <button key={v} className={`${small} ${mine[i] === v ? "border-accent bg-accent-soft" : ""}`} onClick={() => pick(f.path, i, v)}>
                              {text}
                            </button>
                          ))}
                        </div>
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          );
        })}
      </div>
    </section>
  );
}

function StashCard({ p, stashes, act, setStashes }: { p: Project; stashes: Stash[]; act: Act; setStashes: (s: Stash[]) => void }) {
  const [message, setMessage] = useState("");
  const [armed, setArmed] = useState<number | null>(null);
  const run = (action: string, index?: number, ok?: string) =>
    act(async () => {
      setStashes(await gitStash(p.id, action, index, message));
      setArmed(null);
      if (action === "push") setMessage("");
    }, ok);

  return (
    <section className={card}>
      <div className={head}>
        <h2 className={`flex-1 ${label}`}>Mis de côté {stashes.length > 0 && <span className="text-text-2">({stashes.length})</span>}</h2>
        <input
          className="h-[28px] w-[220px] px-2 rounded-[7px] border border-border bg-bg text-text text-[12.5px] outline-none focus:border-border-strong"
          placeholder="Nom (optionnel)"
          value={message}
          onChange={(e) => setMessage(e.target.value)}
        />
        <button className={small} title="Range les modifications en cours (fichiers nouveaux compris) et remet le dossier propre" onClick={() => run("push", undefined, "Modifications mises de côté.")}>
          <Archive size={13} />
          Mettre de côté
        </button>
      </div>
      {!stashes.length ? (
        <p className="p-4 text-[13px] text-text-3">Rien de côté. Pratique pour changer de branche ou faire un pull sans commiter un travail pas fini.</p>
      ) : (
        <div className="divide-y divide-border text-[13px]">
          {stashes.map((s) => (
            <div key={s.index} className="flex items-center gap-2 px-4 py-1.5">
              <span className="flex-1 min-w-0 truncate">{s.message}</span>
              <span className="text-[12px] text-text-3">{s.date}</span>
              <button className={small} title="Remet les modifications et retire la remise" onClick={() => run("pop", s.index, "Modifications reprises.")}>
                Reprendre
              </button>
              <button className={small} title="Remet les modifications et garde la remise" onClick={() => run("apply", s.index, "Modifications appliquées.")}>
                Appliquer
              </button>
              <button className={`${small} ${armed === s.index ? "text-red border-red/50" : ""}`} onClick={() => (armed === s.index ? run("drop", s.index, "Remise supprimée.") : setArmed(s.index))}>
                {armed === s.index ? "Supprimer pour de bon" : "Supprimer"}
              </button>
            </div>
          ))}
        </div>
      )}
    </section>
  );
}

function HistoryCard({ p, act, load }: { p: Project; act: Act; load: number }) {
  const [open, setOpen] = useState(false);
  const [commits, setCommits] = useState<Commit[]>([]);
  const [more, setMore] = useState(false);
  const [current, setCurrent] = useState<Commit | null>(null);
  const [detail, setDetail] = useState<{ files: string[]; diff: string } | null>(null);
  const [armed, setArmed] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    gitLog(p.id, 0).then((c) => {
      setCommits(c);
      setMore(c.length === 50);
    }, (e) => toast(String(e)));
  }, [p.id, open, load]);
  useEffect(() => {
    setDetail(null);
    setArmed(null);
    if (current) gitShow(p.id, current.hash).then(setDetail, (e) => toast(String(e)));
  }, [p.id, current]);

  const next = () =>
    gitLog(p.id, commits.length).then((c) => {
      setCommits((old) => [...old, ...c]);
      setMore(c.length === 50);
    });

  return (
    <section className={card}>
      <div className={`${head} ${open ? "" : "border-b-0"}`}>
        <h2 className={`flex-1 ${label}`}>Historique</h2>
        <button className={small} onClick={() => setOpen(!open)}>
          <History size={13} />
          {open ? "Masquer" : "Afficher"}
        </button>
      </div>
      {open && (
        <div className="grid grid-cols-[minmax(260px,380px)_minmax(0,1fr)] max-[1000px]:grid-cols-1">
          <div className="max-h-[480px] overflow-auto py-1 border-r border-border max-[1000px]:border-r-0 max-[1000px]:border-b">
            {commits.map((c) => (
              <button
                key={c.hash}
                onClick={() => setCurrent(c)}
                className={`w-full text-left flex flex-col px-4 py-1.5 ${current?.hash === c.hash ? "bg-surface-2" : "hover:bg-hover"}`}
              >
                <span className="text-[13px] truncate">
                  {c.refs && <span className="mr-1.5 text-accent text-[12px]">{c.refs}</span>}
                  {c.subject}
                </span>
                <span className="text-[11.5px] text-text-3">
                  {c.hash.slice(0, 7)} · {c.author} · {c.date}
                  {c.merge && " · fusion"}
                </span>
              </button>
            ))}
            {!commits.length && <p className="px-4 py-2 text-[13px] text-text-3">Aucun commit.</p>}
            {more && (
              <button className="w-full px-4 py-2 text-[12.5px] text-text-2 hover:bg-hover" onClick={next}>
                Plus ancien…
              </button>
            )}
          </div>
          <div className="min-w-0 max-h-[480px] overflow-auto">
            {!current ? (
              <p className="p-4 text-[13px] text-text-3">Choisis un commit pour voir ses changements.</p>
            ) : !detail ? (
              <p className="p-4 text-[13px] text-text-3">Chargement…</p>
            ) : (
              <>
                <div className="flex items-center gap-2 px-4 py-2 border-b border-border">
                  <span className="flex-1 font-mono text-[12px] text-text-3 select-text">{current.hash}</span>
                  <button
                    className={`${small} ${armed === current.hash ? "text-red border-red/50" : ""}`}
                    title="Crée un nouveau commit qui défait celui-ci (l'historique reste intact)"
                    onClick={() =>
                      armed === current.hash ? act(() => gitRevert(p.id, current.hash).then((r) => toast(`Commit ${r}`))).then(() => setArmed(null)) : setArmed(current.hash)
                    }
                  >
                    <Undo2 size={13} />
                    {armed === current.hash ? "Confirmer l'annulation" : "Annuler ce commit"}
                  </button>
                </div>
                {detail.files.length > 0 && (
                  <div className="px-4 py-2 border-b border-border flex flex-col gap-0.5 text-[12.5px]">
                    {detail.files.map((f) => (
                      <div key={f} className="flex items-center gap-2">
                        <span className="flex-1 min-w-0 font-mono truncate">{f}</span>
                        <button
                          className="text-text-3 hover:text-text"
                          title="Remet ce fichier comme après ce commit (à commiter ensuite)"
                          onClick={() => act(() => gitRestore(p.id, current.hash, f), `${f} remis comme dans ce commit.`)}
                        >
                          Remettre ce fichier
                        </button>
                      </div>
                    ))}
                  </div>
                )}
                <div className="py-2 font-mono text-[12.5px] leading-[1.55] select-text">
                  {detail.diff.split("\n").map((l, i) => (
                    <div key={i} className={`px-4 whitespace-pre-wrap break-all ${lineColor(l)}`}>
                      {l || " "}
                    </div>
                  ))}
                </div>
              </>
            )}
          </div>
        </div>
      )}
    </section>
  );
}
