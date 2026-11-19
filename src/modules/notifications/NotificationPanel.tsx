import { useEffect, useMemo } from "react";
import { BellOff, CheckCheck, Trash2, X } from "lucide-react";
import { setState, useApp, type Notification } from "../../lib/store";
import { clearNotifications, markAllRead, profileNotifications } from "./bus";
import { NotificationItem } from "./widgets";

const close = () => setState({ notificationPanel: false });

function dayLabel(t: number) {
  const day = new Date(t).setHours(0, 0, 0, 0);
  const today = new Date();
  today.setHours(0, 0, 0, 0);
  if (day === today.getTime()) return "Aujourd'hui";
  today.setDate(today.getDate() - 1); // setDate : correct aux changements d'heure
  if (day === today.getTime()) return "Hier";
  return new Date(t).toLocaleDateString("fr-FR", { weekday: "long", day: "numeric", month: "long" });
}

/** Regroupe par jour, en gardant l'ordre (plus récent d'abord). */
function groupByDay(list: Notification[]) {
  const groups: { label: string; items: Notification[] }[] = [];
  for (const n of list) {
    const label = dayLabel(n.time);
    const last = groups[groups.length - 1];
    if (last?.label === label) last.items.push(n);
    else groups.push({ label, items: [n] });
  }
  return groups;
}

const iconBtn = "w-[30px] h-[30px] rounded-[6px] grid place-items-center text-text-2 hover:bg-hover hover:text-text";

/** Centre de notifications (§6.16) : panneau à droite. */
export default function NotificationPanel() {
  const history = useApp((s) => s.notificationHistory);
  const profile = useApp((s) => s.activeProfile);
  const dnd = useApp((s) => s.notifications.dnd);
  const groups = useMemo(() => groupByDay(profileNotifications(history, profile)), [history, profile]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && close();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  return (
    <>
      <div className="fixed inset-0 top-[52px] z-30" onClick={close} />
      <aside className="anim-panel fixed z-40 top-[52px] right-0 bottom-0 w-[380px] flex flex-col bg-sidebar border-l border-border">
        <header className="h-[52px] flex-none flex items-center gap-1 pl-4 pr-2 border-b border-border">
          <h2 className="flex-1 font-semibold text-[15px]">Notifications</h2>
          <button
            className={`${iconBtn} ${dnd ? "text-accent" : ""}`}
            title={dnd ? "Désactiver « Ne pas déranger »" : "Ne pas déranger"}
            aria-pressed={dnd}
            onClick={() => setState((s) => ({ notifications: { ...s.notifications, dnd: !dnd } }))}
          >
            <BellOff size={16} />
          </button>
          <button className={iconBtn} title="Tout marquer comme lu" onClick={markAllRead}>
            <CheckCheck size={16} />
          </button>
          <button className={iconBtn} title="Effacer" onClick={clearNotifications}>
            <Trash2 size={16} />
          </button>
          <button className={iconBtn} title="Fermer" onClick={close}>
            <X size={16} />
          </button>
        </header>

        {dnd && (
          <div className="px-4 py-2 text-[13px] text-text-2 bg-accent-soft border-b border-border">
            Ne pas déranger : pas de notification Windows.
          </div>
        )}

        <div className="flex-1 overflow-y-auto px-2 pb-4">
          {!groups.length && <p className="px-2 pt-6 text-text-3">Aucune notification.</p>}
          {groups.map((g) => (
            <div key={g.label}>
              <div className="px-2 pt-4 pb-1 text-[11px] font-semibold uppercase tracking-[.06em] text-text-3">{g.label}</div>
              {g.items.map((n) => (
                <NotificationItem key={n.id} n={n} />
              ))}
            </div>
          ))}
        </div>
      </aside>
    </>
  );
}
