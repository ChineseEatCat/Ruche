import { listen } from "@tauri-apps/api/event";
import { useEffect, useMemo, useRef, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { CalendarDays, Code, ExternalLink, FileText, Play, Route, Search, Settings, Square, Table2, Wrench } from "lucide-react";
import { navigate, setState, useApp } from "../lib/store";
import { launch } from "../modules/apps/apps";
import { appNavIcon, navSections, type NavEntry } from "../modules/registry";
import { tools } from "../data/tools";
import { allNotes, openNote, parentOf } from "../modules/notes/notes";
import { codeSearch, notesSearch, projectOpenAt, type CodeHit, type NoteHit } from "../lib/tauri";
import { endWork, launchProject, profileProjects } from "../modules/projects/projects";
import { start as startService, stop as stopService } from "../modules/services/services";
import { indexTables, knownTables, profileConnections } from "../modules/databases/databases";
import { slots } from "../modules/agenda/agenda";
import { indexRoutes, knownRoutes, openRoute } from "../modules/projects/routes";

interface Result {
  key: string;
  label: string;
  hint: string;
  icon: NavEntry["icon"];
  run: () => void;
  external?: boolean;
}

const norm = (t: string) => t.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase();

// Sans les « Ajouter un sous-site » répétés sous chaque espace
const flatten = (entries: NavEntry[]): NavEntry[] =>
  entries.filter((e) => !e.key.startsWith("add-sub/")).flatMap((e) => [e, ...flatten(e.children ?? [])]);

/** Recherche globale (§6.6) : navigation, applications, outils, notes (nom et contenu), paramètres. Ctrl+K donne le focus. */
export default function SearchBar() {
  const s = useApp((s) => s);
  const [q, setQ] = useState("");
  const [focused, setFocused] = useState(false);
  const [sel, setSel] = useState(0);
  const [hits, setHits] = useState<NoteHit[]>([]);
  const [code, setCode] = useState<CodeHit[]>([]);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey && !e.shiftKey && e.key.toLowerCase() === "k") {
        e.preventDefault();
        input.current?.focus();
        input.current?.select();
      }
    };
    window.addEventListener("keydown", onKey);
    // Raccourci global (Alt+Espace…) : Ruche est ramenée au premier plan par Rust, puis la recherche s'ouvre
    const off = listen("global-search", () => {
      input.current?.focus();
      input.current?.select();
    });
    return () => {
      window.removeEventListener("keydown", onKey);
      off.then((f) => f());
    };
  }, []);

  const all = useMemo<Result[]>(
    () => [
      ...navSections(s).flatMap((sec) =>
        flatten(sec.entries)
          .filter((e) => e.view)
          .map((e) => ({ key: e.key, label: e.label, hint: sec.label, icon: e.icon, run: () => navigate(e.view!) })),
      ),
      ...(s.installedApps ?? []).map((a) => ({
        key: `app/${a.id}`,
        label: a.name,
        hint: "Application",
        icon: appNavIcon(a),
        run: () => launch(a),
        external: true,
      })),
      { key: "settings", label: "Paramètres", hint: "Ruche", icon: Settings, run: () => navigate({ module: "settings" }) },
      ...allNotes(s.notesTree?.tree ?? []).map((n) => ({
        key: `note/${n.path}`,
        label: n.name,
        hint: parentOf(n.path) ? `Note · ${parentOf(n.path)}` : "Note",
        icon: FileText,
        run: () => openNote(n.path),
      })),
      // Actions : lancer / terminer un projet, démarrer / arrêter un service
      ...profileProjects(s).map((p) =>
        s.workingOn?.id === p.id
          ? { key: `end/${p.id}`, label: `Terminer ${p.name}`, hint: "Projet en cours", icon: Square, run: () => void endWork() }
          : { key: `launch/${p.id}`, label: `Lancer ${p.name}`, hint: "Projet", icon: Play, run: () => void launchProject(p) },
      ),
      ...(s.servicesConfig?.services ?? []).map((c) => {
        const on = s.serviceStatus.some((x) => x.id === c.id && x.state === "running");
        return { key: `svc/${c.id}`, label: `${on ? "Arrêter" : "Démarrer"} ${c.name}`, hint: "Service", icon: on ? Square : Play, run: () => void (on ? stopService(c.id) : startService(c.id)) };
      }),
      // Tables des bases déjà ouvertes ou joignables
      ...profileConnections(s).flatMap((c) =>
        [...knownTables].filter(([k]) => k.startsWith(`${c.id}/`)).flatMap(([k, names]) =>
          names.map((t) => ({
            key: `table/${k}/${t}`,
            label: t,
            hint: `Table · ${c.name}/${k.slice(c.id.length + 1)}`,
            icon: Table2,
            run: () => navigate({ module: "databases", sub: `${k}/${t}` }),
          })),
        ),
      ),
      ...tools.map((t) => ({
        key: `tool/${t.name}`,
        label: t.name,
        hint: `Outil · ${t.category}`,
        icon: Wrench,
        run: () => openUrl(t.url),
        external: true,
      })),
    ],
    [s],
  );

  const open = focused && q.trim().length > 0;
  // Signale la liste ouverte : la webview native qu'elle recouvrirait est masquée
  useEffect(() => {
    setState({ searchOpen: open });
  }, [open]);

  // Contenu des notes : recherche côté Rust, après une courte pause de frappe
  useEffect(() => {
    const text = q.trim();
    if (text.length < 3 || !s.notesTree) return setHits([]);
    const t = setTimeout(() => notesSearch(text).then(setHits, () => setHits([])), 250);
    return () => clearTimeout(t);
  }, [q, s.notesTree]);
  // Code des projets du profil (sans dépendances) : même pause de frappe, un peu plus longue
  useEffect(() => {
    const text = q.trim();
    const ids = profileProjects(s).map((p) => p.id);
    if (text.length < 3 || !ids.length) return setCode([]);
    const t = setTimeout(() => codeSearch(ids, text).then(setCode, () => setCode([])), 350);
    return () => clearTimeout(t);
  }, [q, s.projects, s.activeProfile]);
  useEffect(() => setSel(0), [q]);

  // Agenda : 7 jours passés, 60 jours à venir
  const events = useMemo<Result[]>(() => {
    const text = norm(q.trim());
    if (text.length < 2) return [];
    const now = new Date();
    const day = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
    return slots(s, new Date(+now - 7 * 864e5), new Date(+now + 60 * 864e5))
      .filter((x) => norm(x.title).includes(text))
      .slice(0, 4)
      .map((x) => ({
        key: `event/${x.key}`,
        label: x.title,
        hint: x.start.toLocaleString("fr-FR", { weekday: "short", day: "numeric", month: "short", ...(x.allDay ? {} : { hour: "2-digit", minute: "2-digit" }) }),
        icon: CalendarDays,
        run: () => navigate({ module: "agenda", sub: day(x.start) }),
      }));
  }, [q, s.agenda, s.agendaEvents]);

  // Routes des projets Symfony / Laravel du profil (chemin, nom ou contrôleur)
  const routes = useMemo<Result[]>(() => {
    const text = norm(q.trim());
    if (text.length < 2) return [];
    return profileProjects(s)
      .flatMap((p) => (knownRoutes.get(p.id) ?? []).map((r) => ({ p, r })))
      .filter(({ r }) => [r.path, r.name ?? "", r.controller ?? ""].some((v) => norm(v).includes(text)))
      .slice(0, 4)
      .map(({ p, r }) => ({
        key: `route/${p.id}/${r.method}/${r.path}`,
        label: `${r.method ? `${r.method.split("|")[0]} ` : ""}${r.path}`,
        hint: `Route · ${p.name}`,
        icon: Route,
        run: () => openRoute(p, r),
      }));
  }, [q, s.projects, s.activeProfile]);

  const named = q.trim() ? [...all.filter((r) => norm(r.label).includes(norm(q.trim()))).slice(0, 8), ...events, ...routes] : [];
  const inNotes: Result[] = hits
    .filter((h) => h.line > 0)
    .slice(0, 10 - Math.min(named.length, 7))
    .map((h) => ({ key: `hit/${h.path}/${h.line}`, label: h.text, hint: `Dans ${h.name}`, icon: FileText, run: () => openNote(h.path) }));
  const names = new Map(s.projects.map((p) => [p.id, p.name]));
  const inCode: Result[] = code.slice(0, 6).map((h) => ({
    key: `code/${h.file}/${h.line}`,
    label: h.text,
    hint: `${h.rel.split("/").pop()}:${h.line} · ${names.get(h.projectId) ?? ""}`,
    icon: Code,
    run: () => void projectOpenAt(h.projectId, h.file, h.line).catch(() => {}),
  }));
  const results = q.trim() ? [...named, ...inNotes, ...inCode] : [];

  const pick = (r?: Result) => {
    if (!r) return;
    r.run();
    setQ("");
    input.current?.blur();
  };

  return (
    <div className="relative flex-1 max-w-[560px] mx-auto">
      <label className="h-9 flex items-center gap-2.5 px-3 border border-border rounded-[9px] bg-surface text-text-3 focus-within:border-border-strong">
        <Search size={15} />
        <input
          ref={input}
          value={q}
          onChange={(e) => setQ(e.target.value)}
          onFocus={() => {
            setFocused(true);
            indexTables(s);
            indexRoutes(s);
          }}
          onBlur={() => setFocused(false)}
          onKeyDown={(e) => {
            if (e.key === "Enter") pick(results[sel]);
            if (e.key === "ArrowDown" || e.key === "ArrowUp") {
              e.preventDefault();
              const n = results.length;
              if (n) setSel((sel + (e.key === "ArrowDown" ? 1 : n - 1)) % n);
            }
            if (e.key === "Escape") {
              setQ("");
              input.current?.blur();
            }
          }}
          placeholder="Rechercher une app, un projet, une note, une table…"
          className="flex-1 min-w-0 bg-transparent outline-none text-text placeholder:text-text-3"
        />
        <span className="text-[11px] px-1.5 py-0.5 border border-border rounded-[5px]">Ctrl K</span>
      </label>

      {open && (
        <div className="anim-drop absolute z-50 top-[42px] inset-x-0 p-1 bg-surface border border-border rounded-[10px]">
          {results.length === 0 && <div className="px-3 py-2.5 text-text-3">Aucun résultat</div>}
          {results.map((r, i) => {
            const Icon = r.icon;
            return (
              <button
                key={r.key}
                // mousedown : se déclenche avant le blur de l'input
                onMouseDown={(e) => {
                  e.preventDefault();
                  pick(r);
                }}
                className={`w-full h-9 flex items-center gap-2.5 px-2.5 rounded-[7px] text-left hover:bg-hover ${i === sel ? "bg-surface-2" : ""}`}
              >
                <Icon size={16} className="text-text-2" />
                <span className="flex-1 truncate font-medium">{r.label}</span>
                <span className="text-[12px] text-text-3">{r.hint}</span>
                {r.external && <ExternalLink size={13} className="text-text-3" />}
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}
