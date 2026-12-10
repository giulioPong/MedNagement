// Pagina "Statistiche" con l'API simulata (`api/mock.ts`): 5 schede attive e 2 nel cestino,
// richiami e visite dal diario simulato. Ogni test reimporta API e pagina da zero.

import { render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { StatsReport } from "../api/types";

const PASSWORD = "prova prova 123"; // password dell'archivio simulato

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

describe("StatsScreen", () => {
  it("mostra totali, spazio rispetto al disco del backup e valori leggibili senza grafico", async () => {
    vi.spyOn(api, "getStats").mockResolvedValueOnce(REPORT);
    render(<StatsScreen />);

    const patients = (await screen.findByText("Pazienti")).closest("div")!;
    // in italiano il punto delle migliaia c'è solo da 5 cifre in su
    expect(within(patients).getByText("1234")).toBeTruthy();
    expect(within(patients).getByText("2 schede nel cestino")).toBeTruthy();
    const docs = screen.getByText("Documenti").closest("div")!;
    expect(within(docs).getByText("15.678")).toBeTruthy();
    expect(within(docs).queryByText(/nel cestino/)).toBeNull();
    expect(within(screen.getByText("Richiami da fare").closest("div")!).getByText("7")).toBeTruthy();

    const space = screen.getByRole("region", { name: "Spazio" });
    expect(space.textContent).toContain("L'archivio occupa 3,2 GB, sul disco del backup restano 40 GB.");
    expect(within(space).getByRole("img").getAttribute("aria-label")).toBe(
      "Archivio 3,2 GB, spazio libero sul disco del backup 40 GB",
    );
    expect(within(space).queryByText(/meno spazio libero/)).toBeNull();

    // grafici: la tabella accessibile ha un valore per mese, zeri compresi
    const visits = screen.getByRole("region", { name: "Visite" });
    expect(within(visits).getByText("113 visite").closest("p")!.textContent).toBe("gennaio – dicembre 2026: 113 visite");
    const table = within(visits).getByRole("table", { name: "Visite, ultimi 12 mesi" });
    const rows = within(table).getAllByRole("row").slice(1);
    expect(rows).toHaveLength(12);
    expect(within(rows[2]).getByRole("rowheader").textContent).toBe(monthName("2026-03"));
    expect(within(rows[2]).getByRole("cell").textContent).toBe("0");
    expect(within(rows[9]).getByRole("cell").textContent).toBe("20");
    const fresh = screen.getByRole("region", { name: "Pazienti nuovi" });
    expect(within(fresh).getByText("8 schede nuove").closest("p")!.textContent).toBe("gennaio – dicembre 2026: 8 schede nuove");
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
    const space = await screen.findByRole("region", { name: "Spazio" });
    expect(space.textContent).toContain("L'archivio occupa 3,2 GB (più 1,5 MB nel cestino).");
    expect(space.textContent).toContain("Il backup notturno non è attivo");
    expect(within(space).queryByRole("img")).toBeNull();
    unmount();

    vi.spyOn(api, "getStats").mockResolvedValueOnce({ ...REPORT, backupFreeBytes: null });
    render(<StatsScreen />);
    expect((await screen.findByRole("region", { name: "Spazio" })).textContent).toContain("Il disco del backup non è raggiungibile");
  });

  it("avvisa se sul disco del backup c'è meno spazio dell'archivio", async () => {
    vi.spyOn(api, "getStats").mockResolvedValueOnce({ ...REPORT, backupFreeBytes: 1_073_741_824 });
    render(<StatsScreen />);
    expect(await screen.findByText(/meno spazio libero di quanto occupa l'archivio/)).toBeTruthy();
  });

  it("con l'archivio simulato: numeri coerenti con i dati simulati", async () => {
    render(<StatsScreen />);
    const patients = (await screen.findByText("Pazienti")).closest("div")!;
    expect(within(patients).getByText(String((await api.listPatients("name", 100)).total))).toBeTruthy();
    const recalls = screen.getByText("Richiami da fare").closest("div")!;
    expect(within(recalls).getByText(String((await api.listRecalls()).length))).toBeTruthy();
  });

  it("errore di caricamento: messaggio al posto dei numeri", async () => {
    vi.spyOn(api, "getStats").mockRejectedValueOnce({ code: "IO_ERROR", message: "Disco non leggibile." });
    render(<StatsScreen />);
    expect((await screen.findByRole("alert")).textContent).toContain("Disco non leggibile.");
  });
});
