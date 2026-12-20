// Bordi di campi e pulsanti: almeno 3:1 con tutto ciò che hanno accanto (WCAG 1.4.11), in ogni
// tema. Legge i valori da styles.css, così un ritocco dei colori non li fa scendere di nascosto.

import { expect, it } from "vitest";

// Vitest svuota gli import di CSS, anche `?raw`: il file si legge dal disco (qui senza i tipi di Node)
const fs = (await import(/* @vite-ignore */ "node:fs" as string)) as { readFileSync(p: string, enc: "utf8"): string };
const css = fs.readFileSync("src/styles.css", "utf8"); // dalla cartella del progetto, come `npm test`

/** Variabili del primo blocco che inizia esattamente con `selector {`. */
function tokens(selector: string): Record<string, string> {
  const start = css.indexOf(`${selector} {`);
  const body = css.slice(start, css.indexOf("}", start));
  return Object.fromEntries([...body.matchAll(/(--[\w-]+):\s*(#[0-9A-Fa-f]{6})\b/g)].map((m) => [m[1], m[2]]));
}

function luminance(hex: string): number {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
const contrast = (a: string, b: string) => {
  const [x, y] = [luminance(a), luminance(b)].sort((p, q) => q - p);
  return (x + 0.05) / (y + 0.05);
};

it.each([
  ["scuro", ":root"],
  ["chiaro", ':root[data-theme="light"]'],
  ["negatoscopio", ".viewer"],
])("tema %s: bordo dei comandi >= 3:1 con sfondi, superfici e campi", (_name, selector) => {
  const t = { ...tokens(":root"), ...tokens(selector) };
  for (const bg of ["--bg-app", "--bg-surface", "--bg-surface-hover", "--bg-input"].filter((k) => selector !== ".viewer" || k !== "--bg-app")) {
    expect(contrast(t["--border-control"], t[bg]), `${bg} ${t[bg]}`).toBeGreaterThanOrEqual(3);
  }
});
