import { useState } from "react";
import { Plus, Trash2 } from "lucide-react";
import { toast, useApp } from "../../lib/store";
import { namedIcons } from "../registry";
import { COLORS } from "../webspaces/SpaceDialog";
import { addProfile, fallbackOf, removeProfile, updateProfile } from "./profiles";

const input = "h-[32px] px-3 rounded-[8px] border border-border bg-bg text-text outline-none focus:border-border-strong min-w-0";
const btn = "h-[32px] inline-flex items-center gap-2 px-3 rounded-[8px] font-semibold border border-border bg-surface text-text hover:bg-surface-2";
const iconBtn = "w-[32px] h-[32px] flex-none rounded-[8px] grid place-items-center border border-border hover:bg-surface-2";

/** Paramètres > Profils (§6.15) : nom, icône, couleur ; ajout et suppression. */
export default function ProfilesSection() {
  const s = useApp((s) => s);
  const [confirm, setConfirm] = useState<string | null>(null);
  // Lu au rendu, pas au chargement : registry importe Paramètres, qui importe ce fichier (import circulaire)
  const ICONS = Object.keys(namedIcons);

  return (
    <section className="mt-8">
      <h2 className="text-[11px] font-semibold uppercase tracking-[.06em] text-text-3 mb-2.5">Profils</h2>
      <div className="bg-surface border border-border rounded-[10px] divide-y divide-border">
        {s.profiles.map((p) => {
          const Icon = namedIcons[p.icon] ?? namedIcons.user;
          const next = ICONS[(ICONS.indexOf(p.icon) + 1) % ICONS.length];
          return (
            <div key={p.id} className="flex flex-col gap-2 px-5 py-3">
              <div className="flex items-center gap-3">
                <button className={iconBtn} title="Changer l'icône" aria-label={`Icône de ${p.name}`} onClick={() => updateProfile(p.id, { icon: next })}>
                  <Icon size={16} style={{ color: p.color }} />
                </button>
                <input
                  className={`${input} flex-1`}
                  maxLength={30}
                  aria-label="Nom du profil"
                  value={p.name}
                  onChange={(e) => updateProfile(p.id, { name: e.target.value })}
                  onBlur={(e) => !e.target.value.trim() && updateProfile(p.id, { name: "Profil" })}
                />
                <div className="flex gap-1.5">
                  {COLORS.map((c) => (
                    <button
                      key={c}
                      aria-label={`Couleur ${c}`}
                      onClick={() => updateProfile(p.id, { color: c })}
                      className={`w-5 h-5 rounded-full border-2 ${p.color === c ? "border-text" : "border-transparent"}`}
                      style={{ background: c }}
                    />
                  ))}
                </div>
                {p.id === s.activeProfile && <span className="text-[12px] text-text-3">Actif</span>}
                <button
                  className={`${iconBtn} text-text-2 hover:text-red disabled:opacity-30 disabled:pointer-events-none`}
                  title={s.profiles.length < 2 ? "Il faut au moins un profil" : "Supprimer le profil"}
                  disabled={s.profiles.length < 2}
                  onClick={() => setConfirm(p.id)}
                >
                  <Trash2 size={14} />
                </button>
              </div>
              {confirm === p.id && (
                <div className="flex items-center gap-2 text-[13px]">
                  <span className="flex-1 text-text-2">
                    Supprimer « {p.name} » ? Ce qui n'est que dans ce profil (comptes, espaces, projets, connexions) passe dans «{" "}
                    {s.profiles.find((x) => x.id === fallbackOf(s, p.id))?.name} ». Ses favoris, son accueil et ses modules sont retirés.
                  </span>
                  <button
                    className={`${btn} text-red`}
                    onClick={() => {
                      setConfirm(null);
                      removeProfile(p.id).then(
                        () => toast(`Profil « ${p.name} » supprimé`),
                        (e) => toast(`Suppression impossible : ${e}`),
                      );
                    }}
                  >
                    Supprimer
                  </button>
                  <button className={btn} onClick={() => setConfirm(null)}>
                    Annuler
                  </button>
                </div>
              )}
            </div>
          );
        })}
        <div className="px-5 py-3">
          <button className={btn} onClick={addProfile}>
            <Plus size={14} />
            Nouveau profil
          </button>
        </div>
      </div>
    </section>
  );
}
