// "Dal telefono" con l'API simulata (`api/mock.ts`): il telefono finto si collega dopo
// 1,5 secondi e invia una foto dopo 4.

import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api/commands";
import { PhoneDialog } from "./PhoneDialog";

const PASSWORD = "prova prova 123";

beforeEach(() => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
});
afterEach(() => {
  vi.useRealTimers();
});

function renderDialog() {
  const onReceived = vi.fn();
  const onUpdated = vi.fn();
  const onClose = vi.fn();
  const r = render(
    <PhoneDialog patientId="p1" patientName="Rossi Mario" onReceived={onReceived} onUpdated={onUpdated} onClose={onClose} />,
  );
  const dialog = screen.getByRole("dialog", { name: "Dal telefono per Rossi Mario" });
  return { ...r, dialog, onReceived, onUpdated, onClose, user: userEvent.setup({ advanceTimers: vi.advanceTimersByTime }) };
}

describe("PhoneDialog", () => {
  it("mostra il codice, poi il telefono collegato e i file ricevuti; chiudendo si scollega", async () => {
    await api.unlock(PASSWORD).catch(() => {});
    const stop = vi.spyOn(api, "phoneStop");
    const { dialog, onReceived, onUpdated, onClose, user, unmount } = renderDialog();

    expect(await within(dialog).findByRole("img", { name: /Codice da inquadrare/ })).toBeTruthy();
    expect(within(dialog).getByText(/Il codice vale 2 minuti/)).toBeTruthy();
    expect(within(dialog).getByText("192.168.1.50:53817")).toBeTruthy();

    await act(() => vi.advanceTimersByTimeAsync(1600));
    expect(within(dialog).getByText("Telefono collegato")).toBeTruthy();
    expect(within(dialog).getByText(/si chiude da solo dopo 20 minuti senza invii/)).toBeTruthy();
    expect(onReceived).not.toHaveBeenCalled();

    await act(() => vi.advanceTimersByTimeAsync(2600));
    expect(within(dialog).getByText("Salvati nella scheda: 1 file.")).toBeTruthy();
    expect(onReceived).toHaveBeenCalledTimes(1);
    expect(onUpdated).not.toHaveBeenCalled();

    // una nota scritta sul telefono: la scheda si ricarica
    await act(() => vi.advanceTimersByTimeAsync(2100));
    expect(within(dialog).getByText("Salvati nella scheda: 1 file e 1 nota o modifica alla scheda.")).toBeTruthy();
    expect(onUpdated).toHaveBeenCalledTimes(1);
    expect(onReceived).toHaveBeenCalledTimes(1);

    await user.click(within(dialog).getByRole("button", { name: "Disconnetti" }));
    expect(onClose).toHaveBeenCalled();
    unmount();
    expect(stop).toHaveBeenCalledWith(expect.any(Number));
    expect((await api.phoneStatus()).active).toBe(false);
  });

  it("senza limite di tempo nelle impostazioni lo dice", async () => {
    await api.unlock(PASSWORD).catch(() => {});
    const prefs = await api.getPreferences();
    await api.setPreferences({ ...prefs, phoneIdleMinutes: 0 });
    try {
      const { dialog } = renderDialog();
      await within(dialog).findByRole("img", { name: /Codice da inquadrare/ });
      await act(() => vi.advanceTimersByTimeAsync(1600));
      const hint = within(dialog).getByText(/si chiude da solo/).textContent ?? "";
      expect(hint).not.toMatch(/minuti/);
      expect(hint).toMatch(/quando l'archivio si blocca/);
    } finally {
      await api.setPreferences(prefs);
    }
  });

  it("archivio bloccato: niente codice, si può riprovare", async () => {
    await api.lock();
    const { dialog } = renderDialog();
    expect((await within(dialog).findByRole("alert")).textContent).toMatch(/bloccato/i);
    expect(within(dialog).queryByRole("img")).toBeNull();
    expect(within(dialog).getByRole("button", { name: "Nuovo codice" })).toBeTruthy();
  });

  it("codice nuovo: la chiusura di quello vecchio non spegne il nuovo", async () => {
    await api.unlock(PASSWORD).catch(() => {});
    const { dialog, user } = renderDialog();
    await within(dialog).findByRole("img", { name: /Codice da inquadrare/ });
    const first = (await api.phoneStatus()).session;
    await api.phoneStop(first); // come "Disconnetti" da un'altra finestra
    await act(() => vi.advanceTimersByTimeAsync(10));
    await user.click(await within(dialog).findByRole("button", { name: "Nuovo codice" }));
    await within(dialog).findByRole("img", { name: /Codice da inquadrare/ });
    const second = await api.phoneStatus();
    expect(second.session).toBeGreaterThan(first);
    expect(second.active).toBe(true);
  });
});
