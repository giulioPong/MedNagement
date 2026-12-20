// "Collega telefono" con l'API simulata (`api/mock.ts`): il telefono finto si collega dopo
// 1,5 secondi; con una scheda aperta invia una foto dopo 2,5 secondi e una nota dopo 4,5.

import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api/commands";
import { PhoneProvider, usePhone, usePhoneArrivals } from "../session/PhoneContext";
import { PhoneButton, PhoneDialog } from "./PhoneDialog";

const onFiles = vi.fn();
const onUpdates = vi.fn();

function Screen() {
  usePhoneArrivals("p1", onFiles, onUpdates);
  return null;
}
function Control() {
  const { dialogOpen } = usePhone();
  return (
    <>
      <PhoneButton />
      {dialogOpen && <PhoneDialog />}
    </>
  );
}
const tree = (patientId: string | null) => (
  <PhoneProvider patientId={patientId} screen="patient">
    <Control />
    <Screen />
  </PhoneProvider>
);

const user = () => userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));
const button = (name: string) => screen.getByRole("button", { name });

beforeEach(async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  onFiles.mockClear();
  onUpdates.mockClear();
  await api.unlock("prova prova 123").catch(() => {});
});
afterEach(async () => {
  await api.lock().catch(() => {}); // chiude anche il collegamento
  vi.useRealTimers();
});

describe("Collega telefono", () => {
  it("si collega una volta sola e segue le schede aperte; chiudere la finestra non scollega", async () => {
    const { rerender } = render(tree(null));
    await user().click(button("Collega telefono"));
    expect(await screen.findByRole("img", { name: /Codice da inquadrare/ })).toBeTruthy();
    expect(screen.getByText(/Il codice vale 2 minuti/)).toBeTruthy();
    expect(screen.getByText("192.168.1.50:53817")).toBeTruthy();

    await wait(1600);
    const dialog = screen.getByRole("dialog", { name: "Telefono connesso" });
    expect(within(dialog).getByText(/Apri la scheda di un paziente/)).toBeTruthy();
    await user().click(within(dialog).getByRole("button", { name: "Chiudi" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect((await api.phoneStatus()).active).toBe(true);

    // si apre una scheda: quello che arriva dal telefono la ricarica
    rerender(tree("p1"));
    await wait(2600);
    expect([onFiles.mock.calls.length, onUpdates.mock.calls.length]).toEqual([1, 0]);
    await wait(2100);
    expect([onFiles.mock.calls.length, onUpdates.mock.calls.length]).toEqual([1, 1]);
    const session = (await api.phoneStatus()).session;

    // un'altra scheda: stesso collegamento
    rerender(tree("p2"));
    await wait(10);
    expect((await api.phoneStatus()).session).toBe(session);
    await user().click(button("Telefono connesso"));
    expect(screen.getByText(/^De Luca Maria Grazia · 02\/11\/1972/)).toBeTruthy();
    expect(screen.getByText("Arrivati dal telefono: 1 file e 1 nota o modifica alla scheda.")).toBeTruthy();

    await user().click(button("Disconnetti"));
    expect(await screen.findByRole("button", { name: "Collega telefono" })).toBeTruthy();
    expect((await api.phoneStatus()).active).toBe(false);
  });

  it("chiudere prima che un telefono si colleghi annulla il codice", async () => {
    render(tree(null));
    await user().click(button("Collega telefono"));
    await screen.findByRole("img", { name: /Codice da inquadrare/ });
    await user().click(button("Annulla"));
    expect((await api.phoneStatus()).active).toBe(false);
  });

  it("cambiando scheda in fretta il telefono resta sull'ultima", async () => {
    const spy = vi.spyOn(api, "phonePatient");
    const { rerender } = render(tree("p1"));
    rerender(tree("p3"));
    rerender(tree("p2"));
    await wait(10);
    expect(spy.mock.calls.at(-1)).toEqual(["p2"]);
    spy.mockRestore();
  });

  it("archivio bloccato: niente codice, si può riprovare", async () => {
    await api.lock();
    render(tree(null));
    await user().click(button("Collega telefono"));
    expect((await screen.findByRole("alert")).textContent).toMatch(/bloccato/i);
    expect(screen.queryByRole("img")).toBeNull();
    expect(button("Nuovo codice")).toBeTruthy();
  });

  it("codice nuovo dopo la fine del precedente", async () => {
    render(tree(null));
    await user().click(button("Collega telefono"));
    await screen.findByRole("img", { name: /Codice da inquadrare/ });
    const first = (await api.phoneStatus()).session;
    await api.phoneStop(first);
    await wait(10);
    await user().click(button("Nuovo codice"));
    await screen.findByRole("img", { name: /Codice da inquadrare/ });
    const second = await api.phoneStatus();
    expect(second.session).toBeGreaterThan(first);
    expect(second.active).toBe(true);
  });
});
