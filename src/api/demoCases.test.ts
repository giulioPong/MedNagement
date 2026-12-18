import { describe, expect, it } from "vitest";
import { isTooth } from "../teeth";
import { buildDemoCases } from "./demoCases";

describe("casi di esempio della demo", () => {
  it("date plausibili: mai nel futuro o nei giorni di chiusura, richiamo dopo la visita", () => {
    // una settimana intera di "oggi", così ogni visita capita anche di sabato e domenica
    for (let day = 14; day <= 20; day++) {
      const { notes } = buildDemoCases(new Date(2026, 11, day));
      for (const n of notes) {
        expect(n.visitDate <= `2026-12-${day}`, n.id).toBe(true);
        expect([0, 6], n.id).not.toContain(new Date(n.visitDate).getUTCDay());
        if (n.nextVisitDate) expect(n.nextVisitDate > n.visitDate, n.id).toBe(true);
        expect(n.nextVisitDate ?? "", n.id).not.toMatch(/-(12-25|01-01)$/);
      }
    }
  });

  it("denti validi, id e codici fiscali senza doppioni", () => {
    const { patients, notes, documents } = buildDemoCases(new Date(2026, 11, 18));
    const teeth = [...patients.flatMap((p) => p.chart.map((c) => c.tooth)), ...[...notes, ...documents].flatMap((x) => x.teeth)];
    expect(teeth.filter((t) => !isTooth(t))).toEqual([]);
    for (const keys of [patients.map((p) => p.id), patients.map((p) => p.fiscalCode), notes.map((n) => n.id), documents.map((d) => d.id)]) {
      expect(new Set(keys).size).toBe(keys.length);
    }
  });

  it("le visite riempiono tutti i 12 mesi delle statistiche", () => {
    const months = new Set(buildDemoCases(new Date(2026, 11, 18)).notes.map((n) => n.visitDate.slice(0, 7)));
    for (let m = 1; m <= 12; m++) expect(months).toContain(`2026-${String(m).padStart(2, "0")}`);
  });

  it("ogni filtro dell'elenco trova qualcuno", () => {
    const { patients, notes } = buildDemoCases(new Date(2026, 11, 18));
    const last = patients.map((p) => notes.filter((n) => n.patientId === p.id).map((n) => n.visitDate).sort().at(-1));
    expect(last).toContain(undefined); // nessuna visita registrata
    for (const limit of ["2026-06-18", "2025-12-18", "2024-12-18"]) expect(last.some((d) => d && d < limit), limit).toBe(true);
    expect(patients.some((p) => !p.privacy.signedOn)).toBe(true);
    const adults = patients.filter((p) => !p.guardian);
    expect(adults.some((p) => !p.phone && p.email)).toBe(true);
    expect(adults.some((p) => p.phone && !p.email)).toBe(true);
    expect(adults.some((p) => !p.phone && !p.email)).toBe(true);
  });
});
