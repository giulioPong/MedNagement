// Giornata di oggi nell'API simulata: Esposito 09:00 (completato), Rossini 10:00 per un'ora,
// "Mario" 11:30 (annullato), Romano 15:30 per 45 minuti.

import { act, cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { addDays } from "../agenda";
import { api } from "../api/commands";
import { todayIso } from "../dates";
import { TodayCard } from "./TodayCard";

beforeAll(async () => {
  await api.unlock("prova prova 123"); // password dell'archivio simulato
});
afterEach(() => vi.useRealTimers());

it("aperta a mezzanotte: passa agli impegni del giorno nuovo", async () => {
  const d = new Date();
  const list = vi.spyOn(api, "listAppointments");
  vi.useFakeTimers({ now: new Date(d.getFullYear(), d.getMonth(), d.getDate(), 23, 59, 30), shouldAdvanceTime: true });
  const [today, tomorrow] = [todayIso(), addDays(todayIso(), 1)];
  render(<TodayCard onAgenda={() => {}} />);
  await screen.findByRole("region", { name: "La giornata" });
  expect(list.mock.calls.map((c) => c[0])).toEqual([today, tomorrow]);
  list.mockClear();
  await act(() => vi.advanceTimersByTimeAsync(61_000));
  expect(list.mock.calls.map((c) => c[0])).toEqual([tomorrow, addDays(tomorrow, 1)]);
  list.mockRestore();
});

async function at(hour: number, minute = 0) {
  const d = new Date();
  vi.useFakeTimers({ toFake: ["Date"], now: new Date(d.getFullYear(), d.getMonth(), d.getDate(), hour, minute) });
  const [onAgenda, onOpenPatient] = [vi.fn(), vi.fn()];
  render(<TodayCard onAgenda={onAgenda} onOpenPatient={onOpenPatient} />);
  return { card: await screen.findByRole("region", { name: "La giornata" }), onAgenda, onOpenPatient };
}
const facts = (card: HTMLElement) => [...card.querySelectorAll(".today-facts li")].map((l) => l.textContent);

it("a metà giornata: il prossimo, a che punto si è, e un clic apre la scheda", async () => {
  const { card, onAgenda, onOpenPatient } = await at(14, 45);
  const user = userEvent.setup();
  expect(card.textContent).toContain("3 appuntamenti");
  expect(card.textContent).toContain("Prossimo, tra 45 min15:30 Romano Francesca");
  expect(facts(card)).toEqual(["1 da fare", "1 completato", "1 annullato o assente", "3 h 30 min liberi da adesso"]);
  expect(card.textContent).toContain("Un appuntamento passato è ancora “Fissato”"); // Rossini, senza esito
  await user.click(within(card).getByRole("button", { name: /Romano/ }));
  expect(onOpenPatient).toHaveBeenCalledWith("p4");
  await user.click(within(card).getByRole("button", { name: "Apri agenda" }));
  expect(onAgenda).toHaveBeenCalled();
});

it("durante un appuntamento dice adesso; la sera parla di domani", async () => {
  const first = await at(10, 20);
  expect(first.card.textContent).toContain("Adesso10:00 Rossini Luca");
  cleanup();
  await api.addAppointment({ patientId: null, label: "Fornitore", day: addDays(todayIso(), 1), startMin: 555, durationMin: 30, reason: "" });
  const { card } = await at(20);
  expect(card.textContent).toContain("Nessun altro appuntamento per oggi");
  expect(card.textContent).toContain("Domani: 1 appuntamento, il primo alle 09:15");
});
