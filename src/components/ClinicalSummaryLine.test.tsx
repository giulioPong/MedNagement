// Colpo d'occhio sul paziente: riquadri nella scheda, etichette su una riga nell'elenco.

import { render } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { api } from "../api/commands";
import type { ClinicalSummary } from "../api/types";
import { preferencesChanged } from "../preferences";
import { ClinicalSummaryLine } from "./ClinicalSummaryLine";

const base: ClinicalSummary = {
  allergies: null,
  toTreat: [],
  lastVisitDate: null,
  lastVisitReason: null,
  nextVisit: null, nextAppointment: null,
  visits: 0,
};

const texts = () => Array.from(document.querySelectorAll(".cs-item")).map((e) => e.textContent);
/** Riquadri della scheda: "etichetta=valore". */
const tiles = () => Array.from(document.querySelectorAll(".cs-item")).map((e) => Array.from(e.children, (x) => x.textContent).join("="));
const booked = { ...base, visits: 2, nextAppointment: { day: "2026-12-21", startMin: 570 } };

describe("ClinicalSummaryLine", () => {
  afterEach(async () => preferencesChanged({ ...(await api.getPreferences()), agenda: true }));

  it("nella scheda: allergie, prossimo appuntamento, ultima visita, numero di visite e denti", () => {
    const s = { ...booked, allergies: "Penicillina", lastVisitDate: "2026-03-02", lastVisitReason: "Igiene", toTreat: [36] };
    render(<ClinicalSummaryLine summary={s} variant="record" />);
    expect(tiles()).toEqual([
      "Allergie=Penicillina", "Prossimo appuntamento=lun 21 dic 2026, 09:30", "Ultima visita=2 mar 2026 · Igiene", "Visite=2", "Da trattare=36",
    ]);
  });

  it("con l'agenda disattivata l'appuntamento non si vede", async () => {
    preferencesChanged({ ...(await api.getPreferences()), agenda: false });
    render(<ClinicalSummaryLine summary={booked} variant="record" />);
    expect(tiles()).toEqual(["Visite=2"]);
  });

  it("nell'elenco le visite con il singolare giusto, senza allergie", () => {
    const { rerender } = render(<ClinicalSummaryLine summary={{ ...base, allergies: "Penicillina", visits: 1 }} variant="list" />);
    expect(texts()).toEqual(["1 visita"]);
    rerender(<ClinicalSummaryLine summary={base} variant="list" />);
    expect(texts()).toEqual(["Nessuna visita"]);
    rerender(<ClinicalSummaryLine summary={booked} variant="list" />);
    expect(texts()).toEqual(["2 visite", "Appuntamento 21 dic 2026, 09:30"]);
  });
});
