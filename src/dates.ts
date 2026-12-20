// Date scritte a mano in formato italiano. Verso Rust si usa sempre ISO 8601 (AAAA-MM-GG).

export type DateCheck = { ok: true; iso: string } | { ok: false; error: string };

export const MIN_YEAR = 1900;

function pad(n: number): string {
  return String(n).padStart(2, "0");
}

export function todayIso(now = new Date()): string {
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
}

function daysInMonth(year: number, month: number): number {
  return new Date(year, month, 0).getDate(); // giorno 0 del mese dopo = ultimo di questo
}

/**
 * `12/05/1980`, `12-05-1980`, `12.05.1980`, `12051980`, anche con giorno e mese di una cifra
 * (`1/5/1980`). Controlla il calendario vero (niente 31/02 né 29/02 di anni non bisestili),
 * l'anno minimo e, se `allowFuture` è falso, che la data non sia dopo oggi.
 */
export function parseItalianDate(text: string, opts: { allowFuture?: boolean; now?: Date } = {}): DateCheck {
  const t = text.trim();
  const bad: DateCheck = { ok: false, error: "Data non valida (usa gg/mm/aaaa)." };
  let m = /^(\d{1,2})[/.-](\d{1,2})[/.-](\d{4})$/.exec(t);
  if (!m) {
    const compact = /^(\d{2})(\d{2})(\d{4})$/.exec(t);
    if (!compact) return bad;
    m = compact;
  }
  const [d, mo, y] = [Number(m[1]), Number(m[2]), Number(m[3])];
  if (mo < 1 || mo > 12 || d < 1 || d > daysInMonth(y, mo)) return bad;
  if (y < MIN_YEAR) return { ok: false, error: `L'anno deve essere dal ${MIN_YEAR} in poi.` };
  const iso = `${y}-${pad(mo)}-${pad(d)}`;
  if (!opts.allowFuture && iso > todayIso(opts.now)) return { ok: false, error: "La data non può essere nel futuro." };
  return { ok: true, iso };
}

/** `1980-05-12` → `12/05/1980` (stringa vuota se non è una data ISO). */
export function isoToItalian(iso: string | null | undefined): string {
  const m = /^(\d{4})-(\d{2})-(\d{2})/.exec(iso ?? "");
  return m ? `${m[3]}/${m[2]}/${m[1]}` : "";
}

/**
 * Inserisce da solo la `/` dopo giorno e mese mentre si scrivono cifre. Agisce solo quando
 * il testo si allunga: cancellando con Backspace la barra si toglie normalmente.
 */
export function autoSlash(previous: string, next: string): string {
  if (next.length <= previous.length) return next;
  if (/^\d{2}$/.test(next) || /^\d{2}\/\d{2}$/.test(next)) return `${next}/`;
  return next;
}
