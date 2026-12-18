// Filtri dell'elenco dei pazienti: valori di serie ed etichette di quelli accesi.

import type { PatientFilters } from "./api/types";
import { isoToItalian } from "./dates";
import { CONDITION_LABELS } from "./teeth";

export const NO_FILTERS: PatientFilters = {
  notSeenMonths: null,
  neverVisited: false,
  recall: null,
  visitedFrom: null,
  visitedTo: null,
  ageMin: null,
  ageMax: null,
  teethToTreat: false,
  toothCondition: null,
  privacyMissing: false,
  missingContact: null,
  documentCategory: null,
  documentMissing: false,
};

/** Sottomenù del pannello, dal più usato al più specifico. */
export type FilterGroup = "visits" | "age" | "teeth" | "records";

/** Un filtro acceso: in quale sottomenù sta, come si legge e cosa rimettere a posto per toglierlo. */
export interface FilterTag {
  id: string;
  group: FilterGroup;
  label: string;
  off: Partial<PatientFilters>;
}

export const NOT_SEEN_LABELS: [number, string][] = [
  [6, "6 mesi"],
  [12, "1 anno"],
  [24, "2 anni"],
];

export const RECALL_LABELS: [NonNullable<PatientFilters["recall"]>, string][] = [
  ["overdue", "Scaduto"],
  ["next30", "Entro 30 giorni"],
  ["next60", "Entro 60 giorni"],
  ["next90", "Entro 90 giorni"],
];

export const CONTACT_LABELS: [NonNullable<PatientFilters["missingContact"]>, string][] = [
  ["phone", "Senza telefono"],
  ["email", "Senza email"],
  ["both", "Senza telefono né email"],
];

const labelOf = <T,>(list: [T, string][], value: T) => list.find(([v]) => v === value)?.[1] ?? String(value);

/** Filtri accesi, nell'ordine del pannello. */
export function filterTags(f: PatientFilters): FilterTag[] {
  const tags: FilterTag[] = [];
  const add = (id: string, group: FilterGroup, label: string, off: Partial<PatientFilters>) => tags.push({ id, group, label, off });

  if (f.notSeenMonths !== null) add("notSeen", "visits", `Non viene da più di ${labelOf(NOT_SEEN_LABELS, f.notSeenMonths)}`, { notSeenMonths: null });
  if (f.neverVisited) add("never", "visits", "Nessuna visita registrata", { neverVisited: false });
  if (f.recall) add("recall", "visits", `Richiamo ${labelOf(RECALL_LABELS, f.recall).toLowerCase()}`, { recall: null });
  if (f.visitedFrom || f.visitedTo) {
    const [from, to] = [isoToItalian(f.visitedFrom), isoToItalian(f.visitedTo)];
    const label = from && to ? `Visite dal ${from} al ${to}` : from ? `Visite dal ${from}` : `Visite fino al ${to}`;
    add("visited", "visits", label, { visitedFrom: null, visitedTo: null });
  }
  if (f.ageMin !== null || f.ageMax !== null) {
    const label =
      f.ageMax === null ? `Età da ${f.ageMin}` : f.ageMin === null ? `Età fino a ${f.ageMax}` : f.ageMin === f.ageMax ? `Età ${f.ageMin}` : `Età ${f.ageMin}–${f.ageMax}`;
    add("age", "age", label, { ageMin: null, ageMax: null });
  }
  if (f.teethToTreat) add("treat", "teeth", "Denti da curare", { teethToTreat: false });
  if (f.toothCondition) add("tooth", "teeth", `Denti: ${CONDITION_LABELS[f.toothCondition].toLowerCase()}`, { toothCondition: null });
  if (f.privacyMissing) add("privacy", "records", "Privacy non firmata", { privacyMissing: false });
  if (f.missingContact) add("contact", "records", labelOf(CONTACT_LABELS, f.missingContact), { missingContact: null });
  if (f.documentCategory)
    add("document", "records", `${f.documentMissing ? "Senza" : "Con"} documenti: ${f.documentCategory}`, { documentCategory: null, documentMissing: false });
  return tags;
}
