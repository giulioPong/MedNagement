// Finestre native per scegliere file e cartelle. Restituiscono PERCORSI, mai contenuti:
// i file li legge Rust (capabilities: solo `dialog:allow-open` e `dialog:allow-save`).
// Nel browser di sviluppo (`npm run dev` senza Tauri) chiedono un percorso finto con prompt.

import { isTauri } from "@tauri-apps/api/core";

async function dialog() {
  return isTauri() ? await import("@tauri-apps/plugin-dialog") : null;
}

/**
 * Dove salvare un file, proponendo la cartella Download: quasi mai sincronizzata con il cloud,
 * a differenza di Desktop e Documenti (spesso dentro OneDrive). `null` se l'utente annulla.
 */
export async function pickSavePath(defaultName: string, ext: string, label: string): Promise<string | null> {
  const d = await dialog();
  if (!d) return window.prompt(`[simulazione] Salva ${label} come`, `C:\\Users\\Studio\\Downloads\\${defaultName}`) || null;
  let defaultPath = defaultName;
  try {
    const { downloadDir, join } = await import("@tauri-apps/api/path");
    defaultPath = await join(await downloadDir(), defaultName);
  } catch {
    // cartella Download non trovata: decide la finestra di Windows
  }
  return d.save({ title: `Salva ${label}`, defaultPath, filters: ext ? [{ name: label, extensions: [ext] }] : undefined });
}

/** File da caricare (più di uno). Lista vuota se l'utente annulla. */
export async function pickFiles(): Promise<string[]> {
  const d = await dialog();
  if (!d) {
    const p = window.prompt("[simulazione] Percorsi dei file, separati da ;", "C:\\Radiografie\\panoramica.jpg");
    return p ? p.split(";").map((s) => s.trim()).filter(Boolean) : [];
  }
  const r = await d.open({ title: "Scegli i documenti da aggiungere", multiple: true, directory: false });
  return r === null ? [] : Array.isArray(r) ? r : [r];
}

/** Un file ZIP. `null` se l'utente annulla. */
export async function pickZipFile(title: string): Promise<string | null> {
  const d = await dialog();
  if (!d) return window.prompt(`[simulazione] ${title}`, "E:\\MedNagement-archivio.zip") || null;
  const r = await d.open({ title, multiple: false, directory: false, filters: [{ name: "Archivio ZIP", extensions: ["zip"] }] });
  return typeof r === "string" ? r : null;
}

/** Una cartella. `null` se l'utente annulla. */
export async function pickFolder(title: string): Promise<string | null> {
  const d = await dialog();
  if (!d) return window.prompt(`[simulazione] ${title}`, "C:\\Archivio vecchio") || null;
  const r = await d.open({ title, directory: true, multiple: false });
  return typeof r === "string" ? r : null;
}
