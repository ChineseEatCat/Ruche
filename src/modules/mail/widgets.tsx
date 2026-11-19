import { useMemo } from "react";
import { Mail } from "lucide-react";
import Badge from "../../components/Badge";
import Empty from "../../components/Empty";
import { forProfile, navigate, useApp } from "../../lib/store";
import { badgeCounts } from "../notifications/badges";

/** Non-lus par compte (calculés depuis le bus de notifications). */
export function MailUnreadWidget() {
  const accounts = useApp((s) => s.mailAccounts);
  const profile = useApp((s) => s.activeProfile);
  const s = useApp((s) => s);
  const unread = useMemo(() => badgeCounts(s), [s]);
  const visible = forProfile(accounts, profile);

  if (!visible.length) return <Empty>Aucun compte mail dans ce profil.</Empty>;
  return (
    <div className="flex flex-col -mx-2">
      {visible.map((a) => {
        const count = unread[`mail/${a.id}`] ?? 0;
        return (
          <button
            key={a.id}
            onClick={() => navigate({ module: "mail", sub: a.id })}
            className="h-10 flex items-center gap-3 px-2 rounded-[7px] hover:bg-hover text-left"
          >
            <Mail size={16} className="text-text-2" />
            <span className="flex-1 truncate font-medium">{a.name}</span>
            <Badge kind={count ? "red" : "grey"}>{count}</Badge>
          </button>
        );
      })}
    </div>
  );
}
