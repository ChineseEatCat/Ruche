import { useEffect, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Sparkles } from "lucide-react";
import { getState, setState } from "../lib/store";
import { releaseNotes } from "../lib/tauri";
import { renderMarkdown } from "../modules/notes/markdown";

/** Après une mise à jour : notes de la release GitHub de la version installée, montrées une seule fois. */
export default function WhatsNew() {
  const [notes, setNotes] = useState<{ version: string; html: string } | null>(null);
  useEffect(() => {
    getVersion().then(async (version) => {
      const { seenVersion, welcome } = getState();
      if (seenVersion === version) return;
      setState({ seenVersion: version });
      // Premier lancement : l'accueil suffit
      if (welcome) return;
      const md = await releaseNotes().catch(() => null);
      if (md) setNotes({ version, html: renderMarkdown(md) });
    }, () => {});
  }, []);
  if (!notes) return null;
  const close = () => setNotes(null);
  return (
    <div className="fixed inset-0 z-50 grid place-items-center bg-black/50 anim-overlay" onClick={close}>
      <div className="w-[560px] max-w-[92vw] max-h-[80vh] flex flex-col gap-4 p-5 rounded-[12px] border border-border bg-sidebar" onClick={(e) => e.stopPropagation()}>
        <h2 className="flex items-center gap-2 font-semibold text-[16px]">
          <Sparkles size={17} className="text-accent" />
          Nouveautés de Ruche {notes.version}
        </h2>
        <div
          className="md overflow-y-auto"
          dangerouslySetInnerHTML={{ __html: notes.html }}
          onClick={(e) => {
            const href = (e.target as HTMLElement).closest("a")?.getAttribute("data-href");
            if (href) openUrl(href).catch(() => {});
          }}
        />
        <div className="flex justify-end">
          <button className="h-[34px] px-3.5 rounded-[8px] font-semibold bg-accent text-white hover:brightness-110" onClick={close} autoFocus>
            Compris
          </button>
        </div>
      </div>
    </div>
  );
}
