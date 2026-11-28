import { useEffect, useState } from "react";
import { homeDir } from "@tauri-apps/api/path";
import { setState, setUser, useApp } from "../lib/store";
import { AppLogo } from "./Identity";

const input = "h-[34px] px-3 rounded-[8px] border border-border bg-surface text-text outline-none focus:border-border-strong";

/** Premier lancement : prénom et pseudo, pré-remplis avec le nom du compte Windows (dossier personnel). */
export default function Welcome() {
  const open = useApp((s) => s.welcome);
  const [name, setName] = useState("");
  const [handle, setHandle] = useState("");

  useEffect(() => {
    if (!open) return;
    homeDir()
      .then((dir) => {
        const account = dir.replace(/[\\/]+$/, "").split(/[\\/]/).pop() ?? "";
        setName((n) => n || account.charAt(0).toUpperCase() + account.slice(1));
        setHandle((h) => h || account.toLowerCase().replace(/\s+/g, ""));
      })
      .catch(() => {});
  }, [open]);
  if (!open) return null;

  const done = name.trim() !== "";
  const save = () => {
    if (!done) return;
    setUser({ name: name.trim(), handle: handle.trim().replace(/^@/, "") || name.trim().toLowerCase().replace(/\s+/g, "") });
    setState({ welcome: false });
  };

  return (
    <div className="fixed inset-0 z-50 grid place-items-center bg-black/50 anim-overlay">
      <form
        className="w-[400px] max-w-[92vw] flex flex-col gap-4 p-5 rounded-[12px] border border-border bg-sidebar"
        onSubmit={(e) => {
          e.preventDefault();
          save();
        }}
      >
        <div className="flex items-center gap-3">
          <AppLogo size={34} />
          <div>
            <h2 className="font-semibold text-[16px]">Bienvenue dans Ruche</h2>
            <p className="text-[13px] text-text-3 mt-0.5">Comment t'appelles-tu ? Modifiable ensuite dans Paramètres.</p>
          </div>
        </div>
        <label className="flex flex-col gap-1.5 text-[13px] text-text-2">
          Prénom
          <input autoFocus className={input} value={name} onChange={(e) => setName(e.target.value)} />
        </label>
        <label className="flex flex-col gap-1.5 text-[13px] text-text-2">
          Pseudo
          <input className={input} value={handle} onChange={(e) => setHandle(e.target.value)} />
        </label>
        <button
          type="submit"
          disabled={!done}
          className="h-[34px] self-end px-4 rounded-[8px] font-semibold bg-accent text-white disabled:opacity-50"
        >
          Commencer
        </button>
      </form>
    </div>
  );
}
