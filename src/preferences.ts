import { api } from "./api/commands";
import type { FontScale } from "./api/types";

const SCALE: Record<FontScale, string> = { normal: "1", large: "1.15" };

/** Testo normale o grande: scala tutto (le misure sono in rem). */
export function applyFontScale(scale: FontScale) {
  document.documentElement.style.setProperty("--font-scale", SCALE[scale] ?? "1");
}

/** All'avvio: legge le preferenze salvate. Se non ci riesce resta il testo normale. */
export async function applySavedPreferences() {
  try {
    applyFontScale((await api.getPreferences()).fontScale);
  } catch {
    // preferenze non leggibili: valori di serie
  }
}
