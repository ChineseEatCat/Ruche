import { useRef, type ReactNode } from "react";

const KEYWORDS = new Set(
  (
    "SELECT FROM WHERE AND OR NOT IN IS NULL AS ON JOIN LEFT RIGHT INNER OUTER FULL CROSS GROUP BY ORDER HAVING LIMIT OFFSET " +
    "INSERT INTO VALUES UPDATE SET DELETE CREATE TABLE VIEW INDEX DROP ALTER ADD COLUMN PRIMARY KEY FOREIGN REFERENCES " +
    "UNIQUE DEFAULT CONSTRAINT DISTINCT UNION ALL CASE WHEN THEN ELSE END EXISTS BETWEEN LIKE ILIKE ASC DESC WITH " +
    "TRUNCATE SHOW DESCRIBE EXPLAIN USE DATABASE SCHEMA IF BEGIN COMMIT ROLLBACK TRANSACTION RETURNING COUNT SUM AVG MIN MAX " +
    "TRUE FALSE AUTO_INCREMENT SERIAL INT INTEGER BIGINT VARCHAR TEXT BOOLEAN DATE DATETIME TIMESTAMP DECIMAL FLOAT"
  ).split(" "),
);

// Commentaire | chaîne ou identifiant entre guillemets | nombre | mot
const TOKEN = /(--[^\n]*|\/\*[\s\S]*?(?:\*\/|$))|('(?:[^'\\]|\\.|'')*'?|"(?:[^"]|"")*"?|`[^`]*`?)|\b(\d+(?:\.\d+)?)\b|\b([A-Za-z_]+)\b/g;

/** Coloration : mots-clés, chaînes, nombres, commentaires. */
function highlight(sql: string): ReactNode[] {
  const out: ReactNode[] = [];
  let last = 0;
  for (const m of sql.matchAll(TOKEN)) {
    const [text, comment, str, num, word] = m;
    const cls = comment
      ? "text-text-3 italic"
      : str
        ? "text-green"
        : num
          ? "text-yellow"
          : word && KEYWORDS.has(word.toUpperCase())
            ? "text-accent font-semibold"
            : null;
    if (!cls) continue;
    out.push(sql.slice(last, m.index), <span key={m.index} className={cls}>{text}</span>);
    last = m.index + text.length;
  }
  out.push(sql.slice(last), "\n");
  return out;
}

const box = "px-3.5 py-3 font-mono text-[13px] leading-[1.6] whitespace-pre-wrap break-words [tab-size:2]";

/** Zone de saisie SQL colorée (texte transparent par-dessus le rendu coloré). Ctrl+Entrée exécute. */
export default function SqlEditor({ value, onChange, onRun }: { value: string; onChange: (v: string) => void; onRun: () => void }) {
  const pre = useRef<HTMLPreElement>(null);
  return (
    <div className="relative h-full rounded-[8px] border border-border bg-bg focus-within:border-border-strong overflow-hidden">
      <pre ref={pre} aria-hidden className={`${box} absolute inset-0 m-0 overflow-hidden pointer-events-none text-text`}>
        {highlight(value)}
      </pre>
      <textarea
        value={value}
        spellCheck={false}
        aria-label="Requête SQL"
        placeholder="SELECT * FROM …   (Ctrl+Entrée pour exécuter)"
        onChange={(e) => onChange(e.target.value)}
        onScroll={(e) => pre.current && (pre.current.scrollTop = e.currentTarget.scrollTop)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
            e.preventDefault();
            onRun();
          }
        }}
        className={`${box} relative block w-full h-full resize-none bg-transparent text-transparent caret-[var(--text)] outline-none placeholder:text-text-3 selection:bg-accent-soft selection:text-transparent`}
      />
    </div>
  );
}
