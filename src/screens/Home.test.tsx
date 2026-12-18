// Filtri dei pazienti, con l'API simulata (`api/mock.ts`): De Luca non viene da sei mesi,
// Rossi ha denti da curare e la privacy firmata, Romano è minorenne.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeAll, describe, expect, it } from "vitest";
import { api } from "../api/commands";
import { NO_FILTERS, filterTags } from "../filters";
import { Home } from "./Home";

beforeAll(async () => {
  await api.unlock("prova prova 123"); // password dell'archivio simulato
});

function App() {
  const [query, setQuery] = useState("");
  const [filters, setFilters] = useState(NO_FILTERS);
  return <Home query={query} onQueryChange={setQuery} filters={filters} onFiltersChange={setFilters} onOpen={() => {}} onNew={() => {}} />;
}

async function openFilters() {
  const user = userEvent.setup();
  render(<App />);
  await screen.findByRole("heading", { name: "5 pazienti" });
  await user.click(screen.getByRole("button", { name: "Filtri" }));
  return user;
}

const names = () => screen.getAllByRole("option").filter((o) => o.classList.contains("result")).map((o) => o.querySelector(".result-name")!.textContent);

describe("Filtri dei pazienti", () => {
  it("sottomenù dal più usato al più specifico, con le frecce", async () => {
    const user = await openFilters();
    const tabs = screen.getAllByRole("tab");
    expect(tabs.map((t) => t.textContent)).toEqual(["Visite e richiami", "Età", "Denti e cure", "Documenti e dati"]);
    tabs[0].focus();
    await user.keyboard("{ArrowDown}");
    expect(document.activeElement).toBe(tabs[1]);
    expect(screen.getByRole("group", { name: "Età in anni compiuti" })).toBeTruthy();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("tab")).toBeNull();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Filtri" }));
  });

  it("si combinano tra loro e con la ricerca, e si tolgono dalle etichette", async () => {
    const user = await openFilters();
    await user.click(screen.getByRole("button", { name: "6 mesi" }));
    await screen.findByRole("heading", { name: "1 paziente trovato" });
    expect(names()).toEqual(["De Luca Maria Grazia"]);

    await user.click(screen.getByRole("button", { name: "Togli il filtro: Non viene da più di 6 mesi" }));
    await screen.findByRole("heading", { name: "5 pazienti" });
    await user.click(screen.getByRole("tab", { name: "Documenti e dati" }));
    await user.click(screen.getByRole("button", { name: "Non firmata" }));
    await screen.findByRole("heading", { name: "4 pazienti trovati" });

    await user.type(screen.getByRole("combobox", { name: "Cerca un paziente" }), "ross");
    await screen.findByRole("heading", { name: "1 paziente trovato" });
    expect(names()).toEqual(["Rossini Luca"]); // Mario Rossi ha firmato
  });

  it("età: si applica solo se ha senso, e togliendola il campo si svuota", async () => {
    const user = await openFilters();
    await user.click(screen.getByRole("tab", { name: "Età" }));
    await user.type(screen.getByLabelText("A"), "17");
    await screen.findByRole("heading", { name: "1 paziente trovato" });
    expect(names()).toEqual(["Romano Francesca"]);
    await user.type(screen.getByLabelText("Da"), "30");
    expect(screen.getByRole("alert").textContent).toBe("La prima età deve essere la più bassa.");
    expect(screen.queryByRole("group", { name: "Filtri accesi" })).toBeNull();

    await user.clear(screen.getByLabelText("Da"));
    await user.click(await screen.findByRole("button", { name: "Togli il filtro: Età fino a 17" }));
    expect((screen.getByLabelText("A") as HTMLInputElement).value).toBe("");
  });

  it("date al contrario: lo dice e non filtra", async () => {
    const user = await openFilters();
    const period = screen.getByRole("group", { name: "Visite nel periodo" });
    await user.type(within(period).getByLabelText("Dal"), "10022026");
    await screen.findByRole("button", { name: "Togli il filtro: Visite dal 10/02/2026" });
    await user.type(within(period).getByLabelText("Al"), "01012026");
    expect(within(period).getByText("Deve essere dopo la data iniziale.")).toBeTruthy();
    await waitFor(() => expect(screen.queryByRole("group", { name: "Filtri accesi" })).toBeNull());
  });

  it("nessun risultato: lo dice, senza proporre una scheda nuova", async () => {
    const user = await openFilters();
    await user.click(screen.getByRole("tab", { name: "Denti e cure" }));
    await user.click(screen.getByRole("button", { name: "Ponte" }));
    expect(await screen.findByText("Nessun paziente corrisponde ai filtri.")).toBeTruthy();
    expect(screen.queryByText(/Non ci sono ancora schede/)).toBeNull();
  });

  it("etichette", () => {
    const label = (f: Partial<typeof NO_FILTERS>) => filterTags({ ...NO_FILTERS, ...f }).map((t) => t.label);
    expect(label({})).toEqual([]);
    expect(label({ ageMin: 6, ageMax: 14, recall: "next30" })).toEqual(["Richiamo entro 30 giorni", "Età 6–14"]);
    expect(label({ ageMin: 0 })).toEqual(["Età da 0"]);
    expect(label({ documentMissing: true })).toEqual([]);
    expect(label({ documentMissing: true, documentCategory: "Panoramica" })).toEqual(["Senza documenti: Panoramica"]);
  });
});
