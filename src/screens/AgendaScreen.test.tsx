// Agenda con l'API simulata (`api/mock.ts`): oggi Esposito 09:00 (completato), Rossini 10:00 per
// un'ora, "Mario" 11:30 (annullato), Romano 15:30 per 45 minuti.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { addDays, formatDay, weekOf } from "../agenda";
import { api } from "../api/commands";
import { todayIso } from "../dates";
import { AgendaScreen } from "./AgendaScreen";
import { identityText } from "../format";

beforeAll(async () => {
  await api.unlock("prova prova 123"); // password dell'archivio simulato
});
afterEach(() => {
  vi.restoreAllMocks();
  localStorage.clear();
});

async function open(onOpenPatient = () => {}) {
  const user = userEvent.setup();
  render(<AgendaScreen onOpenPatient={onOpenPatient} />);
  await screen.findByText(/3 appuntamenti/);
  return user;
}
/** Un appuntamento, e la finestra che si apre cliccandolo. */
const event = (name: RegExp) => screen.findByRole("button", { name });
const chosen = () => within(screen.getByRole("dialog"));
const half = (name: string) => within(screen.getByRole("region", { name }));

describe("Agenda", () => {
  it("il giorno è diviso in mattina e pomeriggio, e segna il prossimo", async () => {
    const d = new Date();
    vi.useFakeTimers({ toFake: ["Date"], now: new Date(d.getFullYear(), d.getMonth(), d.getDate(), 11, 5) });
    try {
      await open();
      const texts = (name: string) => half(name).getAllByRole("button").map((b) => b.getAttribute("aria-label") ?? b.textContent);
      expect(texts("Mattina")).toEqual([
        `09:00–09:30 · ${identityText("Esposito Giovanni", "1990-06-21")} · Controllo · Completato`,
        `10:00–11:00 · ${identityText("Rossini Luca", "1985-09-09")} · Otturazione 26`,
        "Libero 11:15–13:00 · 1 h 45 minFissa",
        "11:30–12:00 · Mario, tel. 333 000 1122 · Prima visita · Annullato",
      ]);
      expect(texts("Pomeriggio")).toEqual([
        "Libero 14:00–15:30 · 1 h 30 minFissa",
        `15:30–16:15 · ${identityText("Romano Francesca", "2011-01-30")} · Igiene · Prossimo`,
        "Libero 16:15–19:00 · 2 h 45 minFissa",
      ]);
    } finally {
      vi.useRealTimers();
    }
  });

  it("senza pausa c'è uno spazio libero da cliccare anche nel pomeriggio", async () => {
    const p = await api.getPreferences();
    vi.spyOn(api, "getPreferences").mockResolvedValue({ ...p, openingHours: { open: 540, close: 1080, breakStart: null, breakEnd: null } });
    vi.spyOn(api, "listAppointments").mockResolvedValue([]);
    const user = userEvent.setup();
    render(<AgendaScreen onOpenPatient={() => {}} />);
    await user.click(await screen.findByRole("button", { name: "Giorno dopo" }));
    await screen.findByRole("region", { name: "Pomeriggio" });
    expect(half("Mattina").getByRole("button").textContent).toBe("Libero 09:00–13:00 · 4 hFissa");
    expect(half("Pomeriggio").getByRole("button").textContent).toBe("Libero 13:00–18:00 · 5 hFissa");
  });

  it("un clic apre i dettagli: telefono del genitore, allergie e scheda", async () => {
    vi.spyOn(api, "listAppointments").mockResolvedValue(
      (await api.listAppointments(todayIso())).map((a) => (a.patientId === "p4" ? { ...a, allergies: "Lattice" } : a)),
    );
    const opened = vi.fn();
    const user = await open(opened);
    await user.click(await event(/15:30–16:15 · Romano/));
    expect(chosen().getByRole("heading", { name: /^Romano Francesca · 30\/01\/2011 \(\d+ anni\)$/ })).toBeTruthy();
    expect(chosen().getByRole("button", { name: /347 765 4321/ })).toBeTruthy();
    expect(chosen().getByText("Lattice", { exact: false })).toBeTruthy();
    await user.click(chosen().getByRole("button", { name: "Apri scheda" }));
    expect(opened).toHaveBeenCalledWith("p4");
  });

  it("sposta solo quell'appuntamento, avvisa se si sovrappone, lo elimina", async () => {
    const x = await api.addAppointment({ patientId: null, label: "Fornitore", day: todayIso(), startMin: 900, durationMin: 30, reason: "" });
    const user = userEvent.setup();
    render(<AgendaScreen onOpenPatient={() => {}} />);
    await user.click(await event(/15:00–15:30 · Fornitore/));
    await user.click(chosen().getByRole("button", { name: "Posticipa di 15 minuti" }));
    expect(await screen.findByText("Fornitore spostato alle 15:15. Ora si sovrappone a 15:30 Romano Francesca.")).toBeTruthy();
    expect(chosen().getByText("Si sovrappone a 15:30 Romano Francesca")).toBeTruthy();
    await user.click(chosen().getByRole("button", { name: "Anticipa di 30 minuti" }));
    expect(await screen.findByText("Fornitore spostato alle 14:45.")).toBeTruthy();

    await user.click(chosen().getByRole("button", { name: "Elimina" }));
    await user.click(chosen().getByRole("button", { name: "Elimina" })); // la conferma
    await waitFor(() => expect(screen.queryByRole("button", { name: /Fornitore/ })).toBeNull());
    expect((await api.listAppointments(todayIso())).some((a) => a.id === x.id)).toBe(false);
  });

  it("uno spazio libero apre il modulo con quell'ora; senza scheda basta un nome", async () => {
    const user = await open();
    await user.click(screen.getByRole("button", { name: "Giorno dopo" }));
    await user.click(await screen.findByRole("button", { name: /^Libero 14:00–19:00/ }));
    const dialog = screen.getByRole("dialog");
    expect((within(dialog).getByLabelText("Ora") as HTMLInputElement).value).toBe("14:00");
    await user.click(within(dialog).getByRole("button", { name: "Fissa appuntamento" }));
    expect(within(dialog).getByRole("alert").textContent).toMatch(/Scegli il paziente/);

    await user.click(within(dialog).getByLabelText("Senza scheda"));
    await user.type(within(dialog).getByLabelText("Nome o impegno"), "Anna, tel. 333");
    await user.click(within(dialog).getByRole("button", { name: "Fissa appuntamento" }));
    const anna = await event(/14:00–14:30 · Anna/);
    expect(await screen.findByRole("button", { name: /^Libero 14:30–19:00/ })).toBeTruthy();
    await user.click(anna);
    // domani non si può dire che è venuta o che è mancata
    const states = within(chosen().getByRole("group", { name: "Stato" }));
    expect((states.getAllByRole("button") as HTMLButtonElement[]).filter((b) => b.disabled).map((b) => b.textContent)).toEqual(["Completato", "Assente"]);
    await user.click(states.getByRole("button", { name: "Annullato" }));
    await event(/Anna, tel. 333 · Annullato/);
    expect(screen.getByRole("button", { name: /^Libero 14:00–19:00/ })).toBeTruthy(); // lo spazio è tornato libero
  });

  it("settimana: si fissa da una casella con una durata a scelta, si sposta e si apre il giorno", async () => {
    const user = await open();
    await user.click(screen.getByRole("button", { name: "Settimana" }));
    await user.click(screen.getByRole("button", { name: "Settimana dopo" }));
    const tuesday = weekOf(addDays(todayIso(), 7))[1];
    await user.click(await screen.findByRole("button", { name: `Fissa ${formatDay(tuesday)}, 15:00` }));

    const dialog = screen.getByRole("dialog");
    await user.click(within(dialog).getByLabelText("Senza scheda"));
    await user.type(within(dialog).getByLabelText("Nome o impegno"), "Corso");
    await user.selectOptions(within(dialog).getByLabelText("Durata"), "Personalizzata…");
    const minutes = within(dialog).getByLabelText("Durata in minuti");
    await user.clear(minutes);
    await user.type(minutes, "3");
    await user.click(within(dialog).getByRole("button", { name: "Fissa appuntamento" }));
    expect(within(dialog).getByRole("alert").textContent).toMatch(/da 5 a 720/);
    await user.clear(minutes);
    await user.type(minutes, "100");
    await user.click(within(dialog).getByRole("button", { name: "Fissa appuntamento" }));

    await user.click(await screen.findByRole("button", { name: `${formatDay(tuesday)}, 15:00–16:40 · Corso` }));
    const panel = screen.getByRole("dialog");
    expect(document.activeElement?.textContent).toBe("Chiudi");
    await user.click(within(panel).getByRole("button", { name: "Posticipa di 30 minuti" }));
    expect(await within(panel).findByText(/15:30–17:10/)).toBeTruthy();

    // modificandolo si ritrova la durata scritta a mano
    await user.click(within(panel).getByRole("button", { name: "Modifica" }));
    expect((screen.getByLabelText("Durata in minuti") as HTMLInputElement).value).toBe("100");
    await user.click(screen.getByRole("button", { name: "Annulla" }));

    await user.click(screen.getByRole("button", { name: `Apri ${formatDay(tuesday)}` }));
    await waitFor(() => expect(half("Pomeriggio").getByRole("button", { name: /15:30–17:10 · Corso/ })).toBeTruthy());
    expect(screen.getByRole("button", { name: "Giorno" }).getAttribute("aria-pressed")).toBe("true");
  });

  it("il richiamo lascia il posto all'appuntamento, e torna se viene annullato", async () => {
    const waiting = async () => (await api.listRecalls()).some((r) => r.patientId === "p2");
    expect(await waiting()).toBe(true);
    const a = await api.addAppointment({ patientId: "p2", label: "", day: addDays(todayIso(), 3), startMin: 600, durationMin: 30, reason: "" });
    expect(await waiting()).toBe(false);
    expect((await api.getPatient("p2")).summary.nextAppointment).toEqual({ day: addDays(todayIso(), 3), startMin: 600 });
    await api.setAppointmentStatus(a.id, "annullato");
    expect(await waiting()).toBe(true);
  });
});
