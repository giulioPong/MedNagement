// "Riprova" quando i dati non arrivano: un errore passeggero non deve costringere a cambiare
// schermata. Con l'API simulata (`api/mock.ts`): il primo caricamento fallisce, il secondo no.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { api } from "./api/commands";
import { NO_FILTERS } from "./filters";
import { Home } from "./screens/Home";
import { PatientScreen } from "./screens/PatientScreen";
import { PhoneProvider } from "./session/PhoneContext";

beforeAll(async () => {
  await api.unlock("prova prova 123"); // password dell'archivio simulato
});

const outage = { code: "IO", message: "Disco non raggiungibile." };

function renderHome() {
  render(<Home query="" onQueryChange={() => {}} filters={NO_FILTERS} onFiltersChange={() => {}} onOpen={() => {}} onNew={() => {}} focusSignal={0} />);
  return userEvent.setup();
}

describe("Riprova", () => {
  it("elenco dei pazienti", async () => {
    const list = vi.spyOn(api, "listPatients").mockRejectedValueOnce(outage);
    const user = renderHome();
    expect(screen.getByRole("heading", { level: 1, name: "Cerca un paziente" })).toBeTruthy();
    const alert = await screen.findByText("Disco non raggiungibile.");
    expect(screen.queryByRole("heading", { name: /\d+ pazienti/ })).toBeNull();

    await user.click(within(alert.closest(".callout") as HTMLElement).getByRole("button", { name: "Riprova" }));
    expect(await screen.findByRole("heading", { name: /\d+ pazienti/ })).toBeTruthy();
    expect(screen.queryByText("Disco non raggiungibile.")).toBeNull();
    expect(list).toHaveBeenCalledTimes(2);
  });

  it("richiami: l'errore resta visibile, non sparisce la sezione", async () => {
    vi.spyOn(api, "listRecalls").mockRejectedValueOnce(outage);
    const user = renderHome();
    const alert = await screen.findByText("Richiami non disponibili: Disco non raggiungibile.");

    await user.click(within(alert.closest(".callout") as HTMLElement).getByRole("button", { name: "Riprova" }));
    await waitFor(() => expect(screen.queryByText(/Richiami non disponibili/)).toBeNull());
    const section = screen.getByRole("region", { name: /^Richiami: 1 scaduto/ });
    expect(within(section).getByText(/De Luca Maria Grazia/)).toBeTruthy(); // il richiamo scaduto
  });

  it("scheda del paziente", async () => {
    vi.spyOn(api, "getPatient").mockRejectedValueOnce(outage);
    const user = userEvent.setup();
    render(
      <PhoneProvider patientId="p1" screen="patient">
        <PatientScreen id="p1" onBack={() => {}} onEdit={() => {}} />
      </PhoneProvider>,
    );
    const alert = await screen.findByText("Disco non raggiungibile.");
    expect(screen.queryByRole("heading", { level: 1 })).toBeNull();

    await user.click(within(alert.closest(".callout") as HTMLElement).getByRole("button", { name: "Riprova" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Rossi Mario" })).toBeTruthy();
    expect(screen.getByRole("tab", { name: /^Documenti, \d+ documenti$/ })).toBeTruthy(); // non "Documenti6"
    expect(screen.queryByText("Disco non raggiungibile.")).toBeNull();
  });
});
