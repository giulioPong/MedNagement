// Modulo del paziente: tutti gli errori insieme sui loro campi, e codice fiscale già usato
// da un'altra scheda. Con l'API simulata (`api/mock.ts`), archivio aperto prima di ogni test.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { api } from "../api/commands";
import type { Patient } from "../api/types";
import { PatientForm } from "./PatientForm";

beforeAll(async () => {
  await api.unlock("prova prova 123"); // password dell'archivio simulato
});

function renderForm() {
  const onSaved = vi.fn();
  const onOpenExisting = vi.fn();
  render(<PatientForm onSaved={onSaved} onCancel={() => {}} onOpenExisting={onOpenExisting} />);
  return { user: userEvent.setup(), onSaved, onOpenExisting };
}

/** Messaggio d'errore collegato al campo (aria-describedby), o null. */
function errorOf(field: HTMLElement): string | null {
  if (field.getAttribute("aria-invalid") !== "true") return null;
  const ids = (field.getAttribute("aria-describedby") ?? "").split(" ").filter((id) => id.endsWith("-error"));
  return ids.map((id) => document.getElementById(id)?.textContent ?? "").join(" ") || null;
}

describe("PatientForm", () => {
  it("un invio mostra tutti gli errori sui loro campi e porta al primo", async () => {
    const { user, onSaved } = renderForm();
    await user.type(screen.getByLabelText(/Cellulare/), "12");
    await user.type(screen.getByLabelText(/Email/), "non-una-email");
    await user.click(screen.getByRole("button", { name: "Crea la scheda" }));

    const last = screen.getByLabelText("Cognome");
    expect(errorOf(last)).toBe("Scrivi il cognome.");
    expect(errorOf(screen.getByLabelText("Nome"))).toBe("Scrivi il nome.");
    expect(errorOf(screen.getByLabelText(/Data di nascita/))).toBe("Indica la data di nascita.");
    expect(errorOf(screen.getByLabelText(/Cellulare/))).toMatch(/cellulare non è valido/);
    expect(errorOf(screen.getByLabelText(/Email/))).toMatch(/email non è valido/);
    expect(document.activeElement).toBe(last);
    expect(screen.getByRole("alert").textContent).toBe("Controlla i 5 campi segnalati.");
    expect(onSaved).not.toHaveBeenCalled();

    // correggendo, gli errori spariscono subito, campo per campo
    await user.type(last, "Bianchi");
    expect(errorOf(last)).toBeNull();
    expect(errorOf(screen.getByLabelText("Nome"))).toBe("Scrivi il nome.");
    expect(screen.getByRole("alert").textContent).toBe("Controlla i 4 campi segnalati.");
  });

  it("codice fiscale tolto da una scheda salvata: riaprendola non si ricompila da solo", async () => {
    const p = { ...(await api.getPatient("p1")), lastName: "Rossi", firstName: "Mario", birthDate: "1980-05-12", sex: "M", birthPlace: "Roma (RM)", birthPlaceCode: "H501", fiscalCode: null } as Patient;
    render(<PatientForm patient={p} onSaved={() => {}} onCancel={() => {}} onOpenExisting={() => {}} />);
    const user = userEvent.setup();
    const cf = screen.getAllByLabelText(/Codice fiscale/)[0] as HTMLInputElement;
    expect(cf.value).toBe("");
    // cambiano i dati da cui si calcola: torna automatico
    await user.type(screen.getByLabelText("Nome"), "b");
    expect(cf.value).toHaveLength(16);
  });

  it("dati corretti: la scheda si crea, senza errori", async () => {
    const { user, onSaved } = renderForm();
    await user.type(screen.getByLabelText("Cognome"), "Neri");
    await user.type(screen.getByLabelText("Nome"), "Giulia");
    await user.type(screen.getByLabelText(/Data di nascita/), "03041985");
    await user.click(screen.getByRole("button", { name: "Crea la scheda" }));
    await waitFor(() => expect(onSaved).toHaveBeenCalledTimes(1));
    expect(document.querySelectorAll("[aria-invalid=true]")).toHaveLength(0);
  });

  it("codice fiscale di un'altra scheda: la indica e permette di salvare senza", async () => {
    const { user, onSaved, onOpenExisting } = renderForm();
    await user.type(screen.getByLabelText("Cognome"), "Rossi");
    await user.type(screen.getByLabelText("Nome"), "Marco");
    await user.type(screen.getByLabelText(/Data di nascita/), "14031958");
    await user.type(screen.getByLabelText(/Codice fiscale/), "RSSMRA58C14H501X"); // quello di Rossi Mario
    await user.click(screen.getByRole("button", { name: "Crea la scheda" }));

    const conflict = await screen.findByText(/Questo codice fiscale è già nella scheda di/);
    const box = conflict.closest(".conflict") as HTMLElement;
    expect(within(box).getByText("Rossi Mario")).toBeTruthy();
    expect(onSaved).not.toHaveBeenCalled();

    await user.click(within(box).getByRole("button", { name: "Apri quella scheda" }));
    expect(onOpenExisting).toHaveBeenCalledWith("p1");

    await user.click(within(box).getByRole("button", { name: "Salva senza codice fiscale" }));
    await waitFor(() => expect(onSaved).toHaveBeenCalledTimes(1));
    expect((screen.getByLabelText(/Codice fiscale/) as HTMLInputElement).value).toBe("");
  });
});
