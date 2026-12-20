// Mai la scheda sbagliata: gli omonimi si distinguono per data di nascita e Invio apre solo un
// risultato della ricerca scritta, mai di quella di prima. Con l'API simulata.

import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { api } from "./api/commands";
import type { PatientHit } from "./api/types";
import { PatientPicker } from "./components/PatientPicker";
import { NO_FILTERS } from "./filters";
import { formatBirth, identityText } from "./format";
import { Home } from "./screens/Home";

const twin = { lastName: "Omonimo", firstName: "Mario", fiscalCode: null, phone: null, email: null, address: null, sex: null, birthPlace: null, birthPlaceCode: null, guardian: null };

beforeAll(async () => {
  await api.unlock("prova prova 123");
  await api.createPatient({ ...twin, birthDate: "1958-03-14" });
  await api.createPatient({ ...twin, birthDate: "1958-09-02" });
});
afterEach(() => {
  vi.restoreAllMocks();
});

const onOpen = vi.fn();
function App() {
  const [query, setQuery] = useState("");
  return <Home query={query} onQueryChange={setQuery} filters={NO_FILTERS} onFiltersChange={() => {}} onOpen={onOpen} onNew={() => {}} />;
}
async function search() {
  onOpen.mockClear();
  render(<App />);
  await screen.findAllByRole("option");
  const input = screen.getByRole("combobox", { name: "Cerca un paziente" });
  return { input, write: (value: string) => fireEvent.change(input, { target: { value } }), enter: () => fireEvent.keyDown(input, { key: "Enter" }) };
}
const shown = () => screen.queryAllByRole("option").map((o) => o.querySelector(".result-name")!.textContent);

it("formato: cognome e nome, data di nascita, età", () => {
  vi.useFakeTimers({ toFake: ["Date"], now: new Date(2026, 11, 20) });
  expect(formatBirth("1958-03-14")).toBe("14/03/1958 (68 anni)");
  expect(identityText("Rossi Mario", "1958-03-14")).toBe("Rossi Mario · 14/03/1958 (68 anni)");
  expect(identityText("Fornitore", null)).toBe("Fornitore");
  vi.useRealTimers();
});

describe("omonimi", () => {
  it("nella ricerca e nella scelta del paziente si vede la data di nascita", async () => {
    const { write } = await search();
    write("omonimo");
    await waitFor(() => expect(shown()).toHaveLength(2));
    const rows = screen.getAllByRole("option").map((o) => o.textContent);
    expect(rows.some((t) => t!.includes("14/03/1958"))).toBe(true);
    expect(rows.some((t) => t!.includes("02/09/1958"))).toBe(true);
  });

  it("nella scelta per un appuntamento", async () => {
    const user = userEvent.setup();
    render(<PatientPicker id="x" chosen={null} onChoose={() => {}} />);
    await user.type(screen.getByLabelText("Paziente"), "omonimo");
    expect(await screen.findByRole("button", { name: /^Omonimo Mario · 14\/03\/1958/ })).toBeTruthy();
    expect(screen.getByRole("button", { name: /^Omonimo Mario · 02\/09\/1958/ })).toBeTruthy();
  });

  it("con più di 8 risultati ne mostra 8 e chiede di precisare", async () => {
    const user = userEvent.setup();
    const hits = Array.from({ length: 9 }, (_, i) => ({ id: `p${i}`, firstName: "Mario", lastName: "Omonimo", birthDate: `1958-03-${String(i + 1).padStart(2, "0")}`, summary: { allergies: null, toTreat: [], lastVisitDate: null, lastVisitReason: null, nextVisit: null, nextAppointment: null, visits: 0 } }));
    const search = vi.spyOn(api, "searchPatients").mockImplementation(async (_q, limit = 20) => hits.slice(0, limit));
    render(<PatientPicker id="x" chosen={null} onChoose={() => {}} />);
    await user.type(screen.getByLabelText("Paziente"), "omonimo");
    expect(await screen.findByText("Ci sono altri pazienti: scrivi anche il nome, o il codice fiscale.")).toBeTruthy();
    expect(screen.getAllByRole("button", { name: /^Omonimo Mario/ })).toHaveLength(8);
    expect(search).toHaveBeenLastCalledWith("omonimo", 9);
  });
});

describe("Invio nella ricerca", () => {
  it("premuto prima dei risultati nuovi non apre quello di prima, ma il paziente cercato", async () => {
    const { write, enter } = await search();
    write("rossi m");
    await waitFor(() => expect(shown()).toEqual(["Rossi Mario"]));
    write("esposito");
    enter();
    expect(onOpen).not.toHaveBeenCalled();
    await waitFor(() => expect(onOpen).toHaveBeenCalledTimes(1));
    expect(onOpen).toHaveBeenCalledWith("p3");
  });

  it("subito, dall'elenco completo: non apre il primo della lista", async () => {
    const { write, enter } = await search();
    write("esposito");
    enter();
    await waitFor(() => expect(onOpen).toHaveBeenCalledTimes(1));
    expect(onOpen).toHaveBeenCalledWith("p3");
  });

  it("con più risultati li mostra e aspetta la scelta", async () => {
    const { write, enter } = await search();
    write("omonimo");
    enter();
    await waitFor(() => expect(shown()).toHaveLength(2));
    await act(() => new Promise((r) => setTimeout(r, 50)));
    expect(onOpen).not.toHaveBeenCalled();
    enter();
    expect(onOpen).toHaveBeenCalledTimes(1);
  });

  it("continuando a scrivere l'Invio di prima non vale più", async () => {
    const { write, enter } = await search();
    write("esp");
    enter();
    write("espo");
    await waitFor(() => expect(shown()).toEqual(["Esposito Giovanni"]));
    await act(() => new Promise((r) => setTimeout(r, 50)));
    expect(onOpen).not.toHaveBeenCalled();
  });

  it("ricerca non riuscita: i risultati di prima non si aprono", async () => {
    const { write, enter } = await search();
    write("rossi m");
    await waitFor(() => expect(shown()).toEqual(["Rossi Mario"]));
    vi.spyOn(api, "searchPatients").mockRejectedValue({ code: "DB_ERROR", message: "Errore del database." } satisfies { code: string; message: string } as never as PatientHit[]);
    write("esposito");
    await screen.findByText("Errore del database.");
    enter();
    await act(() => new Promise((r) => setTimeout(r, 50)));
    expect(onOpen).not.toHaveBeenCalled();
  });
});
