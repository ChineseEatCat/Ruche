import { Component, type ErrorInfo, type ReactNode } from "react";
import { logUiError } from "../lib/tauri";

const btn = "h-[34px] inline-flex items-center gap-2 px-3.5 rounded-[8px] font-semibold border border-border bg-surface text-text hover:bg-surface-2";

/** Note une erreur de l'interface dans `logs/interface.log` du dossier de données (sans bloquer). */
export const reportError = (text: string) => logUiError(`${new Date().toISOString()} ${text}`).catch(() => {});

/**
 * Erreur pendant l'affichage : un message à la place de l'écran noir, notée dans le journal.
 * `retry` : par défaut, réaffiche la page ; tout en haut de l'app, recharge Ruche.
 */
export default class ErrorBoundary extends Component<{ children: ReactNode; retry?: () => void }, { error: Error | null }> {
  state = { error: null as Error | null };

  static getDerivedStateFromError(error: Error) {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    reportError(`${error.stack ?? error}${info.componentStack ?? ""}`);
  }

  render() {
    const { error } = this.state;
    if (!error) return this.props.children;
    const text = `${error.stack ?? error}`;
    return (
      <div className="h-full grid place-items-center p-8 bg-bg text-text">
        <div className="w-full max-w-[640px] flex flex-col gap-3 p-5 rounded-[10px] border border-border bg-surface">
          <div className="text-[16px] font-semibold">Cette page a rencontré une erreur</div>
          <p className="text-text-2">L'erreur est notée dans le journal de Ruche (logs/interface.log du dossier de données).</p>
          <pre className="max-h-[220px] overflow-auto p-3 rounded-[8px] bg-bg border border-border text-[12px] font-mono text-text-2 whitespace-pre-wrap select-text">{text}</pre>
          <div className="flex gap-2">
            <button className={`${btn} border-accent bg-accent text-white hover:bg-accent hover:brightness-110`} onClick={() => (this.props.retry ? this.props.retry() : this.setState({ error: null }))}>
              {this.props.retry ? "Recharger Ruche" : "Recharger la page"}
            </button>
            <button className={btn} onClick={() => navigator.clipboard.writeText(text).catch(() => {})}>
              Copier l'erreur
            </button>
          </div>
        </div>
      </div>
    );
  }
}
