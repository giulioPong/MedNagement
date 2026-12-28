import { useEffect, useState } from "react";
import { api } from "./api/commands";
import type { FontScale, PatientTab, Preferences, Theme } from "./api/types";

const SCALE: Record<FontScale, string> = { normal: "1", large: "1.15" };
const CHANGED = "mednagement:preferences";

let current: Preferences | null = null;

/** Testo normale o grande: scala tutto (le misure sono in rem). */
export function applyFontScale(scale: FontScale) {
  document.documentElement.style.setProperty("--font-scale", SCALE[scale] ?? "1");
}

/** Sfondo scuro o chiaro: i colori stanno in `:root` e `:root[data-theme="light"]`. */
export function applyTheme(theme: Theme) {
  document.documentElement.dataset.theme = theme === "dark" ? "dark" : "light";
}

/** Animazioni attive o spente: con `:root[data-animations="off"]` il CSS le toglie tutte. */
export function applyAnimations(on: boolean) {
  document.documentElement.dataset.animations = on ? "on" : "off";
}

/** Barra in alto a scomparsa, o sempre visibile con `:root[data-topbar="fixed"]`. */
export function applyTopbar(autoHide: boolean) {
  document.documentElement.dataset.topbar = autoHide ? "auto" : "fixed";
}

/** Da chiamare dopo un salvataggio: aggiorna chi mostra le preferenze (es. il nome dello studio). */
export function preferencesChanged(p: Preferences) {
  current = p;
  window.dispatchEvent(new CustomEvent(CHANGED));
}

let pending: Promise<unknown> = Promise.resolve();

/**
 * Salva solo le preferenze indicate, sopra a quelle in vigore adesso: `set_preferences` le scrive
 * tutte insieme, e una copia letta prima annullerebbe le modifiche fatte altrove. Un salvataggio
 * alla volta, per lo stesso motivo. È l'unico punto dell'interfaccia che le scrive.
 */
export function updatePreferences(patch: Partial<Preferences>): Promise<Preferences> {
  const save = async () => {
    const p = await api.setPreferences({ ...(await api.getPreferences()), ...patch });
    preferencesChanged(p);
    return p;
  };
  const result = pending.then(save);
  pending = result.catch(() => {}); // un errore non ferma i salvataggi dopo
  return result;
}

/** All'avvio: legge le preferenze salvate. Se non ci riesce restano testo normale e tema chiaro. */
export async function applySavedPreferences() {
  try {
    const p = await api.getPreferences();
    applyFontScale(p.fontScale);
    applyTheme(p.theme);
    applyAnimations(p.animations);
    applyTopbar(p.autoHideBar);
    preferencesChanged(p);
  } catch {
    // preferenze non leggibili: valori di serie
  }
}

/** Tab della scheda del paziente da aprire (l'ultima consultata). */
export function savedPatientTab(): PatientTab {
  return current?.patientTab ?? "overview";
}

/** Ricorda la tab consultata (in `preferences.json`). Se non si salva, pazienza: è comodità. */
export async function savePatientTab(tab: PatientTab) {
  if (!current || current.patientTab === tab) return;
  current = { ...current, patientTab: tab };
  try {
    await updatePreferences({ patientTab: tab });
  } catch {
    // non essenziale
  }
}

/** Un valore preso dalle preferenze, aggiornato quando cambiano. */
function usePreference<T extends string | boolean>(read: (p: Preferences | null) => T): T {
  const [value, setValue] = useState(() => read(current));
  useEffect(() => {
    const update = () => setValue(read(current));
    update();
    window.addEventListener(CHANGED, update);
    return () => window.removeEventListener(CHANGED, update);
    // `read` è sempre la stessa funzione per ogni chiamante
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  return value;
}

/** Nome dello studio ("" se non impostato). */
export const useStudioName = () => usePreference((p) => p?.studioName ?? "");

/** Agenda in uso: se no, non se ne mostra traccia in nessuna schermata. */
export const useAgendaOn = () => usePreference((p) => p?.agenda ?? true);
