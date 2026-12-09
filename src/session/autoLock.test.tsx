// Blocco automatico per inattività. Il timer vive in Rust: allo scadere blocca l'archivio ed
// emette `vault-locked`. Nell'API simulata `lock_vault` fa esattamente questo, quindi chiamarlo
// direttamente (senza passare dal pulsante "Blocca archivio" e dalla sua domanda) è il timer
// che scade. Il blocco non deve chiedere nulla, nemmeno con una bozza aperta.

import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import App from "../App";
import { api } from "../api/commands";

const PASSWORD = "prova prova 123"; // password dell'archivio simulato

async function openArchive() {
  const user = userEvent.setup();
  render(<App />);
  await user.type(await screen.findByLabelText("Password"), `${PASSWORD}{Enter}`);
  await screen.findByRole("combobox", { name: "Cerca un paziente" }, { timeout: 3000 });
  return user;
}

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
    await screen.findByRole("combobox", { name: "Cerca un paziente" }, { timeout: 3000 });
    await user.click(screen.getByRole("button", { name: "Blocca archivio" }));
    await screen.findByLabelText("Password");
    expect(confirm).not.toHaveBeenCalled();
  });

  it("l'attività rinnova il timer di Rust, al più una volta al minuto", async () => {
    const user = await openArchive();
    const keepAlive = vi.spyOn(api, "keepAlive");
    await user.pointer({ coords: { x: 10, y: 10 } });
    await user.keyboard("{Shift}");
    await user.pointer({ coords: { x: 40, y: 40 } });
    await waitFor(() => expect(keepAlive).toHaveBeenCalledTimes(1));
  });
});
