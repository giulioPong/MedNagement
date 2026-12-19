import { describe, expect, it } from "vitest";
import { addDays, dayRows, formatDuration, formatTime, freeFrom, freeSlots, overlapsOf, parseTime } from "./agenda";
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

  it("righe in ordine, a parità prima l'appuntamento annullato e poi il suo spazio", () => {
    expect(dayRows([appt(540, 240, "annullato")], HOURS, 0).map((r) => r.kind)).toEqual(["appointment", "free", "break", "free"]);
  });

  it("sovrapposizioni: chi confina non conta, sé stesso nemmeno", () => {
    const list = [appt(540, 30), appt(570, 30), appt(580, 30, "annullato")];
    expect(overlapsOf(list, { startMin: 600, durationMin: 30 })).toEqual([]);
    expect(overlapsOf(list, { id: "540", startMin: 555, durationMin: 30 }).map((a) => a.id)).toEqual(["570"]);
  });

  it("giorni a cavallo di mesi e ora legale", () => {
    expect([addDays("2026-12-31", 1), addDays("2027-03-01", -1), addDays("2026-03-28", 1), addDays("2026-03-29", 1)]).toEqual([
      "2027-01-01", "2027-02-28", "2026-03-29", "2026-03-30",
    ]);
  });
});
