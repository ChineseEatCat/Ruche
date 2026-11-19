import { useEffect, useState } from "react";
import { Play, RotateCw, Square } from "lucide-react";
import { closeWebSpace, mcdStart, mcdStop } from "../../lib/tauri";
import { toast } from "../../lib/store";
import { WebPane } from "../webspaces/WebView";

const btn = "h-[34px] inline-flex items-center gap-2 px-3.5 rounded-[8px] font-semibold border border-border bg-surface hover:bg-surface-2";

/** MCD / MLD : Merise Studio lancé en local par Ruche et affiché dans une webview (sans accès aux commandes, §9). */
export default function McdView() {
  const [url, setUrl] = useState<string | null>(null);
  const [state, setState] = useState<"starting" | "running" | "stopped" | "error">("starting");
  const [error, setError] = useState("");
  const start = () => {
    setState("starting");
    mcdStart().then(
      (u) => (setUrl(u), setState("running")),
      (e) => (setError(String(e)), setState("error")),
    );
  };
  // Arrêt : serveur Node arrêté et webview fermée (mémoire libérée)
  const stop = () =>
    closeWebSpace("mcd")
      .then(mcdStop)
      .then(() => setState("stopped"), (e) => toast(String(e)));
  useEffect(start, []);

  if (state === "running" && url)
    return (
      <WebPane
        target={{ key: "mcd", module: "mcd", id: "mcd", name: "Merise Studio", url, partition: "mcd" }}
        extra={
          <button className="h-[30px] flex items-center gap-2 px-3 rounded-[7px] text-text-2 hover:bg-hover hover:text-text font-medium" title="Arrêter Merise Studio" onClick={stop}>
            <Square size={13} />
            Arrêter
          </button>
        }
      />
    );
  return (
    <div className="h-full grid place-items-center">
      <div className="flex flex-col items-center gap-3 max-w-[520px] text-center">
        {state === "starting" && <p className="text-text-3">Démarrage de Merise Studio… (compilation si le projet a changé)</p>}
        {state === "error" && <p className="text-text-2">{error}</p>}
        {state === "stopped" && <p className="text-text-2">Merise Studio est arrêté.</p>}
        {state !== "starting" && (
          <button className={btn} onClick={start}>
            {state === "error" ? <RotateCw size={14} /> : <Play size={14} />}
            {state === "error" ? "Réessayer" : "Démarrer"}
          </button>
        )}
      </div>
    </div>
  );
}
