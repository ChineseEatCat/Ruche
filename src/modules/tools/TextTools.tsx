import { useMemo, useState } from "react";
import { Copy } from "lucide-react";
import { toast } from "../../lib/store";
import { diffLines, fromCsv, guessSep, toCsv, toYaml } from "./text";

const area = "w-full min-h-[200px] p-3 rounded-[8px] border border-border bg-bg font-mono text-[13px] text-text outline-none focus:border-border-strong resize-y";
const seg = (on: boolean) => `h-[30px] px-3 rounded-[7px] border text-[13px] ${on ? "border-accent bg-accent-soft text-text" : "border-border text-text-2 hover:text-text"}`;
const COLORS = { " ": "text-text-2", "-": "text-red bg-red/10", "+": "text-green bg-green/10" };

/** Comparer deux textes : lignes retirées (rouge) et ajoutées (vert), numéros des deux côtés. */
export function DiffTool() {
  const [left, setLeft] = useState("");
  const [right, setRight] = useState("");
  const diff = useMemo(() => (left || right ? diffLines(left, right) : []), [left, right]);
  const added = diff?.filter((l) => l.kind === "+").length ?? 0;
  const removed = diff?.filter((l) => l.kind === "-").length ?? 0;

  return (
    <>
      <div className="grid grid-cols-2 gap-3 max-[900px]:grid-cols-1">
        <textarea className={area} placeholder="Texte d'origine" value={left} onChange={(e) => setLeft(e.target.value)} spellCheck={false} />
        <textarea className={area} placeholder="Texte modifié" value={right} onChange={(e) => setRight(e.target.value)} spellCheck={false} />
      </div>
      {diff === null ? (
        <p className="text-[13px] text-red">Textes trop longs pour être comparés ici.</p>
      ) : (
        diff.length > 0 && (
          <>
            <p className="text-[13px] text-text-2">
              {added || removed ? (
                <>
                  <span className="text-green">+{added}</span> <span className="text-red">−{removed}</span> ligne{added + removed > 1 ? "s" : ""}
                </>
              ) : (
                "Textes identiques."
              )}
            </p>
            <div className="max-h-[520px] overflow-auto py-1 rounded-[8px] border border-border bg-surface font-mono text-[12.5px] leading-[1.55] select-text">
              {diff.map((l, i) => (
                <div key={i} className={`flex ${COLORS[l.kind]}`}>
                  <span className="w-[44px] shrink-0 pr-2 text-right text-text-3 select-none">{l.a ?? ""}</span>
                  <span className="w-[44px] shrink-0 pr-2 text-right text-text-3 select-none">{l.b ?? ""}</span>
                  <span className="w-4 shrink-0 select-none">{l.kind}</span>
                  <span className="flex-1 min-w-0 pr-3 whitespace-pre-wrap break-all">{l.text || " "}</span>
                </div>
              ))}
            </div>
          </>
        )
      )}
    </>
  );
}

type Mode = "yaml" | "csv" | "json";

/** JSON vers YAML, JSON vers CSV et CSV vers JSON. */
export function ConvertTool() {
  const [mode, setMode] = useState<Mode>("yaml");
  const [text, setText] = useState("");
  const [sep, setSep] = useState(";");
  const result = useMemo(() => {
    if (!text.trim()) return { value: "" };
    try {
      if (mode === "json") return { value: JSON.stringify(fromCsv(text, guessSep(text)), null, 2) };
      const data = JSON.parse(text);
      return { value: mode === "yaml" ? toYaml(data) : toCsv(data, sep) };
    } catch (e) {
      return { error: e instanceof Error ? e.message : String(e) };
    }
  }, [text, mode, sep]);

  return (
    <>
      <div className="flex items-center gap-1.5 flex-wrap">
        <button className={seg(mode === "yaml")} onClick={() => setMode("yaml")}>
          JSON → YAML
        </button>
        <button className={seg(mode === "csv")} onClick={() => setMode("csv")}>
          JSON → CSV
        </button>
        <button className={seg(mode === "json")} onClick={() => setMode("json")}>
          CSV → JSON
        </button>
        {mode === "csv" && (
          <select className="h-[30px] ml-2 px-2 rounded-[7px] border border-border bg-bg text-text text-[13px]" value={sep} onChange={(e) => setSep(e.target.value)}>
            <option value=";">Séparateur ; (Excel en français)</option>
            <option value=",">Séparateur ,</option>
            <option value={"\t"}>Tabulation</option>
          </select>
        )}
      </div>
      <textarea
        className={area}
        placeholder={mode === "json" ? "id;nom\n1;Dupont (première ligne : les noms des colonnes)" : '{ "nom": "Ruche" }  ou  [ { "id": 1 }, { "id": 2 } ]'}
        value={text}
        onChange={(e) => setText(e.target.value)}
        spellCheck={false}
      />
      <div className="relative">
        <pre
          className={`min-h-[44px] max-h-[420px] overflow-auto p-3 pr-12 rounded-[8px] border border-border bg-surface font-mono text-[13px] whitespace-pre-wrap break-all select-text ${result.error ? "text-red" : "text-text"}`}
        >
          {result.error ?? (result.value || " ")}
        </pre>
        {result.value && (
          <button
            className="absolute top-2 right-2 w-7 h-7 grid place-items-center rounded-[6px] text-text-3 hover:bg-surface-2 hover:text-text"
            title="Copier"
            onClick={() => navigator.clipboard.writeText(result.value!).then(() => toast("Copié"))}
          >
            <Copy size={14} />
          </button>
        )}
      </div>
    </>
  );
}
