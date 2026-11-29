import { useEffect, useState } from "react";
import { Bot } from "lucide-react";
import { toast } from "../../lib/store";
import { agentSkillInstall, agentSkillRemove, agentSkillStatus, type SkillTarget } from "../../lib/tauri";

const btn = "h-[34px] inline-flex items-center gap-2 px-3.5 rounded-[8px] font-semibold border border-border bg-surface text-text hover:bg-surface-2 disabled:opacity-60";

/** Compétence (Agent Skill) qui apprend à Claude Code, Codex… à lire le contexte de dev de Ruche (`ruche agent …`). */
export default function AgentSection() {
  const [targets, setTargets] = useState<SkillTarget[]>([]);
  useEffect(() => void agentSkillStatus().then(setTargets), []);
  const installed = targets.some((t) => t.installed);
  const act = (f: () => Promise<SkillTarget[]>, done: string) =>
    f().then(
      (t) => {
        setTargets(t);
        toast(done);
      },
      (e) => toast(String(e)),
    );

  return (
    <section className="mt-8">
      <h2 className="text-[11px] font-semibold uppercase tracking-[.06em] text-text-3 mb-2.5">Assistants de code</h2>
      <div className="bg-surface border border-border rounded-[10px] divide-y divide-border">
        <div className="flex items-center gap-3 px-5 py-4">
          <p className="flex-1 text-[13px] text-text-3">
            Compétence « ruche » pour Claude Code, Codex et les assistants compatibles Agent Skills : ils lisent eux-mêmes l'URL locale, les services, les erreurs PHP, les dumps, les requêtes SQL et
            les mails de dev du projet. Lecture seule, sans mots de passe ni valeurs de .env.
          </p>
          <button className={btn} onClick={() => act(agentSkillInstall, installed ? "Compétence mise à jour." : "Compétence installée : relance ton assistant.")}>
            <Bot size={15} />
            {installed ? "Mettre à jour" : "Installer"}
          </button>
          {installed && (
            <button className={btn} onClick={() => act(agentSkillRemove, "Compétence retirée.")}>
              Retirer
            </button>
          )}
        </div>
        {installed && (
          <div className="px-5 py-3 flex flex-col gap-1 text-[12.5px]">
            {targets.map((t) => (
              <div key={t.path} className="flex gap-2">
                <span className={t.installed ? "text-green" : "text-text-3"}>{t.installed ? "●" : "○"}</span>
                <span className="w-[190px] text-text-2">{t.name}</span>
                <span className="font-mono text-text-3 truncate select-text">{t.path}</span>
              </div>
            ))}
          </div>
        )}
      </div>
    </section>
  );
}
