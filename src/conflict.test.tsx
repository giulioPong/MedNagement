// Scheda cambiata dal telefono mentre sul PC si scrive: il salvataggio del PC non cancella le
// modifiche dell'altro e quello che si è scritto resta. Con l'API simulata, che controlla la
// versione come Rust.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "./api/commands";
import type { Patient } from "./api/types";
import { AnamnesisPanel } from "./components/Anamnesis";
import { compareVersions, joinTexts } from "./conflict";
import { PatientForm } from "./screens/PatientForm";

const input = { firstName: "Mario", lastName: "Verdi", birthDate: "1960-01-01", fiscalCode: null, phone: null, email: null, address: null, sex: null, birthPlace: null, birthPlaceCode: null, guardian: null };
const empty = { allergies: "", conditions: "", medications: "", clinicalNotes: "" };
let patient: Patient;

beforeAll(async () => {
  await api.unlock("prova prova 123");
});
beforeEach(async () => {
  patient = await api.getPatient(await api.createPatient(input));
});

it("confronto a tre versioni", () => {
  const text = (v: Record<string, string>, k: string) => v[k];
  const m = compareVersions(["a", "b", "c", "d", "e"], text,
    { a: "", b: "", c: "", d: "", e: "x" },
    { a: "mio", b: "", c: "mio", d: "uguale", e: "" },
    { a: "", b: "suo", c: "suo", d: "uguale", e: "y" });
  expect(m).toEqual({ updated: ["b"], conflicts: ["c", "e"] });
  expect(joinTexts("Penicillina ", "Lattice")).toBe("Penicillina\nLattice");
});

describe("anamnesi", () => {
  async function edit() {
    const onSaved = vi.fn();
    const user = userEvent.setup();
    render(<AnamnesisPanel patientId={patient.id} value={patient.anamnesis} readOnly={false} onSaved={onSaved} />);
    await user.click(screen.getByRole("button", { name: "Compila l'anamnesi" }));
    return { user, onSaved, save: () => user.click(screen.getByRole("button", { name: "Salva l'anamnesi" })) };
  }
  const stored = async () => (await api.getPatient(patient.id)).anamnesis;

  it("un'allergia arrivata dal telefono non viene cancellata da una nota scritta sul PC", async () => {
    const { user, onSaved, save } = await edit();
    await user.type(screen.getByLabelText("Note cliniche"), "porta bite");
    await api.saveAnamnesis(patient.id, null, { ...empty, allergies: "Penicillina" });
    await save();

    const panel = await screen.findByText(/Non ancora salvato/);
    expect(panel.closest(".callout")!.textContent).toMatch(/Aggiornati nel modulo.*Allergie/);
    expect(screen.getByLabelText<HTMLTextAreaElement>("Allergie").value).toBe("Penicillina");
    expect(screen.getByLabelText<HTMLTextAreaElement>("Note cliniche").value).toBe("porta bite");
    expect(await stored()).toMatchObject({ allergies: "Penicillina", clinicalNotes: "" });
    expect(onSaved).toHaveBeenLastCalledWith(expect.objectContaining({ allergies: "Penicillina" }));

    await save();
    await waitFor(async () => expect(await stored()).toMatchObject({ allergies: "Penicillina", clinicalNotes: "porta bite" }));
    expect(screen.queryByText(/Non ancora salvato/)).toBeNull();
  });

  it("stessa voce cambiata da tutti e due: si vedono le due versioni e senza scegliere non si salva", async () => {
    const { user, save } = await edit();
    await user.type(screen.getByLabelText("Allergie"), "Lattice");
    await api.saveAnamnesis(patient.id, null, { ...empty, allergies: "Penicillina" });
    await save();
    const item = await screen.findByRole("group", { name: "Allergie" });
    expect([...item.querySelectorAll("dd")].map((d) => d.textContent)).toEqual(["Penicillina", "Lattice"]);

    await save();
    expect(screen.getByText("Scegli prima quale versione tenere: Allergie.")).toBeTruthy();
    expect((await stored()).allergies).toBe("Penicillina");

    await user.click(within(item).getByRole("button", { name: "Tieni tutte e due" }));
    await save();
    await waitFor(async () => expect((await stored()).allergies).toBe("Penicillina\nLattice"));
  });

  it("la versione di partenza è quella letta aprendo il modulo, anche se la scheda si ricarica", async () => {
    const onSaved = vi.fn();
    const user = userEvent.setup();
    const props = { patientId: patient.id, readOnly: false, onSaved };
    const { rerender } = render(<AnamnesisPanel {...props} value={patient.anamnesis} />);
    await user.click(screen.getByRole("button", { name: "Compila l'anamnesi" }));
    await user.type(screen.getByLabelText("Note cliniche"), "x");
    const phone = await api.saveAnamnesis(patient.id, null, { ...empty, allergies: "Penicillina" });
    rerender(<AnamnesisPanel {...props} value={phone} />);
    await user.click(screen.getByRole("button", { name: "Salva l'anamnesi" }));
    await screen.findByText(/Non ancora salvato/);
    expect((await stored()).allergies).toBe("Penicillina");
  });
});

describe("dati del paziente", () => {
  it("recapiti cambiati dal telefono: i suoi restano, i conflitti si scelgono", async () => {
    const onSaved = vi.fn();
    const user = userEvent.setup();
    render(<PatientForm patient={patient} onSaved={onSaved} onCancel={() => {}} onOpenExisting={() => {}} />);
    await user.type(screen.getByLabelText(/Cellulare/), "333 1111111");
    await user.type(screen.getByLabelText(/Indirizzo/), "Via Roma 1");
    await api.updatePatient({ id: patient.id, dataVersion: null, ...input, phone: "333 2222222", email: "mario@example.com", birthDate: "1961-02-03" });
    const save = () => user.click(screen.getByRole("button", { name: "Salva le modifiche" }));
    await save();

    const item = await screen.findByRole("group", { name: "Cellulare" });
    expect([...item.querySelectorAll("dd")].map((d) => d.textContent)).toEqual(["333 2222222", "333 1111111"]);
    expect(screen.getByLabelText<HTMLInputElement>(/Email/).value).toBe("mario@example.com");
    expect(screen.getByLabelText<HTMLInputElement>(/Data di nascita/).value).toBe("03/02/1961");
    expect(screen.getByLabelText<HTMLInputElement>(/Indirizzo/).value).toBe("Via Roma 1");
    await save();
    expect(onSaved).not.toHaveBeenCalled();

    await user.click(within(item).getByRole("button", { name: "Usa quella salvata" }));
    await save();
    await waitFor(() => expect(onSaved).toHaveBeenCalledTimes(1));
    expect(await api.getPatient(patient.id)).toMatchObject({
      phone: "333 2222222", email: "mario@example.com", address: "Via Roma 1", birthDate: "1961-02-03",
    });
  });
});
