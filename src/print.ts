// Stampa: ogni stampa dichiara cosa stampa in `body[data-print]`, e le regole `@media print`
// di styles.css valgono solo per quella. Senza, le regole della stampa del foglio di emergenza
// (tutto invisibile tranne il foglio) rendevano bianche anche scheda e moduli.

export type PrintKind = "sheet" | "recovery" | "document";

/** Apre la finestra di stampa di Windows per `kind`. */
export function printPage(kind: PrintKind) {
  document.body.dataset.print = kind;
  window.print();
}
