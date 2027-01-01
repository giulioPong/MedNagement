// Allergie sempre in vista, e "nessuna" mai confusa con "non chiesto". Con l'API simulata.

import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeAll, expect, it, vi } from "vitest";
import { allergyState, joinAllergies, NO_ALLERGIES } from "./allergies";
import { api } from "./api/commands";
import type { Patient } from "./api/types";
import { AnamnesisPanel } from "./components/Anamnesis";
import { AllergyNote } from "./components/AllergyNote";
import { DocumentViewer } from "./components/DocumentViewer";
import { joinTexts } from "./conflict";
import { PatientForm } from "./screens/PatientForm";

let patient: Patient;
beforeAll(async () => {
  await api.unlock("prova prova 123");
  patient = await api.getPatient("p3");
});

it("solo la frase esatta vale nessuna allergia: il resto si mostra in rosso", () => {
  expect(["", "  ", null].map(allergyState)).toEqual(["unasked", "unasked", "unasked"]);
  expect(["Nessuna allergia nota", " nessuna  allergia nota. "].map(allergyState)).toEqual(["none", "none"]);
  expect(["Penicillina", "Nessuna allergia nota tranne lattice", "no"].map(allergyState)).toEqual(["known", "known", "known"]);
});

it("tenendo due versioni, nessuna allergia non resta accanto a un'allergia", () => {
  expect(joinAllergies(NO_ALLERGIES, "Lattice", joinTexts)).toBe("Lattice");
  expect(joinAllergies("Lattice", NO_ALLERGIES, joinTexts)).toBe("Lattice");
  expect(joinAllergies("Lattice", "Nichel", joinTexts)).toBe("Lattice\nNichel");
});

it("i tre casi si leggono diversi, e il testo non si accorcia", () => {
  const long = "Penicillina ".repeat(40).trim();
  const { container, rerender } = render(<AllergyNote allergies="" />);
  const shown = () => [container.textContent, container.firstElementChild!.className];
  expect(shown()).toEqual(["Allergie non indicate", "allergy-note unasked"]);
  rerender(<AllergyNote allergies={NO_ALLERGIES} />);
  expect(shown()).toEqual([NO_ALLERGIES, "allergy-note none"]);
  rerender(<AllergyNote allergies={long} />);
  expect(shown()).toEqual([`Allergie: ${long}`, "allergy-note known"]);
});

it("un pulsante scrive nessuna allergia nota, solo se il campo è vuoto", async () => {
  const onSaved = vi.fn();
  render(<AnamnesisPanel patientId={patient.id} value={patient.anamnesis} readOnly={false} onSaved={onSaved} />);
  fireEvent.click(screen.getByRole("button", { name: "Compila l'anamnesi" }));
  fireEvent.click(screen.getByRole("button", { name: NO_ALLERGIES }));
  expect(screen.getByLabelText<HTMLTextAreaElement>("Allergie").value).toBe(NO_ALLERGIES);
  expect(screen.queryByRole("button", { name: NO_ALLERGIES })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Salva l'anamnesi" }));
  await waitFor(() => expect(onSaved).toHaveBeenCalled());
  expect((await api.getPatient(patient.id)).anamnesis.allergies).toBe(NO_ALLERGIES);
});

it("nella modifica dei dati e nei documenti si vede di chi si tratta e le allergie", () => {
  const p = { ...patient, anamnesis: { ...patient.anamnesis, allergies: "Lattice" } };
  const form = render(<PatientForm patient={p} onSaved={() => {}} onCancel={() => {}} onOpenExisting={() => {}} />);
  expect(document.querySelector(".patient-bar")!.textContent).toMatch(/^Modifica Esposito Giovanni21\/06\/1990 .*Allergie: Lattice$/);
  form.unmount();

  const doc = { id: "d", patientId: p.id, originalFilename: "a.zip", mimeType: "application/zip", categoryTag: "Altro" as const, sizeBytes: 1, createdAt: "2026-01-01T10:00:00Z", deletedAt: null, teeth: [], rotation: 0 };
  render(<DocumentViewer patient={{ name: "Esposito Giovanni", birthDate: p.birthDate, allergies: "Lattice" }} docs={[doc]} index={0} onIndex={() => {}} onClose={() => {}} />);
  const viewer = within(document.querySelector<HTMLElement>("dialog.viewer")!);
  expect(viewer.getByText(/21\/06\/1990/)).toBeTruthy();
  expect(viewer.getByText("Lattice", { exact: false }).className).toBe("allergy-note known");
});
