import { useMemo } from "react";
import { AlertTriangle, Bell, XCircle } from "lucide-react";
import Empty from "../../components/Empty";
import { useApp, type Notification } from "../../lib/store";
import { moduleById } from "../registry";
import { openNotification, profileNotifications } from "./bus";

const LEVEL_ICON = { warning: AlertTriangle, error: XCircle };
const LEVEL_COLOR = { info: "text-text-2", warning: "text-yellow", error: "text-red" };

export const formatTime = (t: number) => new Date(t).toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" });

/** Une notification : icône du module (ou du niveau), titre, texte, heure, point si non lue. */
export function NotificationItem({ n }: { n: Notification }) {
  const Icon = n.level === "info" ? (moduleById(n.module)?.icon ?? Bell) : LEVEL_ICON[n.level];
  return (
    <button
      onClick={() => openNotification(n)}
      className="w-full flex items-start gap-3 px-2 py-2.5 rounded-[7px] hover:bg-hover text-left"
    >
      <Icon size={16} className={`mt-0.5 flex-none ${LEVEL_COLOR[n.level]}`} />
      <div className="flex-1 min-w-0">
        <div className={`truncate ${n.read ? "text-text-2" : "font-semibold"}`}>{n.title}</div>
        {n.body && <div className="text-[13px] text-text-3 line-clamp-2">{n.body}</div>}
      </div>
      <span className="text-[12px] text-text-3 flex-none">{formatTime(n.time)}</span>
      {!n.read && <span className="w-2 h-2 mt-1.5 rounded-full bg-accent flex-none" />}
    </button>
  );
}

export function RecentNotificationsWidget() {
  const history = useApp((s) => s.notificationHistory);
  const profile = useApp((s) => s.activeProfile);
  const recent = useMemo(() => profileNotifications(history, profile).slice(0, 5), [history, profile]);

  if (!recent.length) return <Empty>Aucune notification.</Empty>;
  return (
    <div className="-mx-2">
      {recent.map((n) => (
        <NotificationItem key={n.id} n={n} />
      ))}
    </div>
  );
}
