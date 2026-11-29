// Chiave di recupero scritta a mano: 32 lettere e cifre a gruppi di 4 (`XXXX-XXXX-…`).
// La lettura vera (alfabeto Crockford, O→0, I/L→1) la fa Rust: qui solo la formattazione.

export const RECOVERY_KEY_CHARS = 32;

/** Maiuscole, solo lettere e cifre, trattino ogni 4, al massimo 32 caratteri. */
export function formatRecoveryInput(text: string): string {
  const clean = text
    .toUpperCase()
    .replace(/[^0-9A-Z]/g, "")
    .slice(0, RECOVERY_KEY_CHARS);
  return clean.replace(/(.{4})(?=.)/g, "$1-");
}

/** Quanti dei 32 caratteri sono stati scritti. */
export function recoveryInputLength(text: string): number {
  return text.replace(/[^0-9A-Za-z]/g, "").length;
}
