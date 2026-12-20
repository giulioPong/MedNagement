// Lasciare il modulo del paziente mentre salva: si aspetta l'esito. Con l'API simulata.

import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import App from "./App";
import { api } from "./api/commands";

vi.setConfig({ testTimeout: 20_000 });

async function newPatientSaving(user: ReturnType<typeof userEvent.setup>) {
  await user.click(screen.getByRole("button", { name: "Pazienti" }));
  await user.click(await screen.findByRole("button", { name: "Nuovo paziente" }));
  await user.type(await screen.findByLabelText("Cognome"), "Neri");
  await user.type(screen.getByLabelText("Nome"), "Giulia");
  await user.type(screen.getByLabelText(/Data di nascita/), "03041985");
  let settle!: { ok: (id: string) => void; fail: (e: unknown) => void };
  vi.spyOn(api, "createPatient").mockImplementationOnce(() => new Promise((ok, fail) => (settle = { ok, fail })));
  await user.click(screen.getByRole("button", { name: "Crea la scheda" }));
  await user.click(screen.getByRole("button", { name: "Agenda" })); // si va via mentre salva
  return settle;
}

it("salvataggio non riuscito: si resta sul modulo e l'errore si vede", async () => {
  const user = userEvent.setup();
  render(<App />);
  await user.type(await screen.findByLabelText("Password"), "prova prova 123{Enter}");
  await screen.findByRole("heading", { level: 1, name: /^Buon(giorno| pomeriggio|asera)\b/ }, { timeout: 3000 });
  const settle = await newPatientSaving(user);
  expect(screen.getByLabelText("Cognome")).toBeTruthy(); // aspetta l'esito
  await act(async () => settle.fail({ code: "IO", message: "Disco pieno." }));
  expect(await screen.findByText("Disco pieno.")).toBeTruthy();
  expect(screen.getByLabelText("Cognome")).toBeTruthy();

  // riuscito: si arriva dove si era chiesto, senza essere riportati alla scheda
  vi.spyOn(window, "confirm").mockReturnValue(true); // "perdi le modifiche?" del modulo rimasto aperto
  const settle2 = await newPatientSaving(user);
  await act(async () => settle2.ok("nuovo"));
  await waitFor(() => expect(screen.queryByLabelText("Cognome")).toBeNull());
  expect(await screen.findByRole("heading", { level: 1, name: /Agenda/ })).toBeTruthy();
});
