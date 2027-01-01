// Creazione dell'archivio (con la chiave di recupero da mettere al sicuro) e recupero
// dell'accesso con la chiave. Con l'API simulata (`api/mock.ts`) avviata con `?nuovo`, cioè
// senza archivio: l'indirizzo va impostato prima che la simulazione venga caricata.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import App from "../App";
import { api } from "../api/commands";

vi.hoisted(() => window.history.replaceState({}, "", "/?nuovo"));

const RECOVERY_KEY = "ABCD-EFGH-JKMN-PQRS-TVWX-YZ01-2345-6789"; // chiave dell'archivio simulato
/** Archivio aperto: la pagina iniziale saluta secondo l'ora. */
const OPENED = { level: 1, name: /^Buon(giorno| pomeriggio|asera)\b/ };

describe("LockScreen", () => {
  it("crea l'archivio e non entra finché la chiave di recupero non è al sicuro", async () => {
    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole("heading", { name: "Crea l'archivio dello studio" });

    // password vuota o diversa: si resta qui. Una semplice si segnala ma si accetta
    await user.click(screen.getByRole("button", { name: "Crea l'archivio" }));
    expect(await screen.findByText("Scrivi una password.")).toBeTruthy();
    await user.type(screen.getByLabelText("Nuova password"), "corta");
    expect(screen.getByText("Debole")).toBeTruthy();
    await user.type(screen.getByLabelText("Ripeti la password"), "diversa");
    await user.click(screen.getByRole("button", { name: "Crea l'archivio" }));
    expect(await screen.findByText("Le due password non coincidono.")).toBeTruthy();
    expect(screen.queryByRole("dialog")).toBeNull();

    await user.clear(screen.getByLabelText("Nuova password"));
    await user.clear(screen.getByLabelText("Ripeti la password"));
    await user.type(screen.getByLabelText("Nuova password"), "1234");
    await user.type(screen.getByLabelText("Ripeti la password"), "1234");
    await user.click(screen.getByRole("button", { name: "Crea l'archivio" }));

    const dialog = await screen.findByRole("dialog", { name: "Chiave di recupero dell'archivio" }, { timeout: 3000 });
    expect(within(dialog).getByLabelText(`Chiave: ${RECOVERY_KEY.split("-").join(" ")}`)).toBeTruthy();
    const proceed = within(dialog).getByRole("button", { name: "Attiva la chiave" }) as HTMLButtonElement;
    expect(proceed.disabled).toBe(true);
    await user.keyboard("{Escape}"); // non si chiude con Esc
    expect(screen.getByRole("dialog")).toBe(dialog);

    await user.click(within(dialog).getByLabelText(/Ho stampato o trascritto la chiave/));
    expect(proceed.disabled).toBe(false);
    await user.click(proceed);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(await screen.findByRole("heading", OPENED, { timeout: 3000 })).toBeTruthy();
  });

  it("con la chiave di recupero si sceglie una nuova password e si entra", async () => {
    await api.lock(); // archivio creato dal test precedente, ora chiuso
    const user = userEvent.setup();
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Password dimenticata? Usa la chiave di recupero" }));
    await screen.findByRole("heading", { name: "Recupera l'accesso" });

    // chiave sbagliata: errore, si resta qui
    await user.type(screen.getByLabelText("Chiave di recupero"), RECOVERY_KEY.replace("ABCD", "ABCE"));
    await user.type(screen.getByLabelText("Nuova password"), "nuova password sicura");
    await user.type(screen.getByLabelText("Ripeti la password"), "nuova password sicura");
    await user.click(screen.getByRole("button", { name: "Imposta la nuova password e apri" }));
    expect(await screen.findByText(/Chiave di recupero errata/)).toBeTruthy();

    await user.clear(screen.getByLabelText("Chiave di recupero"));
    await user.type(screen.getByLabelText("Chiave di recupero"), RECOVERY_KEY);
    for (const label of ["Nuova password", "Ripeti la password"]) {
      const field = screen.getByLabelText(label);
      if (!(field as HTMLInputElement).value) await user.type(field, "nuova password sicura");
    }
    await user.click(screen.getByRole("button", { name: "Imposta la nuova password e apri" }));
    expect(await screen.findByRole("heading", OPENED, { timeout: 3000 })).toBeTruthy();
  });
});
