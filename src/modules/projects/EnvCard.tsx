import { useEffect, useState } from "react";
import { Eye, EyeOff, FilePlus2, Plus, Trash2 } from "lucide-react";
import { toast, useApp } from "../../lib/store";
import { isLocked } from "../../lib/features";
import LockScreen from "../../components/LockScreen";
import { projectEnvRead, projectEnvWrite, type Project } from "../../lib/tauri";

/** Ligne d'un fichier .env : variable modifiable, ou texte gardé tel quel (commentaire, ligne vide). */
type Line = { key: string; eq: string; prefix: string; value: string } | { text: string };

const VAR = /^(\s*(?:export\s+)?)([A-Za-z_][A-Za-z0-9_.]*)(\s*=)(.*)$/;

export function parseEnv(text: string): Line[] {
  const eol = text.includes("\r\n") ? "\r\n" : "\n";
  const lines = text.split(/\r?\n/);
  const out: Line[] = [];
  for (let i = 0; i < lines.length; i++) {
    const m = VAR.exec(lines[i]);
    if (!m) {
      out.push({ text: lines[i] });
      continue;
    }
    let value = m[4];
    // Valeur entre guillemets sur plusieurs lignes (clé privée…)
    const v = value.trimStart();
    const q = v[0];
    if ((q === '"' || q === "'") && v.indexOf(q, 1) === -1) {
      while (i + 1 < lines.length) {
        value += eol + lines[++i];
        if (lines[i].includes(q)) break;
      }
    }
    out.push({ prefix: m[1], key: m[2], eq: m[3], value });
  }
  return out;
}

export const serializeEnv = (lines: Line[], eol: string) =>
  lines.map((l) => ("key" in l ? `${l.prefix}${l.key}${l.eq}${l.value}` : l.text)).join(eol);

/** Masquée par défaut : clé sensible, ou URL avec identifiants (mysql://user:mdp@…). */
const sensitive = (key: string, value: string) =>
  /PASSWORD|PASSWD|SECRET|KEY|TOKEN|PRIVATE|CREDENTIAL/i.test(key) || /:\/\/[^/\s:@]+:[^@\s]+@/.test(value);

const btn =
  "h-[30px] inline-flex items-center gap-1.5 px-3 rounded-[7px] text-[13px] font-semibold border border-border bg-surface text-text hover:bg-surface-2";
const field = "h-[32px] px-2.5 rounded-[7px] border border-border bg-bg text-text font-mono text-[12.5px] outline-none focus:border-border-strong min-w-0";
const iconBtn = "w-[30px] h-[30px] rounded-[6px] grid place-items-center text-text-3 hover:bg-hover hover:text-text flex-none";

/** Éditeur des fichiers .env du projet (§11.3). Les valeurs sensibles sont masquées par défaut. */
/** Fichiers .env : masqués tant que la section « .env » est verrouillée. */
export default function EnvCard(props: { p: Project; files: string[]; reload: () => void }) {
  const locked = useApp((s) => isLocked(s, "env"));
  if (!locked) return <EnvEditor {...props} />;
  return (
    <section className="bg-surface border border-border rounded-[10px] py-6">
      <LockScreen name="Les fichiers .env" compact />
    </section>
  );
}

function EnvEditor({ p, files, reload }: { p: Project; files: string[]; reload: () => void }) {
  const [file, setFile] = useState(files[0]);
  const [saved, setSaved] = useState<string | null>(null);
  const [lines, setLines] = useState<Line[]>([]);
  const [shown, setShown] = useState<Set<number>>(new Set());
  const eol = saved?.includes("\r\n") ? "\r\n" : "\n";
  const dirty = saved !== null && serializeEnv(lines, eol) !== saved;

  const load = (name: string) => {
    setSaved(null);
    setShown(new Set());
    projectEnvRead(p.id, name).then(
      (text) => {
        setSaved(text);
        setLines(parseEnv(text));
      },
      (e) => toast(`${name} : ${e}`),
    );
  };
  useEffect(() => {
    const name = files.includes(file) ? file : files[0];
    setFile(name);
    load(name);
  }, [p.id, files.join("|")]);

  const pick = (name: string) => {
    if (dirty) return toast(`Enregistre ou annule d'abord les modifications de ${file}`);
    setFile(name);
    load(name);
  };

  const save = () => {
    const text = serializeEnv(lines, eol);
    projectEnvWrite(p.id, file, text).then(
      () => {
        setSaved(text);
        toast(`${file} enregistré`);
      },
      (e) => toast(`${file} : ${e}`),
    );
  };

  // .env.example sans .env : le copier
  const createEnv = () =>
    projectEnvRead(p.id, ".env.example")
      .then((text) => projectEnvWrite(p.id, ".env", text))
      .then(() => {
        toast(".env créé depuis .env.example");
        setFile(".env");
        reload();
      }, (e) => toast(String(e)));

  const update = (i: number, patch: { key?: string; value?: string }) =>
    setLines((ls) => ls.map((l, j) => (j === i && "key" in l ? { ...l, ...patch } : l)));
  const toggle = (i: number) =>
    setShown((s) => {
      const n = new Set(s);
      if (!n.delete(i)) n.add(i);
      return n;
    });

  return (
    <section className="bg-surface border border-border rounded-[10px]">
      <div className="flex items-center gap-2 px-4 py-2 border-b border-border">
        <h2 className="text-[11px] font-semibold uppercase tracking-[.06em] text-text-3 mr-2">Environnement</h2>
        <div className="flex flex-wrap gap-1 flex-1">
          {files.map((f) => (
            <button
              key={f}
              onClick={() => pick(f)}
              className={`h-[26px] px-2.5 rounded-[6px] font-mono text-[12px] border ${f === file ? "border-border-strong bg-surface-2 text-text" : "border-transparent text-text-2 hover:bg-hover"}`}
            >
              {f}
            </button>
          ))}
        </div>
        {!files.includes(".env") && files.includes(".env.example") && (
          <button className={btn} onClick={createEnv}>
            <FilePlus2 size={14} />
            Créer .env
          </button>
        )}
        {dirty && (
          <div className="flex gap-3 text-[13px] font-semibold">
            <button className="text-text-2 hover:text-text" onClick={() => setLines(parseEnv(saved!))}>
              Annuler
            </button>
            <button className="text-accent hover:underline" onClick={save}>
              Enregistrer
            </button>
          </div>
        )}
      </div>

      <div className="p-4 flex flex-col gap-1.5">
        {saved === null ? (
          <p className="text-text-3">Chargement…</p>
        ) : (
          lines.map((l, i) => {
            if (!("key" in l)) {
              return l.text.trim() ? (
                <div key={i} className="font-mono text-[12.5px] text-text-3 truncate px-1 py-0.5" title={l.text}>
                  {l.text}
                </div>
              ) : null;
            }
            const masked = sensitive(l.key, l.value) && !shown.has(i);
            const multi = l.value.includes("\n");
            return (
              <div key={i} className="flex items-start gap-2">
                <input className={`${field} w-[34%]`} value={l.key} spellCheck={false} onChange={(e) => update(i, { key: e.target.value })} />
                {multi && !masked ? (
                  <textarea
                    className={`${field} flex-1 h-auto py-1.5 resize-y`}
                    rows={Math.min(8, l.value.split("\n").length)}
                    value={l.value}
                    spellCheck={false}
                    onChange={(e) => update(i, { value: e.target.value })}
                  />
                ) : (
                  <input
                    className={`${field} flex-1`}
                    type={masked ? "password" : "text"}
                    autoComplete="off"
                    spellCheck={false}
                    readOnly={masked && multi}
                    value={l.value}
                    onChange={(e) => update(i, { value: e.target.value })}
                  />
                )}
                <button className={iconBtn} title={masked ? "Afficher" : "Masquer"} onClick={() => toggle(i)}>
                  {masked ? <Eye size={15} /> : <EyeOff size={15} />}
                </button>
                <button className={iconBtn} title="Supprimer la variable" onClick={() => {
                    setShown(new Set());
                    setLines((ls) => ls.filter((_, j) => j !== i));
                  }}>
                  <Trash2 size={14} />
                </button>
              </div>
            );
          })
        )}
        {saved !== null && (
          <button
            className={`${btn} self-start mt-1`}
            onClick={() => {
              // Avant la dernière ligne vide éventuelle, pour garder le retour à la ligne final
              setLines((ls) => {
                const at = ls.length && !("key" in ls[ls.length - 1]) && !(ls[ls.length - 1] as { text: string }).text ? ls.length - 1 : ls.length;
                return [...ls.slice(0, at), { prefix: "", key: "NOUVELLE_VARIABLE", eq: "=", value: "" }, ...ls.slice(at)];
              });
            }}
          >
            <Plus size={14} />
            Ajouter une variable
          </button>
        )}
      </div>
    </section>
  );
}
