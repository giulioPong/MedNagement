// Blocco automatico per inattività. Il timer vive in Rust: allo scadere blocca l'archivio ed
// emette `vault-locked`. Nell'API simulata `lock_vault` fa esattamente questo, quindi chiamarlo
// direttamente (senza passare dal pulsante "Blocca archivio" e dalla sua domanda) è il timer
// che scade. Il blocco non deve chiedere nulla, nemmeno con una bozza aperta.

import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import App from "../App";
import { api } from "../api/commands";
import { mockEmit } from "../api/mock";

const PASSWORD = "prova prova 123"; // password dell'archivio simulato

/** Sblocca; con `toSearch` passa dalle statistiche (pagina iniziale) alla ricerca. */
async function openArchive(toSearch = true) {
  const user = userEvent.setup();
  render(<App />);
  await user.type(await screen.findByLabelText("Password"), `${PASSWORD}{Enter}`);
  await screen.findByRole("heading", { level: 1, name: /^Buon(giorno| pomeriggio|asera)\b/ }, { timeout: 3000 });
  if (toSearch) {
    await user.click(screen.getByRole("button", { name: "Pazienti" }));
    await screen.findByRole("combobox", { name: "Cerca un paziente" });
  }
  return user;
}

const LOST = /mentre c'erano modifiche non salvate/;

async function startDraft(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole("option", { name: /^Rossi Mario/ }));
  await user.click(await screen.findByRole("tab", { name: /Diario clinico/ }));
  await user.click(await screen.findByRole("button", { name: "Registra una visita" }));
  await user.type(screen.getByLabelText(/Motivo/), "Controllo 46");
}

async function unlock(user: ReturnType<typeof userEvent.setup>) {
  await user.type(await screen.findByLabelText("Password"), `${PASSWORD}{Enter}`);
  await screen.findByRole("heading", { level: 1, name: /^Buon(giorno| pomeriggio|asera)\b/ }, { timeout: 3000 });
}

describe("controllo del registro in sottofondo", () => {
  it("mostra l'avviso quando trova un problema, e lo toglie al blocco", async () => {
    await openArchive(false);
    expect(screen.queryByText(/non risulta integro/)).toBeNull();
    act(() => mockEmit("audit-warning", { auditOk: false, auditMessage: "manca la riga 412", auditRowId: 412 }));
    expect(await screen.findByText(/manca la riga 412/)).toBeTruthy();
    await api.lock();
    await screen.findByLabelText("Password");
    expect(screen.queryByText(/non risulta integro/)).toBeNull();
  });
});

describe("blocco automatico per inattività", () => {
  it("chiude tutto senza domande, anche con una visita in bozza", async () => {
    const confirm = vi.spyOn(window, "confirm").mockReturnValue(false); // "no, resta": non deve servire
    const user = await openArchive();
    await user.click(await screen.findByRole("option", { name: /^Rossi Mario/ }));
    await user.click(await screen.findByRole("tab", { name: /Diario clinico/ }));
    await user.click(await screen.findByRole("button", { name: "Registra una visita" }));
    await user.type(screen.getByLabelText(/Motivo/), "Controllo 46");

    await api.lock(); // il timer di Rust scade

    expect(await screen.findByLabelText("Password")).toBeTruthy();
    expect(screen.queryByRole("tablist", { name: "Sezioni della scheda" })).toBeNull();
    expect(screen.queryByDisplayValue("Controllo 46")).toBeNull();
    expect(confirm).not.toHaveBeenCalled();

    // la bozza non sopravvive allo sblocco successivo e non lascia domande in sospeso
    await user.type(screen.getByLabelText("Password"), `${PASSWORD}{Enter}`);
    await screen.findByRole("heading", { level: 1, name: /^Buon(giorno| pomeriggio|asera)\b/ }, { timeout: 3000 });
    await user.click(screen.getByRole("button", { name: "Blocca archivio" }));
    await screen.findByLabelText("Password");
    expect(confirm).not.toHaveBeenCalled();
  });

  it("con il telefono collegato basta il suo avviso: la scheda sparisce", async () => {
    const user = await openArchive();
    await user.click(await screen.findByRole("option", { name: /^Rossi Mario/ }));
    await screen.findByRole("tablist", { name: "Sezioni della scheda" });
    const status = { session: 1, active: false, paired: true, online: false, patientId: null, received: 0, updates: 0 };
    act(() => mockEmit("phone-status", { ...status, ended: "disconnected" }));
    expect(screen.queryByRole("tablist", { name: "Sezioni della scheda" })).toBeTruthy();
    act(() => mockEmit("phone-status", { ...status, ended: "locked" }));
    expect(await screen.findByLabelText("Password")).toBeTruthy();
    expect(screen.queryByRole("tablist", { name: "Sezioni della scheda" })).toBeNull();
  });

  it("dopo lo sblocco dice che una bozza è andata persa, una volta sola", async () => {
    const user = await openArchive();
    await startDraft(user);
    await act(() => api.lock());
    await unlock(user);
    expect((await screen.findAllByText(LOST)).length).toBe(1);
    await act(() => api.lock()); // di nuovo, ma senza bozze
    await unlock(user);
    expect(screen.queryAllByText(LOST).length).toBe(1); // solo quello di prima
  });

  it("chi blocca con il pulsante e accetta di perdere la bozza non riceve l'avviso", async () => {
    vi.spyOn(window, "confirm").mockReturnValue(true);
    const user = await openArchive();
    await startDraft(user);
    const lock = vi.spyOn(api, "lock");
    await user.click(screen.getByRole("button", { name: "Blocca archivio" }));
    await waitFor(() => expect(lock).toHaveBeenCalled());
    await act(async () => void (await lock.mock.results[0].value)); // Rust ha finito di chiudere
    await unlock(user);
    expect(screen.queryByText(LOST)).toBeNull();
  });

  it("nell'ultimo minuto avvisa con il conto alla rovescia, e un gesto qualsiasi lo toglie", async () => {
    const user = await openArchive();
    await startDraft(user);
    const keepAlive = vi.spyOn(api, "keepAlive");
    act(() => mockEmit("idle-warning", 58));
    const alert = await screen.findByText(/sta per bloccarsi per inattività/);
    expect(alert.parentElement!.textContent).toMatch(/Le modifiche non salvate andranno perse\. Muovi il mouse/);
    expect(screen.getByText("58 s")).toBeTruthy();
    expect(await screen.findByText("57 s", {}, { timeout: 2500 })).toBeTruthy();
    // il rinnovo dell'ultimo minuto non lo ferma: qui serve subito
    await user.keyboard("{Shift}");
    await waitFor(() => expect(screen.queryByText(/sta per bloccarsi/)).toBeNull());
    expect(keepAlive).toHaveBeenCalled();
  });

  it("l'avviso sparisce se c'è stata attività altrove, e con il blocco", async () => {
    await openArchive(false);
    act(() => mockEmit("idle-warning", 30));
    const alert = await screen.findByText(/sta per bloccarsi/);
    expect(alert.parentElement!.textContent).not.toMatch(/non salvate/);
    act(() => mockEmit("idle-warning", null)); // es. un file arrivato dal telefono
    expect(screen.queryByText(/sta per bloccarsi/)).toBeNull();
    act(() => mockEmit("idle-warning", 2));
    await act(() => api.lock());
    expect(await screen.findByLabelText("Password")).toBeTruthy();
    expect(screen.queryByText(/sta per bloccarsi/)).toBeNull();
  });

  it("un secondo segnale di blocco non cancella la password che si sta scrivendo", async () => {
    const user = await openArchive();
    await act(() => api.lock());
    const field = await screen.findByLabelText("Password");
    await user.type(field, "prova pro");
    // la conferma di Rust, o un comando partito prima che risponde LOCKED, arriva adesso
    await act(async () => mockEmit("vault-locked", null));
    expect((screen.getByLabelText("Password") as HTMLInputElement).value).toBe("prova pro");
    await user.type(screen.getByLabelText("Password"), "va 123{Enter}");
    await screen.findByRole("heading", { level: 1, name: /^Buon(giorno| pomeriggio|asera)\b/ }, { timeout: 3000 });
  });

  it("l'attività rinnova il timer di Rust, al più una volta al minuto", async () => {
    // nessun clic prima: anche quello è attività e userebbe il rinnovo del minuto
    const user = await openArchive(false);
    const keepAlive = vi.spyOn(api, "keepAlive");
    await user.pointer({ coords: { x: 10, y: 10 } });
    await user.keyboard("{Shift}");
    await user.pointer({ coords: { x: 40, y: 40 } });
    await waitFor(() => expect(keepAlive).toHaveBeenCalledTimes(1));
  });
});
