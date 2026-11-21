import { getState, setState, toast } from "../../lib/store";
import { closeWebSpaces, projectPresent, type Project } from "../../lib/tauri";

/** Début de la soutenance : « Ne pas déranger », sites intégrés fermés, projet en plein écran dans Edge. */
export function startPresentation(p: Project) {
  const { notifications } = getState();
  setState({
    presentation: { projectId: p.id, start: Date.now(), dnd: notifications.dnd },
    notifications: { ...notifications, dnd: true },
  });
  closeWebSpaces();
  if (p.localUrl) projectPresent(p.id).catch((e) => toast(String(e)));
}

/** Fin : « Ne pas déranger » revient comme avant. Le projet continue de tourner. */
export function endPresentation() {
  const { presentation, notifications } = getState();
  if (!presentation) return;
  setState({ presentation: null, notifications: { ...notifications, dnd: presentation.dnd } });
}

/** `mm:ss`, ou `h:mm:ss` au-delà d'une heure. */
export function elapsed(start: number) {
  const s = Math.max(0, Math.floor((Date.now() - start) / 1000));
  const mm = String(Math.floor(s / 60) % 60).padStart(2, "0");
  const ss = String(s % 60).padStart(2, "0");
  return s >= 3600 ? `${Math.floor(s / 3600)}:${mm}:${ss}` : `${mm}:${ss}`;
}
