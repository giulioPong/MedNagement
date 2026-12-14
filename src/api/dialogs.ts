// Finestre native per scegliere file e cartelle. Restituiscono PERCORSI, mai contenuti:
// i file li legge Rust (capabilities: `dialog:allow-open`, `dialog:allow-save` e, per la
// domanda sulle modifiche non salvate, `dialog:allow-ask`).
// Nel browser di sviluppo (`npm run dev` senza Tauri) e nella demo chiedono un percorso finto con
// prompt; dove prompt non c'è (alcuni browser integrati lo rifiutano) usano quello proposto.

import { isTauri } from "@tauri-apps/api/core";

async function dialog() {
  return isTauri() ? await import("@tauri-apps/plugin-dialog") : null;
}

/**
 * Solo simulazione: chiede un percorso con prompt. Se il browser non lo permette (lancia un
 * errore invece di mostrare la finestra) si prende il valore proposto, così la demo non si
 * blocca. `null` se l'utente annulla.
 */
function simulatedPrompt(message: string, proposed: string): string | null {
  try {
    return window.prompt(`[simulazione] ${message}`, proposed);
  } catch {
    return proposed;
  }
}

/** Solo simulazione: come `simulatedPrompt`, per una domanda sì/no (di serie sì). */
function simulatedConfirm(message: string): boolean {
  try {
    return window.confirm(`[simulazione] ${message}`);
  } catch {
    return true;
  }
}

/**
 * Dove salvare un file, proponendo la cartella Download: quasi mai sincronizzata con il cloud,
 * a differenza di Desktop e Documenti (spesso dentro OneDrive). `null` se l'utente annulla.
 */
export async function pickSavePath(defaultName: string, ext: string, label: string): Promise<string | null> {
  const d = await dialog();
  if (!d) return simulatedPrompt(`Salva ${label} come`, `C:\\Users\\Studio\\Downloads\\${defaultName}`) || null;
  let defaultPath = defaultName;
  try {
    const { downloadDir, join } = await import("@tauri-apps/api/path");
    defaultPath = await join(await downloadDir(), defaultName);
  } catch {
    // cartella Download non trovata: decide la finestra di Windows
  }
  return d.save({ title: `Salva ${label}`, defaultPath, filters: ext ? [{ name: label, extensions: [ext] }] : undefined });
}

/** Finestra di Windows: uscire perdendo le modifiche non salvate? `true` = sì, si esce. */
export async function askDiscardChanges(): Promise<boolean> {
  const message = "Ci sono modifiche non ancora salvate. Se esci adesso andranno perse.";
  const d = await dialog();
  if (!d) return simulatedConfirm(message);
  return d.ask(message, {
    title: "Modifiche non salvate",
    kind: "warning",
    okLabel: "Esci senza salvare",
    cancelLabel: "Continua a modificare",
  });
}

/** File da caricare (più di uno). Lista vuota se l'utente annulla. */
export async function pickFiles(): Promise<string[]> {
  const d = await dialog();
  if (!d) {
    const p = simulatedPrompt("Percorsi dei file, separati da ;", "C:\\Radiografie\\panoramica.jpg");
    return p ? p.split(";").map((s) => s.trim()).filter(Boolean) : [];
  }
  const r = await d.open({ title: "Scegli i documenti da aggiungere", multiple: true, directory: false });
  return r === null ? [] : Array.isArray(r) ? r : [r];
}

/** Un file ZIP. `null` se l'utente annulla. */
export async function pickZipFile(title: string): Promise<string | null> {
  const d = await dialog();
  if (!d) return simulatedPrompt(title, "E:\\MedNagement-archivio.zip") || null;
  const r = await d.open({ title, multiple: false, directory: false, filters: [{ name: "Archivio ZIP", extensions: ["zip"] }] });
  return typeof r === "string" ? r : null;
}

/** Una cartella. `null` se l'utente annulla. */
export async function pickFolder(title: string): Promise<string | null> {
  const d = await dialog();
  if (!d) return simulatedPrompt(title, "C:\\Archivio vecchio") || null;
  const r = await d.open({ title, directory: true, multiple: false });
  return typeof r === "string" ? r : null;
}
