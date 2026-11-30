import { useEffect, useState } from "react";
import { api } from "./api/commands";
import type { FontScale, Preferences, Theme } from "./api/types";

const SCALE: Record<FontScale, string> = { normal: "1", large: "1.15" };
const CHANGED = "mednagement:preferences";

let current: Preferences | null = null;

/** Testo normale o grande: scala tutto (le misure sono in rem). */
export function applyFontScale(scale: FontScale) {
  document.documentElement.style.setProperty("--font-scale", SCALE[scale] ?? "1");
}

/** Sfondo scuro o chiaro: i colori stanno in `:root` e `:root[data-theme="light"]`. */
export function applyTheme(theme: Theme) {
  document.documentElement.dataset.theme = theme === "light" ? "light" : "dark";
}

/** Da chiamare dopo un salvataggio: aggiorna chi mostra le preferenze (es. il nome dello studio). */
export function preferencesChanged(p: Preferences) {
  current = p;
  window.dispatchEvent(new CustomEvent(CHANGED));
}

/** All'avvio: legge le preferenze salvate. Se non ci riesce restano testo normale e tema scuro. */
export async function applySavedPreferences() {
  try {
    const p = await api.getPreferences();
    applyFontScale(p.fontScale);
    applyTheme(p.theme);
    preferencesChanged(p);
  } catch {
    // preferenze non leggibili: valori di serie
  }
}

/** Nome dello studio dalle preferenze ("" se non impostato), aggiornato quando cambia. */
export function useStudioName(): string {
  const [name, setName] = useState(current?.studioName ?? "");
  useEffect(() => {
    const update = () => setName(current?.studioName ?? "");
    update();
    window.addEventListener(CHANGED, update);
    return () => window.removeEventListener(CHANGED, update);
  }, []);
  return name;
}
