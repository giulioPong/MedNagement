import { describe, expect, it } from "vitest";
import type { Patient } from "./api/types";
import { DEFAULT_CONSENT, DEFAULT_PRIVACY, fillTemplate } from "./printTemplates";

const p = {
  id: "p1", firstName: "Mario", lastName: "Rossi", birthDate: "1958-03-14", fiscalCode: "RSSMRA58C14H501X",
  createdAt: "", inTrash: false, phone: null, email: null, address: null,
  anamnesis: { allergies: "", conditions: "", medications: "", clinicalNotes: "", updatedAt: null },
  chart: [], privacy: { signedOn: null, documentId: null },
} satisfies Patient;

describe("moduli da stampare", () => {
  it("compila i dati del paziente", () => {
    const t = fillTemplate("{{studio}} | {{paziente}} | {{nascita}} | {{codice_fiscale}} | {{indirizzo}} | {{data}} | {{altro}}", p, "Studio Bianchi", new Date(2026, 11, 1));
    expect(t).toBe("Studio Bianchi | Rossi Mario | 14 marzo 1958 | RSSMRA58C14H501X | ______________ | 1 dicembre 2026 | {{altro}}");
  });

  it("i modelli di serie usano solo segnaposto conosciuti", () => {
    for (const t of [DEFAULT_CONSENT, DEFAULT_PRIVACY]) {
      expect(fillTemplate(t, p, "Studio")).not.toMatch(/\{\{/);
    }
  });
});
