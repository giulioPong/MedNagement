// Altri percorsi dello studio sull'interfaccia vera con l'API simulata (`src/api/mock.ts`):
// ripristino da una copia, cestino (ripristino, conflitto di codice fiscale, svuotamento) e
// stampa di scheda e moduli. Ogni test parte da una pagina nuova, quindi da dati simulati nuovi.

import { expect, test, type Page } from "@playwright/test";

const PASSWORD = "prova prova 123"; // password dell'archivio simulato (vedi src/api/mock.ts)

/** Risponde ai `window.prompt` (le finestre native simulate) con `replies`, in ordine. */
function prompts(page: Page, replies: string[]) {
  const unexpected: string[] = [];
  page.on("dialog", async (d) => {
    const next = d.type() === "prompt" ? replies.shift() : undefined;
    if (next === undefined) {
      unexpected.push(`${d.type()}: ${d.message()}`);
      await d.dismiss();
    } else {
      await d.accept(next);
    }
  });
  return unexpected;
}

async function unlock(page: Page) {
  await page.goto("/");
  await page.getByLabel("Password").fill(PASSWORD);
  await page.getByLabel("Password").press("Enter");
  // dopo lo sblocco si apre la pagina iniziale; la ricerca dei pazienti è in "Pazienti"
  await expect(page.getByRole("region", { name: "Archivio", exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Pazienti", exact: true }).click();
  await expect(page.getByRole("heading", { name: /\d+ pazienti/ })).toBeVisible();
}

test("ripristino da una copia dalla schermata della password", async ({ page }) => {
  const unexpected = prompts(page, ["E:\\MedNagement-backup"]);
  await page.goto("/");
  await page.getByRole("button", { name: "Ripristina da una copia" }).click();
  const dialog = page.getByRole("dialog", { name: "Ripristina da una copia" });

  await test.step("scelta della copia: senza password non si può controllare", async () => {
    await dialog.getByRole("button", { name: "Scegli la cartella…" }).click();
    await expect(dialog.getByText("E:\\MedNagement-backup")).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Controlla la copia" })).toBeDisabled();
  });

  await test.step("password sbagliata: errore chiaro, nulla cambia", async () => {
    await dialog.getByLabel("Password dell'archivio copiato").fill("password sbagliata");
    await dialog.getByRole("button", { name: "Controlla la copia" }).click();
    await expect(dialog.getByRole("alert")).toContainText("Password errata");
    await expect(dialog.getByRole("button", { name: "Controlla la copia" })).toBeVisible();
  });

  await test.step("controllo e sostituzione: l'archivio attuale resta da parte", async () => {
    await dialog.getByLabel("Password dell'archivio copiato").fill(PASSWORD);
    await dialog.getByRole("button", { name: "Controlla la copia" }).click();
    await expect(dialog.getByText("La copia si apre correttamente.")).toBeVisible();
    await expect(dialog.getByText(/verrà sostituito dalla copia/)).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Sostituisci l'archivio con la copia" })).toBeDisabled();
    await dialog.getByRole("checkbox", { name: /sostituisci l'archivio attuale/ }).check();
    await dialog.getByRole("button", { name: "Sostituisci l'archivio con la copia" }).click();
    await expect(dialog.getByText(/Archivio ripristinato\./)).toBeVisible();
    await expect(dialog.getByText(/archivio-sostituito-/)).toBeVisible();
  });

  await test.step("l'archivio ripristinato si apre con la sua password", async () => {
    await dialog.getByRole("button", { name: "Apri l'archivio ripristinato" }).click();
    await expect(page.getByRole("region", { name: "Archivio", exact: true })).toBeVisible();
  });

  expect(unexpected).toEqual([]);
});

test("cestino: ripristino, conflitto di codice fiscale e svuotamento", async ({ page }) => {
  const unexpected = prompts(page, []);
  await unlock(page);
  await page.getByRole("navigation", { name: "Sezioni" }).getByRole("button", { name: "Cestino" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Cestino" })).toBeVisible();
  const patients = page.getByRole("region", { name: "Schede di pazienti" });

  await test.step("ripristino di una scheda, che poi si apre", async () => {
    const gallo = patients.getByRole("listitem").filter({ hasText: "Gallo Paolo" });
    await gallo.getByRole("button", { name: "Ripristina" }).click();
    await expect(page.getByText(/Scheda di Gallo Paolo ripristinata/)).toBeVisible();
    await expect(patients.getByText("Gallo Paolo")).toHaveCount(0);
  });

  await test.step("codice fiscale già usato: si sceglie di ripristinare senza", async () => {
    const deLuca = patients.getByRole("listitem").filter({ hasText: "De Luca" });
    await deLuca.getByRole("button", { name: "Ripristina" }).click();
    const conflict = page.getByRole("alert");
    await expect(conflict).toBeVisible();
    await conflict.getByRole("button", { name: "Ripristina senza codice fiscale" }).click();
    await expect(page.getByText(/De Luca Maria Grazia ripristinata.*senza codice fiscale/)).toBeVisible();
  });

  await test.step("svuotamento: conferma esplicita e password", async () => {
    await page.getByRole("button", { name: "Svuota il cestino…" }).click();
    const purge = page.getByRole("dialog", { name: "Svuotare il cestino?" });
    const confirm = purge.getByRole("button", { name: "Elimina definitivamente" });
    await expect(confirm).toBeDisabled();
    await purge.getByLabel("Ho capito che l'eliminazione è definitiva").check();
    await purge.getByLabel("Password dell'archivio").fill("password sbagliata");
    await confirm.click();
    await expect(purge.getByRole("alert")).toContainText("password");
    await purge.getByLabel("Password dell'archivio").fill(PASSWORD);
    await confirm.click();
    await expect(purge).toBeHidden();
    await expect(page.getByText("Il cestino è vuoto.")).toBeVisible();
  });

  expect(unexpected).toEqual([]);
});

test("stampa di scheda, diario e moduli compilati", async ({ page }) => {
  const unexpected = prompts(page, []);
  // La finestra di stampa di Windows non esiste qui: si contano le richieste.
  await page.addInitScript(() => {
    const w = window as unknown as { printCalls: number };
    w.printCalls = 0;
    window.print = () => {
      w.printCalls += 1;
    };
  });
  const printCalls = () => page.evaluate(() => (window as unknown as { printCalls: number }).printCalls);
  const sheet = page.locator("#print-root");

  await unlock(page);
  await page.getByRole("combobox", { name: "Cerca un paziente" }).fill("Rossi Mario");
  await page.getByRole("option", { name: /Rossi Mario/ }).first().click();
  await expect(page.getByRole("heading", { level: 1, name: "Rossi Mario" })).toBeVisible();

  async function print(item: string, calls: number) {
    await page.getByRole("button", { name: "Stampa ▾" }).click();
    await page.getByRole("menuitem", { name: item }).click();
    await expect.poll(printCalls).toBe(calls);
  }

  await test.step("scheda del paziente, senza diario", async () => {
    await print("Scheda del paziente", 1);
    await expect(sheet).toContainText("Rossi Mario");
    await expect(sheet).toContainText("RSSMRA58C14H501X");
    await expect(sheet).not.toContainText("Preventivo impianto consegnato");
  });

  await test.step("scheda con il diario clinico", async () => {
    await print("Scheda con il diario clinico", 2);
    await expect(sheet).toContainText("Preventivo impianto consegnato");
  });

  await test.step("consenso informato compilato con i dati del paziente", async () => {
    await print("Consenso informato", 3);
    const form = sheet.getByLabel("Consenso informato");
    await expect(form).toContainText("Rossi");
    await expect(form).toContainText("RSSMRA58C14H501X");
    await expect(form).not.toContainText("{{");
  });

  await test.step("informativa privacy", async () => {
    await print("Informativa privacy", 4);
    const form = sheet.getByLabel("Informativa privacy");
    await expect(form).toContainText("Rossi");
    await expect(form).not.toContainText("{{");
  });

  // sullo schermo il foglio non si vede: solo sulla carta
  await expect(sheet).toBeHidden();
  expect(unexpected).toEqual([]);
});

test("il foglio della chiave di recupero stampa la chiave, su una pagina sola", async ({ page }) => {
  await page.addInitScript(() => {
    window.print = () => {};
  });
  await unlock(page);
  await page.getByRole("button", { name: "Impostazioni", exact: true }).click();
  await page.locator("#rk-password").fill(PASSWORD);
  await page.locator("#rk-password").press("Enter");
  await page.getByRole("button", { name: "Stampa il foglio" }).click();

  await page.emulateMedia({ media: "print" });
  // "in viewport" tiene conto anche di ciò che la finestra ritaglia
  for (const group of await page.locator(".recovery-key span").all()) await expect(group).toBeInViewport({ ratio: 1 });
  await expect(page.getByText(/trattalo come la password/)).toBeInViewport({ ratio: 1 });
  await expect(page.getByText("Stampa il foglio")).toBeHidden();
  const pdf = (await page.pdf({ format: "A4" })).toString("latin1");
  expect(pdf.match(/\/Type\s*\/Page\b/g)).toHaveLength(1);
});

test("un'immagine girata resta girata e si stampa così, su un foglio solo", async ({ page }) => {
  await page.addInitScript(() => {
    window.print = () => void (document.body.dataset.printed = "1");
  });
  await unlock(page);
  await page.getByRole("combobox", { name: "Cerca un paziente" }).fill("Rossi Mario");
  await page.getByRole("option", { name: /Rossi Mario/ }).first().click();
  await page.getByRole("tab", { name: /Documenti/ }).click();
  const open = () => page.getByRole("button", { name: "Apri Panoramica 2024.jpg" }).click();
  const viewer = page.getByRole("dialog", { name: /^Documento / });
  const image = viewer.locator(".image-stage img");

  await open();
  await expect(image).toBeVisible();
  await viewer.getByRole("button", { name: "Ruota a destra" }).click();
  await expect(image).toHaveCSS("transform", "matrix(0, 1, -1, 0, 0, 0)");
  await viewer.getByRole("button", { name: "Chiudi" }).click();
  await open();
  await expect(image).toHaveCSS("transform", "matrix(0, 1, -1, 0, 0, 0)");

  await viewer.getByRole("button", { name: "Stampa" }).click();
  await expect(page.locator("body")).toHaveAttribute("data-printed", "1");
  const sheet = page.locator(".print-document");
  await expect(sheet).toContainText("Rossi Mario");
  const { original, printed } = await page.evaluate(() => {
    const size = (q: string) => {
      const i = document.querySelector<HTMLImageElement>(q)!;
      return [i.naturalWidth, i.naturalHeight];
    };
    return { original: size(".image-stage img"), printed: size(".print-document img") };
  });
  expect(printed).toEqual([original[1], original[0]]);
  const pdf = (await page.pdf({ preferCSSPageSize: true })).toString("latin1");
  expect(pdf.match(/\/Type\s*\/Page\b/g)).toHaveLength(1);
});

test("nuova chiave principale: calcolo, foglio nuovo, barra, pausa e ripresa", async ({ page }) => {
  await page.goto("/");
  await page.getByLabel("Password", { exact: true }).fill(PASSWORD);
  await page.keyboard.press("Enter");
  await page.getByRole("button", { name: "Impostazioni" }).click();
  const block = page.getByRole("region", { name: "Password scoperta da altri" });
  await block.getByRole("button", { name: "Calcola quanto ci vuole" }).click();
  await expect(block.getByText(/Tempo stimato su questo computer/)).toBeVisible();
  await block.getByLabel("Password attuale").fill(PASSWORD);
  await block.getByLabel("Nuova password", { exact: true }).fill("tutta un'altra 456");
  await block.getByLabel("Ripeti la nuova password").fill("tutta un'altra 456");
  await block.getByRole("button", { name: "Prosegui" }).click();

  const sheet = page.getByRole("dialog", { name: "Chiave di recupero dell'archivio" });
  await expect(sheet).toBeVisible();
  await expect(block.getByRole("progressbar")).toHaveCount(0); // niente cambia prima della conferma
  await sheet.getByRole("checkbox").check();
  await sheet.getByRole("button", { name: "Attiva la chiave" }).click();

  await expect(sheet).toBeHidden();
  await expect(block.getByRole("progressbar")).toBeVisible();
  await expect(block.getByText(/Mancano circa/)).toBeVisible();
  await block.getByRole("button", { name: "Metti in pausa" }).click();
  await expect(block.getByText("In pausa.")).toBeVisible();
  // in pausa si può fare altro e tornare
  await page.getByRole("navigation", { name: "Sezioni", exact: true }).getByRole("button", { name: "Cestino" }).click();
  await page.getByRole("button", { name: "Impostazioni" }).click();
  await expect(block.getByText("In pausa.")).toBeVisible();
  await block.getByRole("button", { name: "Riprendi" }).click();
  await expect(block.getByText(/Ricifratura finita/)).toBeVisible({ timeout: 20_000 });
});
