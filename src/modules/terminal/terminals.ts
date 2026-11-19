import { listen } from "@tauri-apps/api/event";
// xterm.js est chargé au premier terminal ouvert : rien de plus au démarrage de Ruche
import type { Terminal } from "@xterm/xterm";
import type { FitAddon } from "@xterm/addon-fit";
import { getState, navigate, setState, toast } from "../../lib/store";
import { termClose, termOpen, termResize, termWrite, type Shell } from "../../lib/tauri";

/** Terminal xterm.js d'une session : gardé en vie quand on quitte la vue (seul son élément est détaché). */
export interface TermView {
  term: Terminal;
  fit: FitAddon;
  el: HTMLDivElement;
  opened: boolean;
}

export const views = new Map<number, TermView>();
/** Sortie reçue avant la création du terminal xterm (premier prompt). */
const early = new Map<number, string>();

const css = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();

export function listenTerminals() {
  listen<{ id: number; data: string }>("term-output", ({ payload }) => {
    const v = views.get(payload.id);
    if (v) v.term.write(payload.data);
    else early.set(payload.id, (early.get(payload.id) ?? "") + payload.data);
  });
  listen<number>("term-exit", ({ payload: id }) => {
    views.get(id)?.term.write("\r\n\x1b[90m[Processus terminé]\x1b[0m\r\n");
    setState((s) => ({ terminals: s.terminals.map((t) => (t.id === id ? { ...t, exited: true } : t)) }));
  });
}

/** Nouvel onglet : PowerShell ou invite de commandes, dans le dossier d'un projet si donné. */
export async function openTerminal(shell: Shell, project: string | null = null) {
  try {
    const [{ Terminal }, { FitAddon }] = await Promise.all([import("@xterm/xterm"), import("@xterm/addon-fit"), import("@xterm/xterm/css/xterm.css")]);
    const info = await termOpen(shell, project, 120, 30);
    const term = new Terminal({
      fontFamily: '"Cascadia Mono", Consolas, monospace',
      fontSize: 13,
      cursorBlink: true,
      scrollback: 5000,
      theme: { background: css("--bg"), foreground: css("--text"), cursor: css("--accent"), selectionBackground: css("--accent-soft") },
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.onData((d) => termWrite(info.id, d).catch(() => {}));
    term.onResize(({ cols, rows }) => termResize(info.id, cols, rows).catch(() => {}));
    // Ctrl+C avec une sélection : copier (sinon Ctrl+C interrompt, comme d'habitude)
    term.attachCustomKeyEventHandler((e) => {
      if (e.type === "keydown" && e.ctrlKey && e.key.toLowerCase() === "c" && term.hasSelection()) {
        navigator.clipboard.writeText(term.getSelection());
        term.clearSelection();
        return false;
      }
      return true;
    });
    const el = document.createElement("div");
    el.className = "h-full w-full";
    views.set(info.id, { term, fit, el, opened: false });
    const first = early.get(info.id);
    if (first) term.write(first);
    early.delete(info.id);
    setState((s) => ({ terminals: [...s.terminals, { id: info.id, title: info.title, exited: false }], activeTerminal: info.id }));
    navigate({ module: "terminal" });
  } catch (e) {
    toast(`Terminal : ${e}`);
  }
}

export function closeTerminal(id: number) {
  termClose(id).catch(() => {});
  views.get(id)?.term.dispose();
  views.delete(id);
  const { terminals, activeTerminal } = getState();
  const list = terminals.filter((t) => t.id !== id);
  setState({ terminals: list, activeTerminal: activeTerminal === id ? (list[list.length - 1]?.id ?? null) : activeTerminal });
}
