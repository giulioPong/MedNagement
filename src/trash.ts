// Cosa succede a quello che si sposta nel cestino: dipende dallo svuotamento automatico, che di
// serie è spento ma si può attivare nelle Impostazioni.

import type { TrashSettings } from "./api/types";

export const retentionLabel = (days: number) => (days === 365 ? "1 anno" : `${days} giorni`);

/** `null`: impostazioni non (ancora) lette. Non si promette nulla che potrebbe non essere vero. */
export function trashNote(settings: TrashSettings | null): string {
  if (settings === null)
    return "Dal cestino si può ripristinare, ma se nelle Impostazioni è attivo lo svuotamento automatico dopo il tempo scelto viene eliminato definitivamente.";
  return settings.retentionDays
    ? `Dal cestino si può ripristinare solo entro ${retentionLabel(settings.retentionDays)}: poi viene eliminato definitivamente, da solo (Impostazioni → Cestino).`
    : "Dal cestino si può ripristinare tutto in qualsiasi momento: nulla viene eliminato da solo.";
}
