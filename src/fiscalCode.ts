// Calcolo del codice fiscale (DM 23/12/1976): cognome, nome, data e sesso, comune o stato di
// nascita, carattere di controllo. Il codice "vero" è quello assegnato dall'Agenzia delle
// Entrate: in caso di omocodia (due persone con lo stesso codice) alcune cifre vengono
// sostituite da lettere, e qui non si può sapere. Va sempre confrontato con la tessera.

const MONTHS = "ABCDEHLMPRST";
const VOWELS = new Set(["A", "E", "I", "O", "U"]);

/** Solo lettere A-Z: accenti tolti, apostrofi e spazi eliminati. */
function letters(s: string): string {
  return s
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toUpperCase()
    .replace(/[^A-Z]/g, "");
}

function split(s: string): { cons: string[]; vows: string[] } {
  const all = [...letters(s)];
  return { cons: all.filter((c) => !VOWELS.has(c)), vows: all.filter((c) => VOWELS.has(c)) };
}

function pad3(chars: string[]): string {
  return (chars.join("") + "XXX").slice(0, 3);
}

export function surnameCode(surname: string): string {
  const { cons, vows } = split(surname);
  return pad3([...cons, ...vows]);
}

/** Con 4 o più consonanti si prendono la 1ª, la 3ª e la 4ª. */
export function nameCode(name: string): string {
  const { cons, vows } = split(name);
  if (cons.length >= 4) return cons[0] + cons[2] + cons[3];
  return pad3([...cons, ...vows]);
}

const ODD: Record<string, number> = {
  0: 1, 1: 0, 2: 5, 3: 7, 4: 9, 5: 13, 6: 15, 7: 17, 8: 19, 9: 21,
  A: 1, B: 0, C: 5, D: 7, E: 9, F: 13, G: 15, H: 17, I: 19, J: 21, K: 2, L: 4, M: 18,
  N: 20, O: 11, P: 3, Q: 6, R: 8, S: 12, T: 14, U: 16, V: 10, W: 22, X: 25, Y: 24, Z: 23,
};

function evenValue(c: string): number {
  return /[0-9]/.test(c) ? Number(c) : c.charCodeAt(0) - 65;
}

/** Carattere di controllo dei primi 15 caratteri. */
export function checkChar(first15: string): string {
  let sum = 0;
  [...first15].forEach((c, i) => {
    sum += i % 2 === 0 ? ODD[c] : evenValue(c); // posizioni 1, 3, 5… = indici pari
  });
  return String.fromCharCode(65 + (sum % 26));
}

/** Codice catastale di un comune (`H501`) o di uno stato estero (`Z404`). */
export const PLACE_CODE = /^[A-Z]\d{3}$/;

export type FiscalCodeInput = {
  lastName: string;
  firstName: string;
  /** `YYYY-MM-DD` */
  birthDate: string;
  sex: "M" | "F";
  placeCode: string;
};

/** Quello che manca per calcolarlo (vuoto se c'è tutto). */
export function missingForFiscalCode(i: Partial<FiscalCodeInput>): string[] {
  const missing: string[] = [];
  if (!i.lastName || !letters(i.lastName)) missing.push("cognome");
  if (!i.firstName || !letters(i.firstName)) missing.push("nome");
  if (!i.birthDate || !/^\d{4}-\d{2}-\d{2}$/.test(i.birthDate)) missing.push("data di nascita");
  if (i.sex !== "M" && i.sex !== "F") missing.push("sesso");
  if (!i.placeCode || !PLACE_CODE.test(i.placeCode.toUpperCase())) missing.push("comune o stato di nascita");
  return missing;
}

export function computeFiscalCode(i: FiscalCodeInput): string {
  const [y, m, d] = i.birthDate.split("-").map(Number);
  const day = String(d + (i.sex === "F" ? 40 : 0)).padStart(2, "0");
  const first15 =
    surnameCode(i.lastName) + nameCode(i.firstName) + String(y % 100).padStart(2, "0") + MONTHS[m - 1] + day + i.placeCode.toUpperCase();
  return first15 + checkChar(first15);
}

// ───── comuni ─────

export interface Comune {
  name: string;
  province: string;
  code: string;
}

let comuni: Comune[] | null = null;

/** Elenco ISTAT dei comuni, caricato solo quando serve (circa 160 KB). */
export async function loadComuni(): Promise<Comune[]> {
  if (comuni) return comuni;
  const { COMUNI_RAW } = await import("./comuni.data");
  comuni = COMUNI_RAW.split(";").map((row) => {
    const [name, province, code] = row.split("|");
    return { name, province, code };
  });
  return comuni;
}

const fold = (s: string) =>
  s
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .replace(/[^a-z]/g, "");

/** Comuni il cui nome è il testo scritto, poi quelli che iniziano con lui (i più corti
 * prima), poi quelli che lo contengono. */
export function searchComuni(list: Comune[], query: string, limit = 8): Comune[] {
  const q = fold(query);
  if (q.length < 2) return [];
  const scored: [number, number, Comune][] = [];
  for (const c of list) {
    const n = fold(c.name);
    const rank = n === q ? 0 : n.startsWith(q) ? 1 : n.includes(q) ? 2 : -1;
    if (rank >= 0) scored.push([rank, n.length, c]);
  }
  scored.sort((a, b) => a[0] - b[0] || a[1] - b[1] || a[2].name.localeCompare(b[2].name, "it"));
  return scored.slice(0, limit).map((s) => s[2]);
}
