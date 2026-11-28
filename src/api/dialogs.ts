// Finestre native per scegliere file e cartelle. Restituiscono PERCORSI, mai contenuti:
// i file li legge Rust (capabilities: solo `dialog:allow-open` e `dialog:allow-save`).
// Nel browser di sviluppo (`npm run dev` senza Tauri) chiedono un percorso finto con prompt.

import { isTauri } from "@tauri-apps/api/core";

async function dialog() {
  return isTauri() ? await import("@tauri-apps/plugin-dialog") : null;
}

/** Dove salvare un file. `null` se l'utente annulla. */
export async function pickSavePath(defaultName: string, ext: string, label: string): Promise<string | null> {
  const d = await dialog();
  if (!d) return window.prompt(`[simulazione] Salva ${label} come`, `C:\\Esportazioni\\${defaultName}`) || null;
  return d.save({ title: `Salva ${label}`, defaultPath: defaultName, filters: [{ name: label, extensions: [ext] }] });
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

/** Una cartella. `null` se l'utente annulla. */
export async function pickFolder(title: string): Promise<string | null> {
  const d = await dialog();
  if (!d) return window.prompt(`[simulazione] ${title}`, "C:\\Archivio vecchio") || null;
  const r = await d.open({ title, directory: true, multiple: false });
  return typeof r === "string" ? r : null;
}
