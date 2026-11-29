import { api } from "./api/commands";
import type { FontScale, Theme } from "./api/types";

const SCALE: Record<FontScale, string> = { normal: "1", large: "1.15" };

/** Testo normale o grande: scala tutto (le misure sono in rem). */
export function applyFontScale(scale: FontScale) {
  document.documentElement.style.setProperty("--font-scale", SCALE[scale] ?? "1");
}

/** Sfondo scuro o chiaro: i colori stanno in `:root` e `:root[data-theme="light"]`. */
export function applyTheme(theme: Theme) {
  document.documentElement.dataset.theme = theme === "light" ? "light" : "dark";
}

/** All'avvio: legge le preferenze salvate. Se non ci riesce restano testo normale e tema scuro. */
export async function applySavedPreferences() {
  try {
    const p = await api.getPreferences();
    applyFontScale(p.fontScale);
    applyTheme(p.theme);
  } catch {
    // preferenze non leggibili: valori di serie
  }
}
