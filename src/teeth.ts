// Denti in numerazione FDI e condizioni dell'odontogramma.
import type { ToothCondition } from "./api/types";

/** Numero FDI valido: 11–18, 21–28, 31–38, 41–48 (permanenti), 51–55 … 81–85 (decidui). */
export function isTooth(n: number): boolean {
  if (!Number.isInteger(n)) return false;
  const q = Math.floor(n / 10);
  const t = n % 10;
  return (q >= 1 && q <= 4 && t >= 1 && t <= 8) || (q >= 5 && q <= 8 && t >= 1 && t <= 5);
}

export type TeethParse = { ok: true; teeth: number[] } | { ok: false; error: string };

/** `"36, 37 46"` → `[36, 37, 46]`, in ordine e senza doppioni. Vuoto = nessun dente. */
export function parseTeeth(text: string): TeethParse {
  const parts = text.split(/[^0-9]+/).filter(Boolean);
  const bad = parts.filter((p) => !isTooth(Number(p)));
  if (bad.length > 0) {
    return { ok: false, error: `Dente non valido: ${bad.join(", ")}. Usa la numerazione FDI (11–48, decidui 51–85).` };
  }
  return { ok: true, teeth: [...new Set(parts.map(Number))].sort((a, b) => a - b) };
}

export const formatTeeth = (teeth: number[]) => teeth.join(", ");

/** Righe dell'odontogramma, come si guarda il paziente: arcata superiore, poi inferiore. */
export const PERMANENT = {
  upper: [18, 17, 16, 15, 14, 13, 12, 11, 21, 22, 23, 24, 25, 26, 27, 28],
  lower: [48, 47, 46, 45, 44, 43, 42, 41, 31, 32, 33, 34, 35, 36, 37, 38],
};
export const DECIDUOUS = {
  upper: [55, 54, 53, 52, 51, 61, 62, 63, 64, 65],
  lower: [85, 84, 83, 82, 81, 71, 72, 73, 74, 75],
};

export const isDeciduous = (n: number) => n >= 51;

export const CONDITION_LABELS: Record<ToothCondition, string> = {
  carie: "Carie",
  otturazione: "Otturazione",
  devitalizzato: "Devitalizzato",
  corona: "Corona",
  ponte: "Ponte",
  impianto: "Impianto",
  da_estrarre: "Da estrarre",
  mancante: "Mancante",
};

/** Sigla sul dente (una o due lettere). */
export const CONDITION_SHORT: Record<ToothCondition, string> = {
  carie: "C",
  otturazione: "O",
  devitalizzato: "D",
  corona: "Co",
  ponte: "P",
  impianto: "I",
  da_estrarre: "X",
  mancante: "–",
};
