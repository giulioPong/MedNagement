// Modifiche non salvate (bozza di una visita, anamnesi in modifica, modulo del paziente).
//
// Chi ha una bozza la dichiara con `useUnsavedChanges(dirty)`. Prima di qualsiasi cosa che
// smonterebbe quella bozza (Esc, "Torna alla ricerca", cambio di sezione o di tab, Ctrl+F,
// "Blocca archivio") si chiama `confirmDiscard()`: senza bozze risponde subito di sì,
// altrimenti chiede con una finestra di Windows.
// Il blocco automatico per inattività non chiede nulla: l'archivio si chiude comunque. Avvisa un
// minuto prima (`IdleWarning`) e, dopo lo sblocco, dice se è andata persa una bozza.

import { useEffect } from "react";
import { askDiscardChanges } from "./api/dialogs";

const dirty = new Set<symbol>();
/** Salvataggi in corso: `true` se riusciti. */
const saving = new Set<Promise<boolean>>();

/**
 * Registra un salvataggio in corso (`true` se riuscito). Chi intanto vuole lasciare la schermata
 * aspetta l'esito: se è riuscito procede, se no resta dov'è e vede l'errore.
 */
export function trackSave(p: Promise<boolean>): Promise<boolean> {
  const settled = p.catch(() => false);
  saving.add(settled);
  void settled.finally(() => saving.delete(settled));
  return p;
}

/** Registra una bozza finché `isDirty` è vero e il componente è montato. */
export function useUnsavedChanges(isDirty: boolean) {
  useEffect(() => {
    if (!isDirty) return;
    const token = Symbol("bozza");
    dirty.add(token);
    return () => {
      dirty.delete(token);
    };
  }, [isDirty]);
}

export function hasUnsavedChanges(): boolean {
  return dirty.size > 0;
}

let asking: Promise<boolean> | null = null;

/** Una sola domanda alla volta (es. Esc premuto due volte). */
function ask(): Promise<boolean> {
  asking ??= askDiscardChanges()
    .catch(() => false) // finestra non disponibile: meglio non perdere nulla
    .finally(() => (asking = null));
  return asking;
}

/**
 * `true` se si può procedere: nessuna bozza in giro, o l'utente accetta di perderle. Con un
 * salvataggio in corso prima se ne aspetta l'esito; se non è riuscito si resta (`false`).
 */
export async function confirmDiscard(): Promise<boolean> {
  while (saving.size > 0) {
    const results = await Promise.all([...saving]);
    if (results.includes(false)) return false;
  }
  return dirty.size === 0 ? true : ask();
}

/** Per l'"Annulla" di una singola bozza: chiede solo se quella bozza è cambiata. */
export function confirmDiscardDraft(isDirty: boolean): Promise<boolean> {
  return isDirty ? ask() : Promise.resolve(true);
}
