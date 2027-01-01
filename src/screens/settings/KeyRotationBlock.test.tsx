// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { KeyRotationStatus } from "../../api/types";
import { formatDuration } from "../../format";

const api = vi.hoisted(() => ({
  keyRotationStatus: vi.fn(),
  estimateKeyRotation: vi.fn(),
  prepareKeyRotation: vi.fn(),
  confirmKeyRotation: vi.fn(),
  pauseKeyRotation: vi.fn(),
  resumeKeyRotation: vi.fn(),
}));
const showRecoveryKey = vi.hoisted(() => vi.fn());
vi.mock("../../api/commands", () => ({ api }));
vi.mock("../../session/SessionContext", () => ({ useSession: () => ({ showRecoveryKey }) }));
import { KeyRotationBlock } from "./KeyRotationBlock";

const none: KeyRotationStatus = {
  state: "none", doneFiles: 0, totalFiles: 0, doneBytes: 0, totalBytes: 0, problems: 0, secondsLeft: null, error: null,
};
const running: KeyRotationStatus = { ...none, state: "running", doneFiles: 3, totalFiles: 10, doneBytes: 250, totalBytes: 1000, secondsLeft: 130 };
const flush = (ms = 0) => act(() => vi.advanceTimersByTimeAsync(ms));
const click = async (name: string) => {
  fireEvent.click(screen.getByRole("button", { name }));
  await flush();
};
const type = (label: string, value: string) => fireEvent.change(screen.getByLabelText(label), { target: { value } });

beforeEach(() => vi.useFakeTimers());
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.resetAllMocks();
});

describe("KeyRotationBlock", () => {
  it("calcola, chiede la nuova password e parte solo dopo la conferma del foglio", async () => {
    api.keyRotationStatus.mockResolvedValue(none);
    api.estimateKeyRotation.mockResolvedValue({ files: 12000, bytes: 5 * 1024 ** 3, seconds: 1500, neededBytes: 1e8, freeBytes: 1e11 });
    api.prepareKeyRotation.mockResolvedValue("AAAA-BBBB");
    render(<KeyRotationBlock />);
    await flush();
    expect(screen.queryByLabelText("Password attuale")).toBeNull();
    await click("Calcola quanto ci vuole");
    expect(screen.getByText("12.000 documenti")).toBeTruthy();
    expect(screen.getByText("circa 25 minuti")).toBeTruthy();

    type("Password attuale", "vecchia");
    type("Nuova password", "vecchia");
    type("Ripeti la nuova password", "vecchia");
    await click("Prosegui");
    expect(screen.getByRole("alert").textContent).toContain("diversa da quella attuale");
    type("Nuova password", "nuova");
    type("Ripeti la nuova password", "nuova");
    await click("Prosegui");
    expect(api.prepareKeyRotation).toHaveBeenCalledWith("vecchia", "nuova");
    expect(api.confirmKeyRotation).not.toHaveBeenCalled();

    const [key, confirm] = showRecoveryKey.mock.calls[0];
    expect(key).toBe("AAAA-BBBB");
    api.keyRotationStatus.mockResolvedValue(running);
    await act(() => confirm());
    expect(api.confirmKeyRotation).toHaveBeenCalledOnce();
    expect(screen.getByRole("progressbar")).toBeTruthy();
  });

  it("senza spazio sul disco lo dice", async () => {
    api.keyRotationStatus.mockResolvedValue(none);
    api.estimateKeyRotation.mockResolvedValue({ files: 1, bytes: 10, seconds: 1, neededBytes: 1e9, freeBytes: 1e6 });
    render(<KeyRotationBlock />);
    await flush();
    await click("Calcola quanto ci vuole");
    expect(screen.getByRole("alert").textContent).toContain("Non c'è abbastanza spazio");
  });

  it("mostra barra e tempo che manca, si aggiorna da sola e si mette in pausa", async () => {
    api.keyRotationStatus.mockResolvedValue(running);
    render(<KeyRotationBlock />);
    await flush();
    expect(screen.getByText("25%")).toBeTruthy();
    expect(screen.getByText("Mancano circa 3 minuti.")).toBeTruthy();
    api.keyRotationStatus.mockResolvedValue({ ...running, doneBytes: 500 });
    await flush(1000);
    expect(screen.getByText("50%")).toBeTruthy();

    api.keyRotationStatus.mockResolvedValue({ ...running, doneBytes: 500, state: "paused", secondsLeft: null });
    await click("Metti in pausa");
    expect(api.pauseKeyRotation).toHaveBeenCalledOnce();
    expect(screen.getByText("In pausa.")).toBeTruthy();
    const calls = api.keyRotationStatus.mock.calls.length;
    await flush(5000);
    expect(api.keyRotationStatus.mock.calls.length).toBe(calls); // ferma: niente da rileggere

    api.keyRotationStatus.mockResolvedValue({ ...running, state: "finished", problems: 2 });
    await click("Riprendi");
    expect(api.resumeKeyRotation).toHaveBeenCalledOnce();
    expect(screen.getByText(/2 documenti sono rimasti con la chiave di prima/)).toBeTruthy();
  });

  it("se si è fermata da sola dice perché", async () => {
    api.keyRotationStatus.mockResolvedValue({ ...running, state: "paused", secondsLeft: null, error: "Disco pieno." });
    render(<KeyRotationBlock />);
    await flush();
    expect(screen.getByRole("alert").textContent).toContain("Disco pieno.");
  });
});

it("formatDuration arrotonda per eccesso", () => {
  expect([0, 7, 59, 61, 3599, 3601, 7200, 7900].map(formatDuration)).toEqual([
    "5 secondi", "10 secondi", "60 secondi", "2 minuti", "1 ora", "1 ora e 10 minuti", "2 ore", "2 ore e 20 minuti",
  ]);
});
