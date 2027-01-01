// Quanto è robusta una password nuova, mentre la si scrive. È solo un consiglio: la scelta è di chi
// la imposta, e nessuna password viene rifiutata per questo.

/** Password comuni e parole legate allo studio: sono tra le prime che si provano. */
const COMMON = [
  "password", "passw", "parola", "segreta", "segreto", "chiave", "admin", "administrator", "amministratore",
  "amministrazione", "utente", "user", "login", "accesso", "welcome", "letmein", "changeme", "default", "test",
  "prova", "computer", "windows", "iloveyou", "football", "dragon", "princess", "benvenuto", "benvenuti", "ciao",
  "buongiorno", "amore", "tiamo", "forza", "calcio", "juventus", "inter", "milan", "italia", "roma", "milano",
  "napoli", "torino", "mednagement", "gestionale", "archivio", "studio", "dentista", "dentisti", "dentale",
  "dentistico", "odontoiatra", "odontoiatrico", "ambulatorio", "clinica", "medico", "dottore", "dottoressa",
  "paziente", "pazienti", "segreteria", "qwerty", "qwertyuiop", "asdfgh", "asdfghjkl", "zxcvbn", "zxcvbnm",
];
/** Parole comuni di fila oltre le quali è una frase. */
const MAX_COMMON_WORDS = 2;
const KEYBOARD_ROWS = ["1234567890", "qwertyuiop", "asdfghjkl", "zxcvbnm"];
const LEET: Record<string, string> = { "0": "o", "1": "i", "!": "i", "3": "e", "4": "a", "@": "a", "5": "s", $: "s", "7": "t" };
const isLetter = (c: string) => /\p{L}/u.test(c);

function follows(a: string, b: string): boolean {
  return (
    (/[a-z0-9]/.test(a) && /[a-z0-9]/.test(b) && a.charCodeAt(0) + 1 === b.charCodeAt(0)) ||
    KEYBOARD_ROWS.some((row) => row.includes(a + b))
  );
}

/** Pochi caratteri diversi, un pezzo corto ripetuto, o quasi tutta in sequenza. */
function repetitive(chars: string[]): boolean {
  const n = chars.length;
  if (new Set(chars).size < 5) return true;
  for (let unit = 1; unit < 10 && unit * 2 <= n; unit++) {
    if (chars.every((c, i) => i < unit || c === chars[i - unit])) return true;
  }
  const steps = chars.slice(1).filter((c, i) => follows(chars[i], c) || follows(c, chars[i])).length;
  return steps * 10 >= (n - 1) * 6;
}

/** Tolti cifre e simboli attorno ("p@ssw0rd2026" → "password"), restano solo una o due parole comuni? */
function onlyCommonWords(chars: string[]): boolean {
  const start = chars.findIndex(isLetter);
  if (start < 0) return false;
  const end = chars.length - [...chars].reverse().findIndex(isLetter);
  const core = chars.slice(start, end).map((c) => LEET[c] ?? c).filter(isLetter).join("");
  const split = (rest: string, words: number): boolean =>
    rest === "" || (words > 0 && COMMON.some((w) => rest.startsWith(w) && split(rest.slice(w.length), words - 1)));
  return split(core, MAX_COMMON_WORDS);
}

export interface PasswordCheck {
  label: string;
  ok: boolean;
}
export interface PasswordStrength {
  /** 0 = campo vuoto; da 1 a 4 = tacche della barra. */
  level: 0 | 1 | 2 | 3 | 4;
  label: string;
  checks: PasswordCheck[];
}

const LABELS = ["", "Debole", "Discreta", "Buona", "Ottima"];

export function passwordStrength(password: string): PasswordStrength {
  const chars = [...password.toLowerCase()];
  const n = chars.length;
  const essential = [
    { label: "Almeno 10 caratteri", ok: n >= 10 },
    { label: "Niente sequenze o ripetizioni (12345, qwerty, aaaa)", ok: n > 0 && !repetitive(chars) },
    { label: "Non solo parole comuni o dello studio, anche con un numero in fondo", ok: n > 0 && !onlyCommonWords(chars) },
    { label: "Non solo cifre, come una data o un telefono", ok: chars.some(isLetter) },
  ];
  const extra = [
    { label: "Almeno 16 caratteri: una frase è più facile da ricordare", ok: n >= 16 },
    { label: "Lettere insieme a spazi, numeri o simboli", ok: chars.some(isLetter) && chars.some((c) => !isLetter(c)) },
  ];
  const level = n === 0 ? 0 : essential.some((c) => !c.ok) ? 1 : ((2 + extra.filter((c) => c.ok).length) as 2 | 3 | 4);
  return { level, label: LABELS[level], checks: [...essential, ...extra] };
}
