import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Check, CheckCheck, Copy, ExternalLink, GitPullRequest, KeyRound, LogOut, MessageSquare, RefreshCw } from "lucide-react";
import { toast, useApp } from "../../lib/store";
import { ago } from "../projects/projects";
import type { ModuleDef } from "../registry";
import Repos from "./Repos";
import { pressable } from "../../lib/pressable";
import {
  githubItems, githubLoginCancel, githubLoginStart, githubLoginWait, githubLogout, githubMarkRead, githubSetClientId, githubStatus,
  refreshGithub, REASONS, type GhItem, type GhStatus,
} from "./github";

const btn =
  "h-[34px] inline-flex items-center gap-2 px-3.5 rounded-[8px] font-semibold border border-border bg-surface text-text hover:bg-surface-2 disabled:opacity-40 disabled:pointer-events-none";
const primary = `${btn} border-accent bg-accent text-white hover:bg-accent hover:brightness-110`;
const input = "h-[34px] px-3 rounded-[8px] border border-border bg-bg text-text outline-none focus:border-border-strong";
const iconBtn = "w-[30px] h-[30px] rounded-[6px] grid place-items-center text-text-3 hover:bg-hover hover:text-text flex-none";
const since = (iso: string) => ago(Date.parse(iso) / 1000);

type Tab = "notifications" | "pr" | "issue" | "repos";

/** Pas encore de Client ID : créer l'application OAuth sur GitHub (une seule fois). */
function Setup({ done }: { done: () => void }) {
  const [id, setId] = useState("");
  const save = () => githubSetClientId(id).then(done, (e) => toast(String(e)));
  return (
    <div className="max-w-[620px] flex flex-col gap-4 p-5 rounded-[10px] border border-border bg-surface">
      <div className="flex items-center gap-2 font-semibold">
        <KeyRound size={17} className="text-accent" />
        Relier Ruche à ton compte GitHub
      </div>
      <ol className="list-decimal pl-5 flex flex-col gap-1.5 text-text-2">
        <li>
          Crée une application OAuth sur GitHub{" "}
          <button className="text-accent hover:underline" onClick={() => openUrl("https://github.com/settings/applications/new")}>
            (ouvrir la page)
          </button>
          .
        </li>
        <li>Nom : Ruche. Homepage URL et Redirect URI : http://localhost (non utilisées).</li>
        <li>Coche « Enable Device Flow », décoche « Expire user access tokens » (sinon il faut se reconnecter toutes les 8 h), puis « Register application ».</li>
        <li>Colle ici le Client ID affiché (pas de secret à créer).</li>
      </ol>
      <div className="flex gap-2">
        <input className={`${input} flex-1 font-mono`} placeholder="Ov23li…" value={id} onChange={(e) => setId(e.target.value)} onKeyDown={(e) => e.key === "Enter" && save()} />
        <button className={primary} disabled={!id.trim()} onClick={save}>
          Enregistrer
        </button>
      </div>
    </div>
  );
}

/** Connexion : code à saisir sur github.com/login/device, Ruche attend l'autorisation. */
function Login({ done }: { done: () => void }) {
  const [code, setCode] = useState<{ userCode: string; verificationUri: string } | null>(null);
  const start = async () => {
    try {
      const c = await githubLoginStart();
      setCode(c);
      const login = await githubLoginWait();
      toast(`Connecté à GitHub : @${login}`);
      done();
      refreshGithub();
    } catch (e) {
      if (!String(e).includes("annulée")) toast(String(e));
      setCode(null);
    }
  };
  const open = () => {
    navigator.clipboard.writeText(code!.userCode).catch(() => {});
    openUrl(code!.verificationUri);
  };
  return (
    <div className="max-w-[520px] flex flex-col items-start gap-4 p-5 rounded-[10px] border border-border bg-surface">
      {code ? (
        <>
          <div className="text-text-2">Saisis ce code sur GitHub pour autoriser Ruche :</div>
          <div className="font-mono text-[30px] font-bold tracking-[.12em] select-text">{code.userCode}</div>
          <div className="flex gap-2">
            <button className={primary} onClick={open}>
              <Copy size={15} />
              Copier le code et ouvrir GitHub
            </button>
            <button className={btn} onClick={() => githubLoginCancel()}>
              Annuler
            </button>
          </div>
          <div className="text-[13px] text-text-3">En attente de l'autorisation…</div>
        </>
      ) : (
        <>
          <div className="text-text-2">Connecte ton compte pour voir tes dépôts, pull requests, issues et notifications.</div>
          <button className={primary} onClick={start}>
            Se connecter à GitHub
          </button>
        </>
      )}
    </div>
  );
}

function Row({ url, title, meta, right }: { url: string; title: React.ReactNode; meta: React.ReactNode; right?: React.ReactNode }) {
  return (
    <div className="group flex items-center gap-3 px-4 py-2.5 hover:bg-surface-2 cursor-pointer" {...pressable(() => openUrl(url))}>
      <div className="flex-1 min-w-0">
        <div className="font-medium truncate">{title}</div>
        <div className="text-[12.5px] text-text-3 truncate">{meta}</div>
      </div>
      {right}
      <ExternalLink size={14} className="text-text-3 opacity-0 group-hover:opacity-100 flex-none" />
    </div>
  );
}

const List = ({ children, empty }: { children: React.ReactNode[] | null; empty: string }) =>
  children === null ? (
    <p className="text-text-3">Chargement…</p>
  ) : !children.length ? (
    <p className="text-text-3">{empty}</p>
  ) : (
    <div className="rounded-[10px] border border-border bg-surface divide-y divide-border overflow-hidden">{children}</div>
  );

function Notifications() {
  const list = useApp((s) => s.githubNotifs);
  const read = (id?: string) => githubMarkRead(id).then(refreshGithub, (e) => toast(String(e)));
  return (
    <div className="flex flex-col gap-3">
      {!!list?.length && (
        <button className={`${btn} self-end`} onClick={() => read()}>
          <CheckCheck size={15} />
          Tout marquer comme lu
        </button>
      )}
      <List empty="Aucune notification non lue.">
        {list?.map((n) => (
          <Row
            key={n.id}
            url={n.url}
            title={n.title}
            meta={`${n.repo} · ${REASONS[n.reason] ?? n.reason} · ${since(n.updated)}`}
            right={
              <button
                className={iconBtn}
                title="Marquer comme lu"
                onClick={(e) => {
                  e.stopPropagation();
                  read(n.id);
                }}
              >
                <Check size={15} />
              </button>
            }
          />
        )) ?? null}
      </List>
    </div>
  );
}

function Items({ kind }: { kind: "pr" | "issue" }) {
  const [list, setList] = useState<GhItem[] | null>(null);
  useEffect(() => {
    setList(null);
    githubItems(kind).then(setList, (e) => (toast(String(e)), setList([])));
  }, [kind]);
  return (
    <List empty={kind === "pr" ? "Aucune pull request ouverte qui te concerne." : "Aucune issue ouverte qui te concerne."}>
      {list?.map((i) => (
        <Row
          key={i.url}
          url={i.url}
          title={
            <>
              {i.draft && <span className="mr-1.5 px-1.5 py-0.5 rounded-[5px] bg-surface-2 text-[11.5px] text-text-2">Brouillon</span>}
              {i.title}
            </>
          }
          meta={`${i.repo}#${i.number} · @${i.author} · ${since(i.updated)}`}
          right={
            i.comments > 0 && (
              <span className="flex items-center gap-1 text-[12.5px] text-text-3">
                <MessageSquare size={13} />
                {i.comments}
              </span>
            )
          }
        />
      )) ?? null}
    </List>
  );
}

/** GitHub (§11.3) : notifications, pull requests, issues, dépôts. */
export default function GitHubView(_: { module: ModuleDef; sub?: string }) {
  const [status, setStatus] = useState<GhStatus | null>(null);
  const [tab, setTab] = useState<Tab>("notifications");
  const [key, setKey] = useState(0);
  const unread = useApp((s) => s.githubNotifs?.length ?? 0);
  const load = () => githubStatus().then(setStatus, (e) => toast(String(e)));
  useEffect(() => {
    load();
  }, []);

  const header = (
    <div className="flex items-center gap-2">
      <h1 className="flex-1 text-[26px] font-bold tracking-[-0.02em]">GitHub</h1>
      {status?.login && (
        <>
          <span className="text-text-2 mr-1">@{status.login}</span>
          <button
            className={btn}
            onClick={() => {
              refreshGithub();
              setKey((k) => k + 1);
            }}
          >
            <RefreshCw size={14} />
            Actualiser
          </button>
          <button className={btn} title="Se déconnecter" onClick={() => githubLogout().then(() => (load(), refreshGithub()))}>
            <LogOut size={14} />
          </button>
        </>
      )}
    </div>
  );

  if (!status) return <p className="text-text-3">Chargement…</p>;
  if (!status.clientId)
    return (
      <div className="flex flex-col gap-5">
        {header}
        <Setup done={load} />
      </div>
    );
  if (!status.login)
    return (
      <div className="flex flex-col gap-5">
        {header}
        <Login done={load} />
      </div>
    );

  const tabs: [Tab, string][] = [
    ["notifications", unread ? `Notifications (${unread})` : "Notifications"],
    ["pr", "Pull requests"],
    ["issue", "Issues"],
    ["repos", "Dépôts"],
  ];
  return (
    <div className="flex flex-col gap-5">
      {header}
      <div className="flex gap-1.5">
        {tabs.map(([id, name]) => (
          <button
            key={id}
            onClick={() => setTab(id)}
            className={`h-[32px] px-3.5 rounded-[7px] border text-[13.5px] font-medium ${tab === id ? "border-border-strong bg-surface-2 text-text" : "border-border text-text-2 hover:bg-hover"}`}
          >
            {id === "pr" && <GitPullRequest size={14} className="inline mr-1.5 -mt-0.5" />}
            {name}
          </button>
        ))}
      </div>
      <div key={`${tab}-${key}`}>
        {tab === "notifications" ? <Notifications /> : tab === "repos" ? <Repos login={status.login} /> : <Items kind={tab} />}
      </div>
    </div>
  );
}
