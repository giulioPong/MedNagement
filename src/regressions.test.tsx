// Test di regressione dei bug trovati nella revisione del frontend (Sprint 1), sull'app vera
// con l'API simulata di `api/mock.ts` (fuori da Tauri `api/client.ts` usa quella).
// Ogni test parte da un'app appena sbloccata; i dati simulati sono gli stessi di `npm run dev`.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import App from "./App";

const PASSWORD = "prova prova 123"; // password dell'archivio simulato (vedi api/mock.ts)

async function openArchive() {
  const user = userEvent.setup();
  render(<App />);
  await user.type(await screen.findByLabelText("Password"), `${PASSWORD}{Enter}`);
  // si apre sulle statistiche; la ricerca è in "Pazienti"
  await screen.findByRole("heading", { level: 1, name: /^Buon(giorno| pomeriggio|asera)\b/ }, { timeout: 3000 });
  await user.click(screen.getByRole("button", { name: "Pazienti" }));
  await screen.findByRole("combobox", { name: "Cerca un paziente" });
  return user;
}

async function openPatient(user: ReturnType<typeof userEvent.setup>, name: RegExp) {
  await user.click(await screen.findByRole("option", { name }));
  await screen.findByRole("tablist", { name: "Sezioni della scheda" });
}

/** Risposta alla domanda "modifiche non salvate" (fuori da Tauri è `window.confirm`). */
function answerDiscard(answer: boolean) {
  return vi.spyOn(window, "confirm").mockReturnValue(answer);
}

describe("regressioni dello Sprint 1", () => {
  it("Home: prima dei dati mostra il caricamento, mai l'archivio vuoto", async () => {
    const seen: string[] = [];
    const watch = new MutationObserver(() => {
      if (document.body.textContent?.includes("Non ci sono ancora schede")) seen.push("vuoto");
    });
    watch.observe(document.body, { subtree: true, childList: true, characterData: true });

    const user = userEvent.setup();
    render(<App />);
    await user.type(await screen.findByLabelText("Password"), `${PASSWORD}{Enter}`);
    await screen.findByRole("heading", { level: 1, name: /^Buon(giorno| pomeriggio|asera)\b/ }, { timeout: 3000 });
    await user.click(screen.getByRole("button", { name: "Pazienti" }));
    expect(await screen.findByText(/Caricamento dei pazienti/, {}, { timeout: 3000 })).toBeTruthy();
    expect(await screen.findByRole("heading", { name: /\d+ pazienti/ })).toBeTruthy();
    expect(screen.queryByText(/Caricamento dei pazienti/)).toBeNull();

    watch.disconnect();
    expect(seen).toEqual([]);
  });

  it("dopo lo sblocco si apre sulle statistiche, e il logo ci riporta", async () => {
    const user = await openArchive(); // passa già dalle statistiche alla ricerca
    expect(screen.queryByRole("heading", { level: 1, name: /^Buon(giorno| pomeriggio|asera)\b/ })).toBeNull();
    await user.click(screen.getByRole("button", { name: /^MedNagement/ }));
    expect(await screen.findByRole("heading", { level: 1, name: /^Buon(giorno| pomeriggio|asera)\b/ })).toBeTruthy();
    // nessuna voce "Statistiche" nella barra: la pagina iniziale si raggiunge dal logo
    const nav = screen.getByRole("navigation", { name: "Sezioni" });
    expect(within(nav).getAllByRole("button").map((b) => b.textContent)).toEqual(["Agenda", "Pazienti", "Cestino", "Impostazioni"]);
    expect(within(nav).queryByRole("button", { current: "page" })).toBeNull();
    expect(screen.getByRole("button", { name: /^MedNagement/ }).getAttribute("aria-current")).toBe("page");
  });

  it("Esc su un pulsante con una visita in bozza chiede prima di uscire dalla scheda", async () => {
    const user = await openArchive();
    await openPatient(user, /^Rossi Mario/);
    await user.click(screen.getByRole("tab", { name: /Diario clinico/ }));
    await user.click(await screen.findByRole("button", { name: "Registra una visita" }));
    await user.type(screen.getByLabelText(/Motivo/), "Otturazione 36");

    // "no": si resta sulla scheda e la bozza è ancora lì
    const confirm = answerDiscard(false);
    screen.getByRole("button", { name: "Aggiungi al diario" }).focus();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(confirm).toHaveBeenCalledTimes(1));
    expect(screen.getByRole("tablist", { name: "Sezioni della scheda" })).toBeTruthy();
    expect((screen.getByLabelText(/Motivo/) as HTMLInputElement).value).toBe("Otturazione 36");

    // "sì": si torna alla ricerca
    confirm.mockReturnValue(true);
    screen.getByRole("button", { name: "Aggiungi al diario" }).focus();
    await user.keyboard("{Escape}");
    await screen.findByRole("combobox", { name: "Cerca un paziente" });
    expect(screen.queryByRole("tablist", { name: "Sezioni della scheda" })).toBeNull();
  });

  it("Esc in una conferma aperta da un pannello chiude la conferma, non la scheda", async () => {
    const user = await openArchive();
    await openPatient(user, /^Rossi Mario/);
    await user.click(await screen.findByRole("button", { name: "Togli" }));
    expect(screen.getByRole("dialog", { name: "Togliere l'informativa firmata?" })).toBeTruthy();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(screen.getByRole("tablist", { name: "Sezioni della scheda" })).toBeTruthy();
  });

  it("senza bozze Esc torna alla ricerca senza domande", async () => {
    const user = await openArchive();
    await openPatient(user, /^Rossi Mario/);
    const confirm = answerDiscard(false);
    screen.getByRole("button", { name: "Modifica dati" }).focus();
    await user.keyboard("{Escape}");
    await screen.findByRole("combobox", { name: "Cerca un paziente" });
    expect(confirm).not.toHaveBeenCalled();
  });

  it("Esc nel menu Stampa chiude il menu e resta sulla scheda", async () => {
    const user = await openArchive();
    await openPatient(user, /^Rossi Mario/);
    const button = screen.getByRole("button", { name: "Stampa ▾" });
    await user.click(button);
    const menu = screen.getByRole("menu", { name: "Cosa stampare" });
    expect(document.activeElement).toBe(within(menu).getByRole("menuitem", { name: "Scheda del paziente" }));
    await user.keyboard("{ArrowDown}");
    expect(document.activeElement).toBe(within(menu).getByRole("menuitem", { name: "Scheda con il diario clinico" }));

    await user.keyboard("{Escape}");
    expect(screen.queryByRole("menu")).toBeNull();
    expect(document.activeElement).toBe(button);
    expect(screen.getByRole("tablist", { name: "Sezioni della scheda" })).toBeTruthy();
  });
});

describe("Impostazioni: modifiche non salvate", () => {
  it("nome dello studio cambiato: uscire dalle Impostazioni chiede prima", async () => {
    const user = await openArchive();
    await user.click(screen.getByRole("button", { name: "Impostazioni" }));
    const field = await screen.findByLabelText("Nome dello studio");
    await waitFor(() => expect((field as HTMLInputElement).disabled).toBe(false));
    await user.type(field, "Studio bis");

    const confirm = answerDiscard(false);
    await user.click(screen.getByRole("button", { name: "Pazienti" }));
    expect(confirm).toHaveBeenCalledTimes(1);
    expect((screen.getByLabelText("Nome dello studio") as HTMLInputElement).value).toBe("Studio bis");

    confirm.mockReturnValue(true);
    await user.click(screen.getByRole("button", { name: "Pazienti" }));
    await screen.findByRole("combobox", { name: "Cerca un paziente" });
  });

  it("modello di stampa cambiato e poi salvato: si esce senza domande", async () => {
    const user = await openArchive();
    await user.click(screen.getByRole("button", { name: "Impostazioni" }));
    const consent = await screen.findByLabelText("Consenso informato");
    await user.type(consent, " Firma del medico.");
    await user.click(screen.getByRole("button", { name: "Salva i modelli" }));
    await screen.findByText("Modelli salvati.");

    const confirm = answerDiscard(false);
    await user.click(screen.getByRole("button", { name: "Pazienti" }));
    await screen.findByRole("combobox", { name: "Cerca un paziente" });
    expect(confirm).not.toHaveBeenCalled();
  });
});

describe("tab Documenti e visualizzatore", () => {
  it("frecce scorrono, Esc chiude solo il visualizzatore, il secondo Esc torna alla ricerca", async () => {
    const user = await openArchive();
    await openPatient(user, /^Rossi Mario/);
    await user.click(screen.getByRole("tab", { name: /Documenti/ }));
    const open = await screen.findAllByRole("button", { name: /^Apri / });
    await user.click(open[0]);

    expect(await screen.findByText("1 di 6")).toBeTruthy();
    await user.keyboard("{ArrowRight}");
    expect(screen.getByText("2 di 6")).toBeTruthy();

    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByText("2 di 6")).toBeNull());
    expect(screen.getByRole("tablist", { name: "Sezioni della scheda" })).toBeTruthy();
    expect(screen.getByRole("tab", { name: /Documenti/ }).getAttribute("aria-selected")).toBe("true");

    await user.keyboard("{Escape}");
    await screen.findByRole("combobox", { name: "Cerca un paziente" });
  });

  it("categoria cambiata dal menu del documento: filtro e conteggi seguono", async () => {
    const user = await openArchive();
    await openPatient(user, /^Rossi Mario/);
    await user.click(screen.getByRole("tab", { name: /Documenti/ }));
    const filters = await screen.findByRole("group", { name: "Mostra la categoria" });
    expect(within(filters).getByRole("button", { name: /Tutti/, pressed: true }).textContent).toContain("6");
    expect(within(filters).queryByRole("button", { name: /Altro/ })).toBeNull();

    const [first] = screen.getAllByRole("button", { name: /^Categoria di / });
    await user.click(first);
    await user.click(screen.getByRole("menuitemradio", { name: "Altro" }));
    await waitFor(() => expect(within(filters).getByRole("button", { name: /Altro/, pressed: false })).toBeTruthy());
  });
});
