// Diario e note dal telefono: l'elenco si aggiorna, quello che si sta scrivendo resta.

import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { api } from "../api/commands";
import type { PatientNote } from "../api/types";
import { hasUnsavedChanges } from "../unsaved";
import { ClinicalDiary } from "./ClinicalDiary";

const note = (id: string, body: string): PatientNote => ({
  id, patientId: "p1", visitDate: "2026-01-10", reason: "", body, nextVisitDate: null, documentIds: [], teeth: [], createdAt: `2026-01-10T10:00:0${id}Z`, updatedAt: null,
});

let stored: Record<string, PatientNote[]>;
beforeEach(() => {
  stored = { p1: [note("1", "Prima")], p2: [note("2", "Altro paziente")] };
  vi.spyOn(api, "listNotes").mockImplementation(async (id) => [...stored[id]]);
});
afterEach(() => {
  vi.restoreAllMocks();
});

// come in PatientScreen: la chiave è il paziente, la versione cambia con le note dal telefono
const diary = (patientId: string, version: number) => (
  <ClinicalDiary key={patientId} patientId={patientId} version={version} readOnly={false} docs={[]} onOpenDocuments={() => {}} />
);
const body = () => screen.getByLabelText<HTMLTextAreaElement>(/Note della visita/);
const write = (text: string) => fireEvent.change(body(), { target: { value: text } });

it("una nota dal telefono compare senza toccare la visita che si sta scrivendo", async () => {
  const { rerender } = render(diary("p1", 0));
  await screen.findByText("Prima");
  fireEvent.click(screen.getByRole("button", { name: "Registra una visita" }));
  write("Bozza in corso");
  stored.p1.push(note("3", "Dal telefono"));
  rerender(diary("p1", 1));
  expect(await screen.findByText("Dal telefono")).toBeTruthy();
  expect(body().value).toBe("Bozza in corso");
  expect(hasUnsavedChanges()).toBe(true);
});

it("vale anche per una visita in modifica", async () => {
  const { rerender } = render(diary("p1", 0));
  fireEvent.click(await screen.findByRole("button", { name: /^Modifica la visita/ }));
  write("Prima, corretta");
  stored.p1.push(note("3", "Dal telefono"));
  rerender(diary("p1", 1));
  await screen.findByText("Dal telefono");
  expect(body().value).toBe("Prima, corretta");
});

it("cambiando paziente la bozza non passa all'altro", async () => {
  const { rerender } = render(diary("p1", 0));
  await screen.findByText("Prima");
  fireEvent.click(screen.getByRole("button", { name: "Registra una visita" }));
  write("Bozza di p1");
  rerender(diary("p2", 0));
  await screen.findByText("Altro paziente");
  expect(screen.queryByLabelText(/Note della visita/)).toBeNull();
  expect(screen.queryByText("Prima")).toBeNull();
  expect(hasUnsavedChanges()).toBe(false);
  fireEvent.click(screen.getByRole("button", { name: "Registra una visita" }));
  expect(body().value).toBe("");
});

it("rilettura e salvataggio insieme: la visita appena salvata non sparisce, e durante il salvataggio non si scrive", async () => {
  const { rerender } = render(diary("p1", 0));
  await screen.findByText("Prima");
  let saved!: (n: PatientNote) => void;
  vi.spyOn(api, "addNote").mockReturnValue(new Promise((r) => (saved = r)));
  fireEvent.click(screen.getByRole("button", { name: "Registra una visita" }));
  write("Nuova");
  fireEvent.click(screen.getByRole("button", { name: "Aggiungi al diario" }));
  await waitFor(() => expect(body().readOnly).toBe(true));

  // elenco letto prima del salvataggio, arrivato dopo
  let old!: (l: PatientNote[]) => void;
  vi.mocked(api.listNotes).mockReturnValueOnce(new Promise((r) => (old = r)));
  rerender(diary("p1", 1));
  const n = note("4", "Nuova");
  stored.p1.push(n);
  await act(async () => saved(n));
  await act(async () => old([note("1", "Prima")]));
  expect(await screen.findByText("Nuova")).toBeTruthy();
  expect(screen.getByText("Prima")).toBeTruthy();
});

it("se l'elenco non si carica lo dice, con Riprova, e non si scrive una visita che sembrerebbe l'unica", async () => {
  vi.mocked(api.listNotes).mockRejectedValueOnce({ code: "IO", message: "Disco occupato." });
  render(diary("p1", 0));
  expect((await screen.findByRole("alert")).textContent).toMatch(/Il diario clinico non si è caricato: Disco occupato\./);
  expect(screen.queryByText("Il diario clinico è vuoto.")).toBeNull();
  expect(screen.getByRole<HTMLButtonElement>("button", { name: "Registra una visita" }).disabled).toBe(true);
  fireEvent.click(screen.getByRole("button", { name: "Riprova" }));
  expect(await screen.findByText("Prima")).toBeTruthy();
  expect(screen.queryByRole("alert")).toBeNull();
  expect(screen.getByRole<HTMLButtonElement>("button", { name: "Registra una visita" }).disabled).toBe(false);
});

it("una visita aggiunta mentre l'elenco si sta ancora caricando non nasconde le altre", async () => {
  let release!: () => void;
  vi.mocked(api.listNotes).mockImplementationOnce(async (id) => {
    await new Promise<void>((r) => (release = r));
    return [...stored[id]];
  });
  vi.spyOn(api, "addNote").mockImplementation(async (_p, input) => {
    const n = { ...note("9", input.body), visitDate: input.visitDate };
    stored.p1.push(n);
    return n;
  });
  render(diary("p1", 0));
  fireEvent.click(screen.getByRole("button", { name: "Registra una visita" }));
  write("Nuova");
  fireEvent.click(screen.getByRole("button", { name: "Aggiungi al diario" }));
  await screen.findByText("Nuova");
  release();
  expect(await screen.findByText("Prima")).toBeTruthy();
  expect(screen.getByText("Nuova")).toBeTruthy();
});
