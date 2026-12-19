// Riga del colpo d'occhio: nella scheda, sotto il nome, le allergie e poi il numero di visite;
// nell'elenco dei pazienti solo il numero di visite.

import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { ClinicalSummary } from "../api/types";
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

describe("ClinicalSummaryLine", () => {
  it("nella scheda mostra le visite registrate, dopo le allergie", () => {
    render(<ClinicalSummaryLine summary={{ ...base, allergies: "Penicillina", visits: 7 }} variant="record" />);
    expect(texts()).toEqual(["Allergie: Penicillina", "7 visite"]);
  });

  it("usa il singolare e dice quando non ce ne sono", () => {
    const { rerender } = render(<ClinicalSummaryLine summary={{ ...base, visits: 1 }} variant="record" />);
    expect(texts()).toEqual(["1 visita"]);
    rerender(<ClinicalSummaryLine summary={base} variant="record" />);
    expect(texts()).toEqual(["Nessuna visita"]);
  });

  it("nell'elenco non mostra le allergie ma le visite", () => {
    render(<ClinicalSummaryLine summary={{ ...base, allergies: "Penicillina", visits: 3 }} variant="list" />);
    expect(texts()).toEqual(["3 visite"]);
  });
});
