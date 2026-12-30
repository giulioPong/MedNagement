// Chiave di recupero: quella nuova vale solo dopo la conferma. Con l'API simulata.

import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import App from "../App";
import { api } from "../api/commands";

vi.setConfig({ testTimeout: 20_000 }); // più sblocchi per prova, ognuno con la sua attesa

const PASSWORD = "prova prova 123";
const DROPPED = /La chiave di recupero mostrata prima del blocco non era stata confermata/;

async function unlock(user: ReturnType<typeof userEvent.setup>) {
  await user.type(await screen.findByLabelText("Password"), `${PASSWORD}{Enter}`);
  await screen.findByRole("heading", { level: 1, name: /^Buon(giorno| pomeriggio|asera)\b/ }, { timeout: 3000 });
}

/** Dalle Impostazioni fino al foglio con la chiave nuova. */
async function newKey(user: ReturnType<typeof userEvent.setup>) {
  await user.click(screen.getByRole("button", { name: "Impostazioni" }));
  const section = (await screen.findAllByRole("button")).find((b) => b.textContent === "Sicurezza");
  if (section) await user.click(section);
  const generate = await screen.findByRole("button", { name: "Genera una nuova chiave" });
  await user.type(generate.closest("form")!.querySelector("input")!, PASSWORD);
  await user.click(generate);
  await screen.findByText("Chiave di recupero dell'archivio", {}, { timeout: 3000 });
}

const activate = () => screen.getByRole("button", { name: "Attiva la chiave", hidden: true });
const tick = (user: ReturnType<typeof userEvent.setup>) => user.click(screen.getByRole("checkbox", { name: /l'ho messa al sicuro/, hidden: true }));

it("bloccato con la chiave a schermo: sparisce, e dopo lo sblocco si sa che vale quella di prima", async () => {
  const user = userEvent.setup();
  render(<App />);
  await unlock(user);
  await newKey(user);
  const confirm = vi.spyOn(api, "confirmRecoveryKey");
  await act(() => api.lock());
  await screen.findByLabelText("Password");
  expect(screen.queryByText("Chiave di recupero dell'archivio")).toBeNull();
  await unlock(user);
  expect((await screen.findByText(DROPPED)).textContent).toMatch(/butta il foglio\. Vale ancora quella di prima/);
  expect(confirm).not.toHaveBeenCalled();
  await expect(api.confirmRecoveryKey()).rejects.toMatchObject({ code: "INVALID_STATE" });

  // una volta sola
  await act(() => api.lock());
  await unlock(user);
  expect(screen.queryAllByText(DROPPED)).toHaveLength(1);
});

it("conferma: se non riesce il foglio resta e si riprova, se riesce si chiude", async () => {
  const user = userEvent.setup();
  render(<App />);
  await unlock(user);
  await newKey(user);
  expect((activate() as HTMLButtonElement).disabled).toBe(true);
  await tick(user);
  const confirm = vi.spyOn(api, "confirmRecoveryKey").mockRejectedValueOnce({ code: "IO", message: "Disco pieno." });
  await user.click(activate());
  expect((await screen.findByText(/Chiave non attivata, vale ancora quella vecchia: Disco pieno\./)).getAttribute("role")).toBe("alert");
  await user.click(activate());
  await waitFor(() => expect(screen.queryByText("Chiave di recupero dell'archivio")).toBeNull());
  expect(confirm).toHaveBeenCalledTimes(2);
  // confermata: un blocco dopo non dice più niente
  await act(() => api.lock());
  await unlock(user);
  expect(screen.queryByText(DROPPED)).toBeNull();
});

it("dopo un ripristino si rilegge se l'archivio ha una chiave di recupero", async () => {
  const user = userEvent.setup();
  await api.lock();
  // all'avvio c'è una chiave; poi l'archivio viene sostituito da una copia che non ce l'ha
  render(<App />);
  await screen.findByRole("button", { name: /Password dimenticata/ });
  const status = vi.spyOn(api, "status").mockResolvedValue({ initialized: true, unlocked: false, hasRecovery: false });
  await user.type(screen.getByLabelText("Password"), "sbagliata sbagliata{Enter}");
  await waitFor(() => expect(screen.queryByRole("button", { name: /Password dimenticata/ })).toBeNull());
  status.mockRestore();
});
