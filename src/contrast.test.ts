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
  return Object.fromEntries([...body.matchAll(/(--[\w-]+):\s*(#[0-9A-Fa-f]{6}\b|rgba\([^)]*\))/g)].map((m) => [m[1], m[2]]));
}

/** Colore `#rrggbb` o `rgba(...)` steso su `base` (opaco). */
function over(color: string, base: string): string {
  const m = color.match(/rgba\(([\d.]+),\s*([\d.]+),\s*([\d.]+),\s*([\d.]+)\)/);
  if (!m) return color;
  const a = Number(m[4]);
  const mix = [1, 2, 3].map((i, k) => Math.round(Number(m[i]) * a + parseInt(base.slice(1 + 2 * k, 3 + 2 * k), 16) * (1 - a)));
  return `#${mix.map((x) => x.toString(16).padStart(2, "0")).join("")}`;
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

it.each([
  ["scuro", ":root"],
  ["chiaro", ':root[data-theme="light"]'],
])("tema %s: testo di stati ed etichette >= 4.5:1 sul suo velo, su sfondo, superfici e hover", (_name, selector) => {
  const t = { ...tokens(":root"), ...tokens(selector) };
  const pairs = Object.keys(t).filter((k) => /^--(status|tag)-[\w-]+-text$/.test(k));
  expect(pairs.length).toBeGreaterThan(10);
  for (const text of pairs) {
    const velo = t[text.replace(/-text$/, "-bg")];
    if (!velo) continue;
    for (const base of ["--bg-app", "--bg-surface", "--bg-surface-hover"]) {
      expect(contrast(t[text], over(velo, t[base])), `${text} su ${base}`).toBeGreaterThanOrEqual(4.5);
    }
  }
});

it("la pagina del telefono usa gli stessi colori dell'app, nei due temi", () => {
  const page = fs.readFileSync("src-tauri/src/phone/page.html", "utf8");
  const dark = page.indexOf("@media (prefers-color-scheme: dark)");
  const vars = (from: number) => {
    const start = page.indexOf(":root {", from);
    const body = page.slice(start, page.indexOf("}", start));
    return Object.fromEntries([...body.matchAll(/(--[\w-]+):\s*(#[0-9A-Fa-f]{6})\b/g)].map((m) => [m[1], m[2].toUpperCase()]));
  };
  const same = { "--bg": "--bg-app", "--fg": "--text-primary", "--muted": "--text-secondary", "--accent": "--accent-primary", "--accent-solid": "--accent-solid", "--card": "--bg-surface", "--line": "--border-subtle", "--control": "--border-control", "--ok": "--status-safe-text", "--bad": "--status-danger-text" };
  for (const [phone, app] of [
    [vars(0), { ...tokens(":root"), ...tokens(':root[data-theme="light"]') }],
    [vars(dark), tokens(":root")],
  ] as const) {
    for (const [p, a] of Object.entries(same)) expect(phone[p], p).toBe(app[a].toUpperCase());
  }
});

it.each([
  ["scuro", ":root"],
  ["chiaro", ':root[data-theme="light"]'],
  ["negatoscopio", ".viewer"],
])("tema %s: testo sui pulsanti pieni >= 4.5:1, contorno del fuoco >= 3:1", (_name, selector) => {
  const t = { ...tokens(":root"), ...(selector === ".viewer" ? {} : tokens(selector)), ...(selector === ".viewer" ? tokens(".viewer") : {}) };
  expect(contrast(t["--on-accent"], t["--accent-solid"])).toBeGreaterThanOrEqual(4.5);
  const around = selector === ".viewer" ? ["--bg-surface", "--viewer-bg"] : ["--bg-app", "--bg-surface"];
  for (const bg of around) expect(contrast(t["--border-focus"], t[bg]), bg).toBeGreaterThanOrEqual(3);
});
