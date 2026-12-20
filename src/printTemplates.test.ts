import { describe, expect, it } from "vitest";
import type { Patient } from "./api/types";
import { DEFAULT_CONSENT, DEFAULT_PRIVACY, fillTemplate } from "./printTemplates";

const p = {
  id: "p1", firstName: "Mario", lastName: "Rossi", birthDate: "1958-03-14", fiscalCode: "RSSMRA58C14H501X",
  createdAt: "", updatedAt: null, dataVersion: null, inTrash: false, phone: null, email: null, address: null, sex: null, birthPlace: null, birthPlaceCode: null, guardian: null,
  anamnesis: { allergies: "", conditions: "", medications: "", clinicalNotes: "", updatedAt: null },
  chart: [], privacy: { signedOn: null, documentId: null },
  summary: { allergies: null, toTreat: [], lastVisitDate: null, lastVisitReason: null, nextVisit: null, nextAppointment: null, visits: 0 },
} satisfies Patient;

describe("moduli da stampare", () => {
  it("compila i dati del paziente", () => {
    const t = fillTemplate("{{studio}} | {{paziente}} | {{nascita}} | {{codice_fiscale}} | {{indirizzo}} | {{data}} | {{altro}}", p, "Studio Bianchi", new Date(2026, 11, 1));
    expect(t).toBe("Studio Bianchi | Rossi Mario | 14 marzo 1958 | RSSMRA58C14H501X | ______________ | 1 dicembre 2026 | {{altro}}");
  });

  it("luogo di nascita, se indicato", () => {
    expect(fillTemplate("{{luogo_nascita}}", { ...p, birthPlace: "Roma (RM)" }, "")).toBe("Roma (RM)");
    expect(fillTemplate("{{luogo_nascita}}", p, "")).toBe("______________");
  });

  it("genitore o tutore, se indicato", () => {
    const withG = { ...p, guardian: { role: "genitore" as const, name: "Rossi Anna", fiscalCode: "RSSNNA80A41H501X", phone: null, email: null } };
    expect(fillTemplate("{{genitore_tutore}}", withG, "")).toBe("Rossi Anna (genitore), codice fiscale RSSNNA80A41H501X");
    expect(fillTemplate("{{genitore_tutore}}", p, "")).toBe("______________");
  });

  it("i modelli di serie usano solo segnaposto conosciuti", () => {
    for (const t of [DEFAULT_CONSENT, DEFAULT_PRIVACY]) {
      expect(fillTemplate(t, p, "Studio")).not.toMatch(/\{\{/);
    }
  });
});
