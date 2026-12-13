// Percorso critico dello studio, dall'apertura dell'archivio a un documento cestinato e
// ripristinato, sull'interfaccia vera con l'API simulata (`src/api/mock.ts`).
//
// Fuori da Tauri le finestre native diventano `window.prompt` / `window.confirm`: qui le
// risposte si decidono passo per passo con `answer()`.

import { expect, test, type Dialog, type Page } from "@playwright/test";

const PASSWORD = "prova prova 123"; // password dell'archivio simulato (vedi src/api/mock.ts)

type DialogKind = ReturnType<Dialog["type"]>;

/**
 * Prossime risposte ai dialoghi del browser, in ordine. Un dialogo senza risposta prevista
 * viene chiuso e finisce in `unexpected`, che il test controlla alla fine.
 */
function dialogs(page: Page) {
  const queue: { kind: DialogKind; reply: boolean | string }[] = [];
  const seen: string[] = [];
  const unexpected: string[] = [];
  page.on("dialog", async (d) => {
    seen.push(d.message());
    const next = queue.shift();
    if (!next || next.kind !== d.type()) {
      unexpected.push(`${d.type()}: ${d.message()}`);
      await d.dismiss();
    } else if (next.reply === false) {
      await d.dismiss();
    } else {
      await d.accept(typeof next.reply === "string" ? next.reply : undefined);
    }
  });
  return {
    answer: (kind: DialogKind, reply: boolean | string) => queue.push({ kind, reply }),
    seen,
    unexpected,
  };
}

test("archivio, nuovo paziente, diario e documenti", async ({ page }) => {
  const box = dialogs(page);

  // Registra se l'archivio vuoto compare anche solo per un istante prima dei dati.
  await page.addInitScript(() => {
    const w = window as unknown as { sawEmpty: boolean };
    w.sawEmpty = false;
    new MutationObserver(() => {
      if (document.body?.textContent?.includes("Non ci sono ancora schede")) w.sawEmpty = true;
    }).observe(document, { subtree: true, childList: true, characterData: true });
  });

  await test.step("sblocco dell'archivio, senza lampi dello stato vuoto", async () => {
    await page.goto("/");
    await page.getByLabel("Password").fill(PASSWORD);
    await page.getByLabel("Password").press("Enter");
    // pagina iniziale: saluto, numeri dell'archivio e richiami; la ricerca è in "Pazienti"
    await expect(page.getByRole("heading", { level: 1, name: /^Buon(giorno| pomeriggio|asera)\b/ })).toBeVisible();
    await expect(page.getByRole("region", { name: "Archivio", exact: true })).toBeVisible();
    await page.getByRole("button", { name: "Pazienti", exact: true }).click();
    await expect(page.getByRole("heading", { name: /\d+ pazienti/ })).toBeVisible();
    await expect(page.getByText(/Caricamento dei pazienti/)).toHaveCount(0);
    expect(await page.evaluate(() => (window as unknown as { sawEmpty: boolean }).sawEmpty)).toBe(false);
  });

  await test.step("nuovo paziente: si apre la sua scheda", async () => {
    await page.getByRole("button", { name: "Nuovo paziente" }).click();
    await page.getByLabel("Cognome").fill("Verdi");
    await page.getByLabel("Nome", { exact: true }).fill("Anna");
    await page.getByLabel(/Data di nascita/).fill("12/05/1980");
    await page.getByRole("button", { name: "Crea la scheda" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Verdi Anna" })).toBeVisible();
    await expect(page.getByRole("tablist", { name: "Sezioni della scheda" })).toBeVisible();
  });

  await test.step("diario clinico: Esc con una bozza chiede prima di uscire", async () => {
    await page.getByRole("tab", { name: /Diario clinico/ }).click();
    await page.getByRole("button", { name: "Registra una visita" }).click();
    await page.getByLabel(/Motivo/).fill("Prima visita");

    box.answer("confirm", false); // "Continua a modificare"
    await page.getByRole("button", { name: "Aggiungi al diario" }).focus();
    await page.keyboard.press("Escape");
    await expect.poll(() => box.seen.length).toBe(1);
    expect(box.seen[0]).toMatch(/modifiche non ancora salvate/);
    await expect(page.getByLabel(/Motivo/)).toHaveValue("Prima visita");
    await expect(page.getByRole("tablist", { name: "Sezioni della scheda" })).toBeVisible();

    await page.getByRole("button", { name: "Aggiungi al diario" }).click();
    await expect(page.getByText("Prima visita", { exact: true })).toBeVisible();
    await expect(page.getByRole("button", { name: "Registra una visita" })).toBeVisible();
  });

  await test.step("documento: caricamento, visualizzatore, cestino e Annulla", async () => {
    await page.getByRole("tab", { name: /Documenti/ }).click();
    box.answer("prompt", "C:\\Radiografie\\panoramica.jpg"); // finestra "scegli i file" simulata
    await page.getByRole("button", { name: "Aggiungi documenti" }).click();
    const upload = page.getByRole("dialog");
    await upload.getByRole("button", { name: /^Aggiungi/ }).click();
    await expect(upload).toBeHidden();

    await page.getByRole("button", { name: "Apri panoramica.jpg" }).click();
    const viewer = page.getByRole("dialog", { name: "Documento panoramica.jpg" });
    await expect(viewer.getByRole("img", { name: "panoramica.jpg" })).toBeVisible();
    await page.keyboard.press("Escape"); // chiude solo il visualizzatore, non la scheda
    await expect(viewer).toBeHidden();
    await expect(page.getByRole("tab", { name: /Documenti/ })).toHaveAttribute("aria-selected", "true");

    await page.getByRole("button", { name: "Sposta nel cestino panoramica.jpg" }).click();
    await expect(page.getByRole("button", { name: "Apri panoramica.jpg" })).toBeHidden();
    await page.getByRole("status").getByRole("button", { name: "Annulla" }).click();
    await expect(page.getByRole("button", { name: "Apri panoramica.jpg" })).toBeVisible();
  });

  expect(box.unexpected).toEqual([]);
});
