import { useEffect } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { readUserFile } from "./files";
import { useApp } from "./store";
import { applyWindowProfile } from "./window";

/** Thèmes : tokens dans tokens.css, fonds (dégradés, grain) dans index.css. */
export const THEMES = [
  { id: "dark", name: "Sombre" },
  { id: "light", name: "Clair" },
  { id: "aurora", name: "Aurore · dégradé nuit" },
  { id: "mist", name: "Brume · dégradé clair" },
  { id: "paper", name: "Papier · clair chaud" },
  { id: "slate", name: "Ardoise · sombre adouci" },
] as const;
export type Theme = (typeof THEMES)[number]["id"];

export const FONTS = ["Inter", "Segoe UI", "Arial", "Verdana", "Georgia", "Consolas"];
export const FONT_SIZES = [13, 14, 15, 16];
export const ACCENTS = ["#7c6cff", "#3b82f6", "#14b8a6", "#3dd68c", "#f5b83d", "#f97316", "#e5484d", "#ec4899"];

const CUSTOM_FAMILY = "RucheCustom";

/** Applique thème, accent, police et taille du texte sur <html>. */
export function useAppearance() {
  const ui = useApp((s) => s.ui);
  const root = document.documentElement;

  useEffect(() => {
    root.dataset.theme = ui.theme;
    root.style.setProperty("--accent", ui.accent);
  }, [ui.theme, ui.accent]);

  useEffect(() => {
    root.dataset.density = ui.density;
  }, [ui.density]);

  // Taille du texte : l'interface est en px, on zoome la webview (14 px = 100 %), comme Ctrl+molette
  useEffect(() => {
    getCurrentWebview()
      .setZoom(ui.fontSize / 14)
      .catch((e) => console.error("Zoom impossible", e));
  }, [ui.fontSize]);

  // Taille de la fenêtre : profil enregistré, recalculé pour l'écran actuel (au démarrage et à chaque choix)
  useEffect(() => {
    if (ui.windowProfile) applyWindowProfile(ui.windowProfile).catch((e) => console.error("Taille de fenêtre impossible", e));
  }, [ui.windowProfile]);

  useEffect(() => {
    const family = ui.font === "custom" ? CUSTOM_FAMILY : ui.font;
    root.style.setProperty("--font-ui", `"${family}", "Segoe UI", system-ui, sans-serif`);
  }, [ui.font]);

  // Police importée : chargée depuis le dossier de données
  useEffect(() => {
    if (!ui.customFont) return;
    let face: FontFace | undefined;
    readUserFile(ui.customFont)
      .then((buf) => new FontFace(CUSTOM_FAMILY, buf).load())
      .then((f) => {
        face = f;
        document.fonts.add(f);
      })
      .catch((e) => console.error("Police importée illisible", e));
    return () => {
      if (face) document.fonts.delete(face);
    };
  }, [ui.customFont]);
}
