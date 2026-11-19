import { useMemo } from "react";
import { CalendarClock, CalendarDays, GitPullRequest, Mail, MessageSquare, Server, type LucideIcon } from "lucide-react";
import Badge from "../../components/Badge";
import { isModuleEnabled, navigate, useApp } from "../../lib/store";
import { badgeCounts } from "../notifications/badges";
import { runningCount } from "../services/services";
import { addDays, dayKind, deadlines, dueIn, hm, KINDS, slots, startOfDay } from "../agenda/agenda";

/** Bloc « Aujourd'hui » : la suite de la journée (agenda) et ce qui attend (non-lus, services). */
export function TodayWidget() {
  const s = useApp((s) => s);
  const now = new Date();
  const minute = Math.floor(+now / 60_000);
  const day = useMemo(() => slots(s, startOfDay(now), addDays(now, 1)), [s.agenda, s.agendaEvents, Math.floor(minute / 1440)]);
  const left = day.filter((x) => x.end > now);
  const due = useMemo(() => deadlines(s, 7), [s.agendaEvents, Math.floor(minute / 1440)]);
  const kind = dayKind(s, day, now);
  const counts = useMemo(() => badgeCounts(s), [s]);
  const on = (m: string) => isModuleEnabled(s, m);
  const services = s.servicesConfig?.services.length ?? 0;
  const rows: { module: string; icon: LucideIcon; label: string; count: number; red: boolean }[] = [
    { module: "mail", icon: Mail, label: "Mails non lus", count: counts.mail ?? 0, red: true },
    { module: "chat", icon: MessageSquare, label: "Messages non lus", count: counts.chat ?? 0, red: true },
    { module: "github", icon: GitPullRequest, label: "Notifications GitHub", count: counts.github ?? 0, red: true },
    { module: "services", icon: Server, label: `Services en marche (sur ${services})`, count: runningCount(s), red: false },
  ];

  return (
    <div className="flex flex-col gap-3">
      {on("agenda") && (
        <div className="flex flex-col gap-1.5">
          <div className="flex items-center gap-2 text-[12.5px] text-text-2">
            <span className="capitalize">{now.toLocaleDateString("fr-FR", { weekday: "long", day: "numeric", month: "long" })}</span>
            {kind && kind !== "autre" && <span className="px-1.5 rounded-[4px] text-[10.5px] font-semibold bg-surface-2">{KINDS[kind]}</span>}
          </div>
          {left.length ? (
            left.slice(0, 4).map((x) => (
              <button key={x.key} onClick={() => navigate({ module: "agenda" })} className="flex items-center gap-3 text-left hover:bg-hover rounded-[7px] -mx-2 px-2 py-1">
                <span className="w-1 self-stretch rounded-full" style={{ background: x.cal.color }} />
                <span className="w-[86px] flex-none text-[12.5px] text-text-2">{x.allDay ? "Journée" : `${hm(x.start)}–${hm(x.end)}`}</span>
                <span className="font-medium truncate">{x.title}</span>
                {x.location && <span className="text-[12.5px] text-text-3 truncate">{x.location}</span>}
              </button>
            ))
          ) : (
            <button onClick={() => navigate({ module: "agenda" })} className="flex items-center gap-2 text-text-3 text-[13px] text-left">
              <CalendarDays size={14} />
              {day.length ? "Plus rien de prévu aujourd'hui." : "Rien de prévu aujourd'hui."}
            </button>
          )}
          {left.length > 4 && <span className="text-[12px] text-text-3">+{left.length - 4} autres</span>}
        </div>
      )}
      {due.length > 0 && (
        <div className="flex flex-col -mx-2 border-t border-border pt-2">
          {due.slice(0, 3).map(({ slot, event }) => {
            const project = s.projects.find((p) => p.id === event.projectId);
            return (
              <button key={slot.key} onClick={() => navigate(project ? { module: "projects", sub: project.id } : { module: "agenda" })} className="h-9 flex items-center gap-3 px-2 rounded-[7px] hover:bg-hover text-left">
                <CalendarClock size={16} className="text-yellow" />
                <span className="flex-1 truncate">
                  {slot.title}
                  {project && <span className="text-text-3"> · {project.name}</span>}
                </span>
                <span className="text-[12.5px] text-yellow font-medium">{dueIn(slot.start)}</span>
              </button>
            );
          })}
        </div>
      )}
      <div className="flex flex-col -mx-2 border-t border-border pt-2">
        {rows
          .filter((r) => on(r.module) && (r.module !== "services" || services > 0))
          .map((r) => (
            <button key={r.module} onClick={() => navigate({ module: r.module })} className="h-9 flex items-center gap-3 px-2 rounded-[7px] hover:bg-hover text-left">
              <r.icon size={16} className="text-text-2" />
              <span className="flex-1 truncate">{r.label}</span>
              <Badge kind={r.count && r.red ? "red" : "grey"}>{r.count}</Badge>
            </button>
          ))}
      </div>
    </div>
  );
}
