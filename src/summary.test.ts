import { describe, expect, it } from "vitest";
import type { PatientNote } from "./api/types";
import { lastVisitOf, toTreatOf } from "./components/ClinicalSummaryLine";

const note = (visitDate: string, reason: string, nextVisitDate: string | null = null): PatientNote =>
  ({ id: visitDate + reason, patientId: "p", visitDate, reason, body: "", nextVisitDate, documentIds: [], teeth: [], createdAt: visitDate, updatedAt: null }) as PatientNote;

describe("riassunto clinico", () => {
  it("denti da trattare: carie e da estrarre", () => {
    expect(toTreatOf([{ tooth: 46, conditions: ["carie"] }, { tooth: 16, conditions: ["otturazione"] }, { tooth: 38, conditions: ["da_estrarre"] }])).toEqual([38, 46]);
  });

  it("richiamo come nella pagina iniziale (stessa regola di Rust)", () => {
    const base = [note("2026-01-10", "Igiene"), note("2026-03-02", "Otturazione 46", "2026-09-01")];
    expect(lastVisitOf(base)).toEqual({ lastVisitDate: "2026-03-02", lastVisitReason: "Otturazione 46", nextVisit: "2026-09-01" });
    const call = [...base, note("2026-03-05", "")];
    expect(lastVisitOf(call)).toEqual({ lastVisitDate: "2026-03-05", lastVisitReason: null, nextVisit: "2026-09-01" });
    expect(lastVisitOf([...call, note("2026-08-20", "Controllo")]).nextVisit).toBeNull();
    expect(lastVisitOf([])).toEqual({ lastVisitDate: null, lastVisitReason: null, nextVisit: null });
  });
});
