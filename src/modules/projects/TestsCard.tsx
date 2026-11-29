import { useEffect, useState } from "react";
import { CircleCheck, CircleSlash, CircleX, Play, RotateCw } from "lucide-react";
import { toast } from "../../lib/store";
import { projectOpenAt, projectTestRunners, type Project, type TestCase } from "../../lib/tauri";
import { knownRuns, runTests } from "./tests";

const label = "text-[11px] font-semibold uppercase tracking-[.06em] text-text-3";
const small = "h-[28px] inline-flex items-center gap-1.5 px-2.5 rounded-[7px] text-[12.5px] font-semibold border border-border bg-surface hover:bg-surface-2 disabled:opacity-60";
const NAMES: Record<string, string> = { phpunit: "PHPUnit", vitest: "Vitest" };
/** `client/vitest` → `Vitest · client` (tests d'un sous-dossier front ou back). */
const nameOf = (r: string) => r.replace(/^(?:(.+)\/)?(\w+)$/, (_, sub: string | undefined, n: string) => (NAMES[n] ?? n) + (sub ? ` · ${sub}` : ""));
const ICON = {
  passed: <CircleCheck size={14} className="shrink-0 text-green" />,
  failed: <CircleX size={14} className="shrink-0 text-red" />,
  skipped: <CircleSlash size={14} className="shrink-0 text-text-3" />,
};

/** Tests du projet (PHPUnit, Vitest) : résultats par fichier, échec ouvert dans l'éditeur à la ligne. */
export default function TestsCard({ p }: { p: Project }) {
  const [runners, setRunners] = useState<string[]>([]);
  const [runner, setRunner] = useState("");
  const [cases, setCases] = useState<TestCase[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [time, setTime] = useState(0);

  useEffect(() => {
    projectTestRunners(p.id).then((r) => {
      setRunners(r);
      pick(r[0] ?? "");
    }, () => {});
  }, [p.id]);
  // Résultat venu d'ailleurs (relance après un pull)
  useEffect(() => {
    const sync = () => setCases(knownRuns.get(`ruche.tests.${p.id}.${runner}`) ?? null);
    window.addEventListener("ruche-tests", sync);
    return () => window.removeEventListener("ruche-tests", sync);
  }, [p.id, runner]);
  const pick = (r: string) => {
    setRunner(r);
    setCases(knownRuns.get(`ruche.tests.${p.id}.${r}`) ?? null);
    setError(null);
  };
  if (!runners.length) return null;

  const run = (only: TestCase[] = []) => {
    setBusy(true);
    setError(null);
    const start = Date.now();
    runTests(p, runner, only)
      .then((c) => (setCases(c), setTime(Date.now() - start)), (e) => setError(String(e)))
      .finally(() => setBusy(false));
  };
  const open = (c: TestCase) => projectOpenAt(p.id, c.file, c.line ?? 1).catch((e) => toast(String(e)));

  const failed = cases?.filter((c) => c.status === "failed") ?? [];
  const count = (s: TestCase["status"]) => cases?.filter((c) => c.status === s).length ?? 0;
  // Par fichier, ceux en échec d'abord
  const files = [...new Set(cases?.map((c) => c.file))].sort((a, b) => +failed.some((c) => c.file === b) - +failed.some((c) => c.file === a));
  const rel = (f: string) => (f.toLowerCase().startsWith(p.path.toLowerCase()) ? f.slice(p.path.length).replace(/^[\\/]+/, "") : f);

  return (
    <section className="bg-surface border border-border rounded-[10px]">
      <div className="flex items-center gap-2 px-4 py-2.5 border-b border-border">
        <h2 className={`flex-1 ${label}`}>Tests</h2>
        {runners.length > 1 &&
          runners.map((r) => (
            <button key={r} className={`${small} ${r === runner ? "bg-surface-2" : ""}`} onClick={() => pick(r)}>
              {nameOf(r)}
            </button>
          ))}
        {!!failed.length && (
          <button className={small} disabled={busy} onClick={() => run(failed)}>
            <RotateCw size={13} />
            Relancer les échecs ({failed.length})
          </button>
        )}
        <button className={small} disabled={busy} onClick={() => run()}>
          <Play size={13} className={busy ? "animate-pulse" : ""} />
          {busy ? "Tests en cours…" : `Lancer ${nameOf(runner)}`}
        </button>
      </div>
      {error ? (
        <pre className="p-4 text-[12.5px] text-red whitespace-pre-wrap break-all select-text">{error}</pre>
      ) : !cases ? (
        <p className="p-4 text-[13px] text-text-3">Pas encore lancés. Après un pull, Ruche relancera ces tests et te préviendra si l'un d'eux casse.</p>
      ) : (
        <>
          <p className="px-4 pt-3 text-[12.5px] text-text-2">
            <span className="text-green">{count("passed")} réussi{count("passed") > 1 ? "s" : ""}</span>
            {" · "}
            <span className={failed.length ? "text-red font-semibold" : ""}>
              {failed.length} échoué{failed.length > 1 ? "s" : ""}
            </span>
            {!!count("skipped") && ` · ${count("skipped")} ignoré${count("skipped") > 1 ? "s" : ""}`}
            {!!time && ` · ${(time / 1000).toLocaleString("fr-FR", { maximumFractionDigits: 1 })} s`}
          </p>
          <div className="max-h-[420px] overflow-auto p-2">
            {files.map((f) => {
              const list = cases.filter((c) => c.file === f);
              const ko = list.filter((c) => c.status === "failed").length;
              return (
                <details key={f} open={!!ko} className="rounded-[7px]">
                  <summary className="flex items-center gap-2 px-2 py-1 rounded-[7px] cursor-pointer hover:bg-hover text-[12.5px]">
                    {ICON[ko ? "failed" : list.every((c) => c.status === "skipped") ? "skipped" : "passed"]}
                    <span className="font-mono truncate">{rel(f)}</span>
                    <span className="text-text-3">{ko ? `${ko}/${list.length}` : list.length}</span>
                  </summary>
                  <div className="pl-6">
                    {list.map((c, i) => (
                      <div key={`${c.id}-${i}`} className="py-0.5">
                        <button className="w-full flex items-center gap-2 px-2 py-0.5 rounded-[7px] hover:bg-hover text-left text-[12.5px]" title="Ouvrir dans l'éditeur" onClick={() => open(c)}>
                          {ICON[c.status]}
                          <span className="flex-1 truncate">
                            {c.suite && <span className="text-text-3">{c.suite.split("\\").pop()} › </span>}
                            {c.name}
                          </span>
                          {c.line && <span className="font-mono text-[11.5px] text-text-3">:{c.line}</span>}
                          <span className="w-[56px] text-right text-[11.5px] text-text-3">{c.ms} ms</span>
                        </button>
                        {c.status === "failed" && c.message && (
                          <pre className="ml-8 mr-2 my-1 max-h-[160px] overflow-auto p-2 rounded-[7px] border border-border bg-bg font-mono text-[11.5px] text-text-2 whitespace-pre-wrap break-all select-text">
                            {c.message}
                          </pre>
                        )}
                      </div>
                    ))}
                  </div>
                </details>
              );
            })}
          </div>
        </>
      )}
    </section>
  );
}
