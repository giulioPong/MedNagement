// Tre casi da non confondere mai: allergie scritte, "ne abbiamo parlato e non ne ha" e "nessuno
// l'ha ancora chiesto". Il secondo si salva come testo nel campo Allergie, così resta nel registro,
// nella stampa e nell'esportazione. Lo stesso confronto è in `phone/app.js`.

export const NO_ALLERGIES = "Nessuna allergia nota";
export const NOT_ASKED = "Allergie non indicate";

export type AllergyState = "known" | "none" | "unasked";

/** Solo la frase esatta vale "nessuna": qualunque altro testo si mostra come un'allergia. */
export function allergyState(text: string | null): AllergyState {
  const t = (text ?? "").trim().replace(/\s+/g, " ").replace(/\.$/, "").toLowerCase();
  return !t ? "unasked" : t === NO_ALLERGIES.toLowerCase() ? "none" : "known";
}

/** Allergie di due versioni tenute insieme: "nessuna" non resta scritto accanto a un'allergia. */
export function joinAllergies(theirs: string, mine: string, join: (a: string, b: string) => string): string {
  if (allergyState(theirs) !== "known") return mine;
  if (allergyState(mine) !== "known") return theirs;
  return join(theirs, mine);
}
