// Troppi tentativi: il messaggio si annuncia una volta, il conto alla rovescia si vede soltanto.

import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import App from "../App";
import { api } from "../api/commands";

it("il conto alla rovescia scorre a schermo, ma il testo da leggere non cambia ogni secondo", async () => {
  vi.spyOn(api, "unlock").mockRejectedValueOnce({ code: "TOO_MANY_ATTEMPTS", message: "Troppi tentativi.", detail: "3" });
  const user = userEvent.setup();
  render(<App />);
  await user.type(await screen.findByLabelText("Password"), "sbagliata{Enter}");
  const alert = await screen.findByRole("alert");
  await waitFor(() => expect(alert.textContent).toBe("Troppi tentativi. Puoi riprovare tra 3 secondi."));
  const shown = () => screen.getByText(/Puoi riprovare tra \d secondi/, { selector: "[aria-hidden='true']" });
  expect(shown().textContent).toMatch(/tra 3 secondi/);
  await waitFor(() => expect(shown().textContent).toMatch(/tra 2 secondi/), { timeout: 2000 });
  expect(alert.textContent).toBe("Troppi tentativi. Puoi riprovare tra 3 secondi."); // nessun nuovo annuncio
  expect(alert.contains(shown())).toBe(false);
  await waitFor(() => expect(screen.getByRole<HTMLButtonElement>("button", { name: "Apri l'archivio" }).disabled).toBe(false), { timeout: 4000 });
  expect(alert.textContent).toBe("");
});
