import { describe, expect, it } from "vitest";
import { addDays, firstFree, formatDuration, formatTime, formatWeek, freeFrom, freeSlots, isOpen, layoutDay, overlapsOf, parseTime, weekOf, weekSpan } from "./agenda";
import type { Appointment, AppointmentStatus } from "./api/types";

const HOURS = { open: 540, close: 1140, breakStart: 780, breakEnd: 840 };
const appt = (startMin: number, durationMin: number, status: AppointmentStatus = "fissato"): Appointment => ({
  id: `${startMin}`, patientId: null, name: "x", birthDate: null, phone: null, allergies: null, day: "2026-12-21", startMin, durationMin, reason: "", status,
});
const slots = (list: Appointment[], from = 0) => freeSlots(list, HOURS, from).map((s) => `${formatTime(s.start)}-${formatTime(s.end)}`);

describe("agenda", () => {
  it("orari scritti in modi diversi", () => {
    expect(["9", "930", "0930", "9.30", "9:30", " 09:30 ", "0:00", "23:59"].map(parseTime)).toEqual([540, 570, 570, 570, 570, 570, 0, 1439]);
    expect(["", "24:00", "9:60", "9:3", "abc", "12345"].map(parseTime)).toEqual([null, null, null, null, null, null]);
    expect([15, 60, 90].map(formatDuration)).toEqual(["15 min", "1 h", "1 h 30 min"]);
  });

  it("spazi liberi: orario e pausa, annullati e assenti non occupano", () => {
    expect(slots([])).toEqual(["09:00-13:00", "14:00-19:00"]);
    expect(slots([appt(540, 30), appt(600, 60), appt(700, 30, "annullato"), appt(720, 30, "assente")])).toEqual([
      "09:30-10:00", "11:00-13:00", "14:00-19:00",
    ]);
    // sovrapposti, a cavallo della pausa, prima dell'apertura; i buchi sotto i 15 minuti non contano
    expect(slots([appt(500, 50), appt(560, 120), appt(600, 30), appt(760, 100), appt(870, 270)])).toEqual(["11:20-12:40"]);
    expect(slots([appt(600, 30)], 620)).toEqual(["10:30-13:00", "14:00-19:00"]);
    expect(freeSlots([], { open: 540, close: 780, breakStart: null, breakEnd: null })).toEqual([{ start: 540, end: 780 }]);
  });

  it("spazi liberi solo da adesso in poi", () => {
    const now = new Date(2026, 11, 21, 10, 7);
    expect(freeFrom("2026-12-21", "2026-12-21", now)).toBe(615);
    expect(freeFrom("2026-12-22", "2026-12-21", now)).toBe(0);
    expect(slots([], freeFrom("2026-12-20", "2026-12-21", now))).toEqual([]);
  });

  it("sovrapposizioni: chi confina non conta, sé stesso nemmeno", () => {
    const list = [appt(540, 30), appt(570, 30), appt(580, 30, "annullato")];
    expect(overlapsOf(list, { startMin: 600, durationMin: 30 })).toEqual([]);
    expect(overlapsOf(list, { id: "540", startMin: 555, durationMin: 30 }).map((a) => a.id)).toEqual(["570"]);
  });

  it("settimana dal lunedì, anche a cavallo dell'anno", () => {
    const days = weekOf("2027-01-03"); // domenica
    expect([days[0], days[6]]).toEqual(["2026-12-28", "2027-01-03"]);
    expect(weekOf("2026-12-28")).toEqual(days);
    expect([days, weekOf("2026-12-19"), weekOf("2026-12-01")].map(formatWeek)).toEqual([
      "28 dicembre 2026 – 3 gennaio 2027", "14 – 20 dicembre 2026", "30 novembre – 6 dicembre 2026",
    ]);
  });

  it("ore mostrate: si allargano per un impegno fuori orario", () => {
    expect(weekSpan([], HOURS)).toEqual({ start: 540, end: 1140 });
    expect(weekSpan([appt(470, 30), appt(1130, 45)], HOURS)).toEqual({ start: 420, end: 1200 });
    expect([510, 540, 780, 840, 1140].map((m) => isOpen(HOURS, m))).toEqual([false, true, false, true, false]);
  });

  it("chi si sovrappone sta affiancato, gli altri a tutta larghezza", () => {
    const list = [appt(540, 60), appt(555, 30), appt(585, 30), appt(615, 30), appt(700, 5), appt(706, 30)];
    expect(layoutDay(list).map((x) => [x.appointment.startMin, x.lane, x.lanes])).toEqual([
      [540, 0, 2], [555, 1, 2], [585, 1, 2], [615, 0, 1], [700, 0, 2], [706, 1, 2],
    ]);
  });

  it("giorni a cavallo di mesi e ora legale", () => {
    expect([addDays("2026-12-31", 1), addDays("2027-03-01", -1), addDays("2026-03-28", 1), addDays("2026-03-29", 1)]).toEqual([
      "2027-01-01", "2027-02-28", "2026-03-29", "2026-03-30",
    ]);
  });

  it("appuntamento nuovo: il primo spazio libero da adesso, mai un'ora passata", () => {
    const at = (h: number, m = 0) => new Date(2026, 11, 21, h, m);
    const days = (...lists: Appointment[][]) => lists.map((list, i) => ({ day: addDays("2026-12-21", i), list }));
    // alle 10:05 di oggi: dal prossimo quarto d'ora
    expect(firstFree(days([]), HOURS, "2026-12-21", at(10, 5))).toEqual({ day: "2026-12-21", startMin: 615 });
    // occupato fino alle 11, poi un buco di 20 minuti (troppo corto per 30), poi libero
    expect(firstFree(days([appt(615, 45), appt(680, 40)]), HOURS, "2026-12-21", at(10, 5))).toEqual({ day: "2026-12-21", startMin: 720 });
    // oggi è già chiuso: domani all'apertura
    expect(firstFree(days([], []), HOURS, "2026-12-21", at(19, 30))).toEqual({ day: "2026-12-22", startMin: 540 });
    // nessun posto nei giorni guardati
    expect(firstFree(days([appt(540, 600)]), HOURS, "2026-12-21", at(8))).toBeNull();
  });
});
