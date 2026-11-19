import { invoke } from "@tauri-apps/api/core";

/** Écran sous la fenêtre, lu par Rust. */
export interface ScreenInfo {
  width: number;
  height: number;
  /** Zoom Windows : 1.25 pour 125 %. */
  scale: number;
  /** Zone utilisable sans la barre des tâches, en pixels logiques. */
  workWidth: number;
  workHeight: number;
  /** Diagonale lue dans l'écran, null si inconnue. */
  inches: number | null;
}

export const screenInfo = () => invoke<ScreenInfo>("screen_info");
export const setWindowSize = (width: number, height: number, maximized = false) =>
  invoke<void>("set_window_size", { width, height, maximized });

/** Écrans courants : diagonale, résolution, zoom Windows recommandé. */
export const SCREEN_PROFILES = [
  { id: "13-1080-150", inches: 13.3, width: 1920, height: 1080, scale: 1.5 },
  { id: "14-1080-125", inches: 14, width: 1920, height: 1080, scale: 1.25 },
  { id: "14-1600-150", inches: 14, width: 2560, height: 1600, scale: 1.5 },
  { id: "15-1080-100", inches: 15.6, width: 1920, height: 1080, scale: 1 },
  { id: "15-1080-125", inches: 15.6, width: 1920, height: 1080, scale: 1.25 },
  { id: "16-1600-150", inches: 16, width: 2560, height: 1600, scale: 1.5 },
  { id: "17-1080-100", inches: 17.3, width: 1920, height: 1080, scale: 1 },
  { id: "24-1080-100", inches: 24, width: 1920, height: 1080, scale: 1 },
  { id: "27-1440-100", inches: 27, width: 2560, height: 1440, scale: 1 },
  { id: "27-2160-150", inches: 27, width: 3840, height: 2160, scale: 1.5 },
  { id: "32-2160-150", inches: 32, width: 3840, height: 2160, scale: 1.5 },
  { id: "34-1440-100", inches: 34, width: 3440, height: 1440, scale: 1 },
] as const;

const COMMON_INCHES = [13.3, 14, 15.6, 16, 17.3, 21.5, 23.8, 24, 27, 31.5, 32, 34];
/** 26,7 lu dans l'écran → 27 (la diagonale vendue). */
export const snapInches = (x: number) => COMMON_INCHES.find((c) => Math.abs(c - x) <= 0.8) ?? Math.round(x * 10) / 10;

/** Part de l'écran occupée : tout l'écran sur un petit portable, moins sur un grand moniteur. */
const fraction = (inches: number) => (inches < 14 ? 1 : inches < 16.5 ? 0.92 : inches < 20 ? 0.85 : inches < 25 ? 0.78 : inches < 30 ? 0.7 : 0.62);

const TASKBAR = 48;
const round10 = (n: number) => Math.round(n / 10) * 10;

export interface WindowSize {
  width: number;
  height: number;
  maximized: boolean;
}

/** Taille de fenêtre (pixels logiques) pour une zone utilisable et une diagonale. */
export function sizeFor(workWidth: number, workHeight: number, inches: number | null): WindowSize {
  const f = fraction(inches ?? 21.5);
  if (f >= 1) return { width: workWidth, height: workHeight, maximized: true };
  return { width: Math.max(960, round10(workWidth * f)), height: Math.max(600, round10(workHeight * f)), maximized: false };
}

export const DEFAULT_SIZE: WindowSize = { width: 1280, height: 800, maximized: false };

/** Taille d'un profil enregistré (`ui.windowProfile`) sur l'écran actuel. */
export function profileSize(id: string, screen: ScreenInfo): WindowSize {
  if (id === "max") return { ...DEFAULT_SIZE, maximized: true };
  if (id === "auto") return sizeFor(screen.workWidth, screen.workHeight, screen.inches);
  const p = SCREEN_PROFILES.find((x) => x.id === id);
  if (!p) return DEFAULT_SIZE;
  return sizeFor(p.width / p.scale, p.height / p.scale - TASKBAR, p.inches);
}

export async function applyWindowProfile(id: string | null) {
  if (!id) return setWindowSize(DEFAULT_SIZE.width, DEFAULT_SIZE.height);
  const s = profileSize(id, await screenInfo());
  return setWindowSize(s.width, s.height, s.maximized);
}
