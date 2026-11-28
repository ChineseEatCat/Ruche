import type { KeyboardEvent, SyntheticEvent } from "react";

/** Élément cliquable qui ne peut pas être un <button> (il en contient un) : atteignable au Tab, Entrée ou Espace l'active. */
export const pressable = (fn: (e: SyntheticEvent) => void) => ({
  role: "button",
  tabIndex: 0,
  onClick: fn,
  onKeyDown: (e: KeyboardEvent) => {
    // Touche sur un bouton intérieur : c'est lui qui agit
    if (e.target !== e.currentTarget || (e.key !== "Enter" && e.key !== " ")) return;
    e.preventDefault();
    fn(e);
  },
});
