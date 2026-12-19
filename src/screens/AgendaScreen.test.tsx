// Agenda con l'API simulata (`api/mock.ts`): oggi Esposito 09:00 (completato), Rossini 10:00 per
// un'ora, "Mario" 11:30 (annullato), Romano 15:30 per 45 minuti.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { addDays, formatDay, weekOf } from "../agenda";
import { api } from "../api/commands";
import { todayIso } from "../dates";
import { AgendaScreen } from "./AgendaScreen";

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
  await screen.findByText(/^3 appuntamenti/);
  return user;
}
const row = (name: RegExp) => screen.getByText(name, { selector: ".agenda-name" }).closest("li")!;

describe("Agenda", () => {
  it("riepilogo con telefono del genitore, allergie e scheda", async () => {
    vi.spyOn(api, "listAppointments").mockResolvedValue(
      (await api.listAppointments(todayIso())).map((a) => (a.patientId === "p4" ? { ...a, allergies: "Lattice" } : a)),
    );
    const opened = vi.fn();
    const user = await open(opened);
    await user.click(within(row(/Romano/)).getByRole("button", { expanded: false }));
    expect(row(/Romano/).textContent).toContain("+39 347 765 4321");
    expect(within(row(/Romano/)).getByText("Lattice", { exact: false })).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Apri scheda" }));
    expect(opened).toHaveBeenCalledWith("p4");
  });

  it("sposta solo quell'appuntamento e avvisa se si sovrappone", async () => {
    const user = await open();
    const x = await api.addAppointment({ patientId: null, label: "Fornitore", day: todayIso(), startMin: 900, durationMin: 30, reason: "" });
    await user.click(screen.getByRole("button", { name: "Giorno dopo ›" }));
    await user.click(screen.getByRole("button", { name: "Oggi" }));
    await user.click(await screen.findByRole("button", { name: "Sposta Fornitore di 15 minuti più tardi" }));
    expect(await screen.findByText("Fornitore spostato alle 15:15. Ora si sovrappone a 15:30 Romano Francesca.")).toBeTruthy();
    expect(within(row(/Romano/)).getByText(/Si sovrappone a 15:15 Fornitore/)).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Sposta Fornitore di 30 minuti prima" }));
    expect(await screen.findByText("Fornitore spostato alle 14:45.")).toBeTruthy();

    await user.click(within(row(/Fornitore/)).getByRole("button", { expanded: false }));
    await user.click(screen.getByRole("button", { name: "Elimina" }));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Elimina" }));
    await waitFor(() => expect(screen.queryByText("Fornitore", { selector: ".agenda-name" })).toBeNull());
    expect((await api.listAppointments(todayIso())).some((a) => a.id === x.id)).toBe(false);
  });

  it("uno spazio libero apre il modulo con quell'ora; senza scheda basta un nome", async () => {
    const user = await open();
    await user.click(screen.getByRole("button", { name: "Giorno dopo ›" }));
    await user.click(await screen.findByRole("button", { name: /^14:00–19:00/ }));
    const dialog = screen.getByRole("dialog");
    expect((within(dialog).getByLabelText("Ora") as HTMLInputElement).value).toBe("14:00");
    await user.click(within(dialog).getByRole("button", { name: "Fissa appuntamento" }));
    expect(within(dialog).getByRole("alert").textContent).toMatch(/Scegli il paziente/);

    await user.click(within(dialog).getByLabelText("Senza scheda"));
    await user.type(within(dialog).getByLabelText("Nome o impegno"), "Anna, tel. 333");
    await user.click(within(dialog).getByRole("button", { name: "Fissa appuntamento" }));
    await waitFor(() => expect(row(/Anna/)).toBeTruthy());
    // domani non si può dire che è venuta o che è mancata
    const status = within(row(/Anna/)).getByRole("combobox");
    expect(within(status).getAllByRole("option").filter((o) => (o as HTMLOptionElement).disabled).map((o) => o.textContent)).toEqual(["Completato", "Assente"]);
    await user.selectOptions(status, "annullato");
    await waitFor(() => expect(row(/Anna/).className).toContain("annullato"));
    expect(screen.getByRole("button", { name: /^14:00–19:00/ })).toBeTruthy(); // lo spazio è tornato libero
  });

  it("settimana: si fissa da una casella con una durata a scelta, si sposta e si apre il giorno", async () => {
    const user = await open();
    await user.click(screen.getByRole("button", { name: "Settimana" }));
    await user.click(screen.getByRole("button", { name: "Settimana dopo ›" }));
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
    await user.click(within(panel).getByRole("button", { name: "Sposta Corso di 30 minuti più tardi" }));
    expect(await within(panel).findByText("15:30")).toBeTruthy();

    // modificandolo si ritrova la durata scritta a mano
    await user.click(within(panel).getByRole("button", { name: "Modifica" }));
    expect((screen.getByLabelText("Durata in minuti") as HTMLInputElement).value).toBe("100");
    await user.click(screen.getByRole("button", { name: "Annulla" }));

    await user.click(screen.getByRole("button", { name: `Apri ${formatDay(tuesday)}` }));
    expect(await screen.findByText("Corso", { selector: ".agenda-name" })).toBeTruthy();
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
