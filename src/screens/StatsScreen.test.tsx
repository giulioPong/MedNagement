// Pagina iniziale (statistiche) con l'API simulata (`api/mock.ts`): 5 schede attive e 2 nel cestino,
// richiami e visite dal diario simulato. Ogni test reimporta API e pagina da zero.

import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { StatsReport } from "../api/types";

const PASSWORD = "prova prova 123"; // password dell'archivio simulato
/** Attesa per i dati: con il computer carico (tutti i test in parallelo) il secondo di default non basta. */
const WAIT = { timeout: 3000 };

let api: typeof import("../api/commands").api;
let StatsScreen: typeof import("./StatsScreen").StatsScreen;
let monthName: typeof import("./StatsScreen").monthName;

beforeEach(async () => {
  vi.resetModules();
  ({ api } = await import("../api/commands"));
  ({ StatsScreen, monthName } = await import("./StatsScreen"));
  await api.unlock(PASSWORD);
});

function months(counts: number[]): StatsReport["visitsByMonth"] {
  return counts.map((count, i) => ({ month: `2026-${String(i + 1).padStart(2, "0")}`, count }));
}

const REPORT: StatsReport = {
  archiveBytes: 3_435_973_837, // 3,2 GB
  trashBytes: 0,
  backupConfigured: true,
  backupFreeBytes: 42_949_672_960, // 40 GB
  activePatients: 1234,
  trashedPatients: 2,
  activeDocuments: 15678,
  trashedDocuments: 0,
  pendingRecalls: 7,
  newPatientsByMonth: months([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 5]),
  visitsByMonth: months([10, 12, 0, 8, 9, 11, 0, 4, 15, 20, 18, 6]),
};

/** Valore della riga `label` nella scheda numerica `card`. */
function value(card: HTMLElement, label: string): string | null {
  return within(card).getByText(label, { selector: "dt" }).nextElementSibling!.textContent;
}

describe("StatsScreen", () => {
  it("colpo d'occhio sul mese, archivio, spazio e grafici leggibili senza barre", async () => {
    vi.spyOn(api, "getStats").mockResolvedValueOnce(REPORT);
    render(<StatsScreen />);

    const space = await screen.findByRole("region", { name: "Spazio e backup" }, WAIT);
    expect(value(space, "Archivio")).toBe("3,2 GB");
    expect(value(space, "Cestino")).toBe("0 byte");
    expect(value(space, "Libero sul disco del backup")).toBe("40 GB");
    expect(within(space).getByRole("img").getAttribute("aria-label")).toBe(
      "L'archivio occupa 3,2 GB con il cestino, sul disco del backup restano 40 GB",
    );
    expect(within(space).queryByText(/meno spazio libero/)).toBeNull();

    // riquadri in alto: il mese in corso è l'ultimo della serie, con il confronto sul precedente
    const figures = screen.getAllByRole("listitem").map((li) => li.textContent);
    expect(figures).toEqual([
      "1234 pazienti in archivio2 nel cestino",
      "6 visite a dicembre18 a novembre",
      "5 schede nuove a dicembre8 in 12 mesi",
      "7 richiami da farescaduti da poco o entro 30 giorni",
    ]);

    const archive = screen.getByRole("region", { name: "Archivio" });
    // in italiano il punto delle migliaia c'è solo da 5 cifre in su
    expect(["Pazienti attivi", "Pazienti nel cestino", "Documenti attivi", "Documenti nel cestino"].map((l) => value(archive, l))).toEqual([
      "1234",
      "2",
      "15.678",
      "0",
    ]);

    // grafici: la tabella accessibile ha un valore per mese, zeri compresi
    const visits = screen.getByRole("region", { name: "Visite al mese" });
    expect(within(visits).getByText("113 visite").closest("p")!.textContent).toBe("gennaio – dicembre 2026: 113 visite");
    const table = within(visits).getByRole("table", { name: "Visite al mese, ultimi 12 mesi" });
    const rows = within(table).getAllByRole("row").slice(1);
    expect(rows).toHaveLength(12);
    expect(within(rows[2]).getByRole("rowheader").textContent).toBe(monthName("2026-03"));
    expect(within(rows[2]).getByRole("cell").textContent).toBe("0");
    expect(within(rows[9]).getByRole("cell").textContent).toBe("20");
    const fresh = screen.getByRole("region", { name: "Nuovi pazienti al mese" });
    expect(within(fresh).getByText("8 schede nuove").closest("p")!.textContent).toBe("gennaio – dicembre 2026: 8 schede nuove");
  });

  it("saluta secondo l'ora e offre ricerca, nuovo paziente e richiami", async () => {
    const { greeting } = await import("./StatsScreen");
    expect([9, 12, 13, 17, 18, 23].map((h) => greeting(new Date(2026, 11, 11, h)))).toEqual([
      "Buongiorno",
      "Buongiorno",
      "Buon pomeriggio",
      "Buon pomeriggio",
      "Buonasera",
      "Buonasera",
    ]);

    const onSearch = vi.fn();
    const onNew = vi.fn();
    const onOpenPatient = vi.fn();
    const user = userEvent.setup();
    render(<StatsScreen onSearch={onSearch} onNew={onNew} onOpenPatient={onOpenPatient} />);
    expect(screen.getByRole("heading", { level: 1 }).textContent).toMatch(/^Buon/);
    await user.click(screen.getByRole("button", { name: /Cerca un paziente/ }));
    await user.click(screen.getByRole("button", { name: "Nuovo paziente" }));
    expect([onSearch.mock.calls.length, onNew.mock.calls.length]).toEqual([1, 1]);

    // i richiami del diario simulato, uno per paziente: un clic apre la scheda
    const recalls = await screen.findByRole("region", { name: /^Richiami/ }, WAIT);
    // la regione compare solo con i richiami già letti: mai "Nessun richiamo" nel frattempo
    expect(recalls.textContent).not.toContain("Nessun richiamo");
    const [first] = await api.listRecalls();
    await user.click(within(recalls).getAllByRole("button")[0]);
    expect(onOpenPatient).toHaveBeenCalledWith(first.patientId);
  });

  it("senza richiami lo dice, invece di nascondere il riquadro", async () => {
    vi.spyOn(api, "listRecalls").mockResolvedValueOnce([]);
    render(<StatsScreen onOpenPatient={() => {}} />);
    const recalls = await screen.findByRole("region", { name: "Richiami" }, WAIT);
    expect(recalls.textContent).toContain("Nessun richiamo");
  });

  it("periodo a cavallo di due anni", async () => {
    const { periodOf } = await import("./StatsScreen");
    const series = ["2025-03", "2025-04", "2026-02"].map((month) => ({ month, count: 0 }));
    expect(periodOf(series)).toBe("marzo 2025 – febbraio 2026");
  });

  it("spiega perché manca lo spazio libero: backup spento o disco scollegato", async () => {
    vi.spyOn(api, "getStats")
      .mockResolvedValueOnce({ ...REPORT, backupConfigured: false, backupFreeBytes: null, trashBytes: 1_572_864 });
    const { unmount } = render(<StatsScreen />);
    const space = await screen.findByRole("region", { name: "Spazio e backup" }, WAIT);
    expect([value(space, "Cestino"), value(space, "Libero sul disco del backup")]).toEqual(["1,5 MB", "—"]);
    expect(space.textContent).toContain("Il backup notturno non è attivo");
    expect(within(space).queryByRole("img")).toBeNull();
    unmount();

    vi.spyOn(api, "getStats").mockResolvedValueOnce({ ...REPORT, backupFreeBytes: null });
    render(<StatsScreen />);
    expect((await screen.findByRole("region", { name: "Spazio e backup" }, WAIT)).textContent).toContain("Il disco del backup non è raggiungibile");
  });

  it("avvisa se sul disco del backup c'è meno spazio dell'archivio", async () => {
    vi.spyOn(api, "getStats").mockResolvedValueOnce({ ...REPORT, backupFreeBytes: 1_073_741_824 });
    render(<StatsScreen />);
    expect(await screen.findByText(/meno spazio libero di quanto occupa l'archivio/, undefined, WAIT)).toBeTruthy();
  });

  it("con l'archivio simulato: numeri coerenti con i dati simulati", async () => {
    render(<StatsScreen />);
    const archive = await screen.findByRole("region", { name: "Archivio" }, WAIT);
    expect(value(archive, "Pazienti attivi")).toBe(String((await api.listPatients("name", 100)).total));
    const recalls = screen.getAllByRole("listitem")[3];
    expect(recalls.textContent).toMatch(new RegExp(`^${(await api.listRecalls()).length} richiam`));
  });

  it("errore di caricamento: messaggio al posto dei numeri", async () => {
    vi.spyOn(api, "getStats").mockRejectedValueOnce({ code: "IO_ERROR", message: "Disco non leggibile." });
    render(<StatsScreen />);
    expect((await screen.findByRole("alert", undefined, WAIT)).textContent).toContain("Disco non leggibile.");
  });
});

describe("StatsScreen: numeri non caricati", () => {
  it("lo dice con Riprova, e riprovando compaiono", async () => {
    const stats = vi.spyOn(api, "getStats").mockRejectedValueOnce({ code: "IO", message: "Disco occupato." });
    const user = userEvent.setup();
    render(<StatsScreen />);
    expect((await screen.findByRole("alert")).textContent).toMatch(/Disco occupato\./);
    await user.click(screen.getByRole("button", { name: "Riprova" }));
    await screen.findByText(/Calcolo dei numeri|pazienti/);
    expect(stats).toHaveBeenCalledTimes(2);
    expect(screen.queryByRole("alert")).toBeNull();
  });
});
