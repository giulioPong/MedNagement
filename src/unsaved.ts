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

/** `true` se si può procedere: nessuna bozza in giro, o l'utente accetta di perderle. */
export function confirmDiscard(): Promise<boolean> {
  return dirty.size === 0 ? Promise.resolve(true) : ask();
}

/** Per l'"Annulla" di una singola bozza: chiede solo se quella bozza è cambiata. */
export function confirmDiscardDraft(isDirty: boolean): Promise<boolean> {
  return isDirty ? ask() : Promise.resolve(true);
}
