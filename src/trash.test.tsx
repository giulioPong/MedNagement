// Quello che si promette spostando una scheda nel cestino. Con l'API simulata.

import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, expect, it, vi } from "vitest";
import { api } from "./api/commands";
import { PatientScreen } from "./screens/PatientScreen";
import { SessionProvider } from "./session/SessionContext";
import { PhoneProvider } from "./session/PhoneContext";
import { TrashScreen } from "./screens/TrashScreen";
import { trashNote } from "./trash";

beforeAll(async () => void (await api.unlock("prova prova 123")));

const note = (retentionDays: number | null) => trashNote({ retentionDays, requirePassword: true });

it("con lo svuotamento automatico dice quanto tempo c'è, altrimenti che non si elimina nulla", () => {
  expect(note(30)).toMatch(/solo entro 30 giorni: poi viene eliminato definitivamente/);
  expect(note(365)).toMatch(/solo entro 1 anno:/);
  for (const off of [null, 0]) {
    expect(note(off)).toMatch(/in qualsiasi momento: nulla viene eliminato da solo/);
    expect(note(off)).not.toMatch(/\d|giorni|\bnull\b/);
  }
  expect(trashNote(null)).not.toMatch(/nulla viene eliminato|qualsiasi momento/);
});

it.each([
  ["90 giorni", async () => ({ retentionDays: 90, requirePassword: true }), /solo entro 90 giorni/],
  ["mai", async () => ({ retentionDays: null, requirePassword: true }), /nulla viene eliminato da solo/],
  ["non letto", async () => Promise.reject({ code: "DATABASE", message: "" }), /se nelle Impostazioni è attivo/],
] as const)("finestra di conferma e cestino dicono lo stesso: %s", async (_name, settings, expected) => {
  vi.spyOn(api, "getTrashSettings").mockImplementation(settings as typeof api.getTrashSettings);
  const user = userEvent.setup();
  render(
    <SessionProvider>
      <PhoneProvider patientId="p1" screen="patient">
        <PatientScreen id="p1" onBack={() => {}} onEdit={() => {}} />
      </PhoneProvider>
    </SessionProvider>,
  );
  await api.unlock("prova prova 123"); // SessionProvider riparte bloccato
  await user.click(await screen.findByRole("button", { name: "Sposta nel cestino" }));
  expect(await screen.findByText(expected)).toBeTruthy();
  cleanup();
  render(<TrashScreen onOpenPatient={() => {}} />);
  expect(await screen.findByText(expected)).toBeTruthy();
});
