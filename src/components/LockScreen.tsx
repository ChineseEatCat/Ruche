import { useEffect, useState } from "react";
import { KeyRound, Lock } from "lucide-react";
import { setState, toast } from "../lib/store";
import { lockCheckPin, lockStatus, lockWindows } from "../lib/features";

const btn = "h-[36px] inline-flex items-center gap-2 px-4 rounded-[8px] font-semibold border border-accent bg-accent text-white hover:brightness-110 disabled:opacity-40";
const unlock = () => setState({ unlocked: true });

/** Section verrouillée : mot de passe du compte Windows, ou le code de Ruche. */
export default function LockScreen({ name, compact }: { name: string; compact?: boolean }) {
  const [status, setStatus] = useState<{ pin: boolean } | null>(null);
  const [pin, setPin] = useState("");
  const [busy, setBusy] = useState(false);

  const windows = () => {
    setBusy(true);
    lockWindows()
      .then((ok) => (ok ? unlock() : toast("Vérification annulée")), (e) => toast(String(e)))
      .finally(() => setBusy(false));
  };
  useEffect(() => {
    lockStatus().then(setStatus, () => setStatus({ pin: false }));
  }, []);

  const check = () =>
    lockCheckPin(pin).then(
      (ok) => (ok ? unlock() : (toast("Code incorrect"), setPin(""))),
      (e) => toast(String(e)),
    );

  return (
    <div className={`grid place-items-center ${compact ? "" : "h-full min-h-[60vh]"}`}>
      <div className="flex flex-col items-center gap-4 text-center max-w-[380px]">
        <div className="w-14 h-14 rounded-full grid place-items-center bg-accent-soft text-accent">
          <Lock size={24} />
        </div>
        <div>
          <div className="font-semibold text-[17px]">{name} {compact ? "sont verrouillés" : "est verrouillé"}</div>
          <div className="text-text-3 text-[13px] mt-1">Déverrouille pour {compact ? "les afficher" : "afficher cette section"}.</div>
        </div>
        <button className={btn} disabled={busy} onClick={windows}>
          <KeyRound size={16} />
          Mot de passe Windows
        </button>
        {status?.pin && (
          <form
            className="flex gap-2"
            onSubmit={(e) => {
              e.preventDefault();
              check();
            }}
          >
            <input
              type="password"
              inputMode="numeric"
              maxLength={12}
              placeholder="Code"
              className="h-[36px] w-[140px] px-3 rounded-[8px] border border-border bg-bg text-center tracking-[.3em] outline-none focus:border-border-strong"
              value={pin}
              onChange={(e) => setPin(e.target.value.replace(/\D/g, ""))}
            />
            <button className={btn} disabled={pin.length < 4}>
              OK
            </button>
          </form>
        )}
      </div>
    </div>
  );
}
