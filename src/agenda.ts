// Conti dell'agenda: orari in minuti dalla mezzanotte, spazi liberi e sovrapposizioni.

import type { Appointment, AppointmentInput, AppointmentStatus, OpeningHours } from "./api/types";

export const STATUS_LABELS: Record<AppointmentStatus, string> = {
  fissato: "Fissato",
  completato: "Completato",
  annullato: "Annullato",
  assente: "Assente",
};

/** Sotto questa durata uno spazio tra due appuntamenti non si propone. */
const MIN_FREE = 15;
export const DEFAULT_DURATION = 30;

/** `570` → `09:30`. */
export function formatTime(min: number): string {
  return `${String(Math.floor(min / 60)).padStart(2, "0")}:${String(min % 60).padStart(2, "0")}`;
}

/** `90` → `1 h 30 min`. */
export function formatDuration(min: number): string {
  const h = Math.floor(min / 60);
  const m = min % 60;
  return [h > 0 && `${h} h`, (m > 0 || h === 0) && `${m} min`].filter(Boolean).join(" ");
}

/** `9`, `930`, `9.30`, `09:30` → minuti dalla mezzanotte; `null` se non è un orario. */
export function parseTime(text: string): number | null {
  const t = text.trim();
  const m = /^(\d{1,2})(?:[:.,](\d{2}))?$/.exec(t) ?? /^(\d{1,2})(\d{2})$/.exec(t);
  if (!m) return null;
  const [h, min] = [Number(m[1]), Number(m[2] ?? 0)];
  return h <= 23 && min <= 59 ? h * 60 + min : null;
}

/** Occupa la poltrona: annullati e assenti hanno liberato il loro spazio. */
export function isBusy(a: Pick<Appointment, "status">): boolean {
  return a.status === "fissato" || a.status === "completato";
}

/** Appuntamenti con cui si sovrapporrebbe; `id` è il suo, da non contare. */
export function overlapsOf(list: Appointment[], at: { id?: string; startMin: number; durationMin: number }): Appointment[] {
  return list.filter(
    (a) => a.id !== at.id && isBusy(a) && a.startMin < at.startMin + at.durationMin && at.startMin < a.startMin + a.durationMin,
  );
}

/** "09:00 Rossi Mario, 09:15 Verdi Anna": con chi si sovrappone. */
export function overlapText(list: Appointment[]): string {
  return list.map((a) => `${formatTime(a.startMin)} ${a.name}`).join(", ");
}

/** Spazi liberi nell'orario dello studio, pausa esclusa, da `from` in poi. */
export function freeSlots(list: Appointment[], h: OpeningHours, from = 0): { start: number; end: number }[] {
  const windows =
    h.breakStart !== null && h.breakEnd !== null
      ? [
          [h.open, h.breakStart],
          [h.breakEnd, h.close],
        ]
      : [[h.open, h.close]];
  const busy = list.filter(isBusy).sort((a, b) => a.startMin - b.startMin);
  const out: { start: number; end: number }[] = [];
  for (const [open, close] of windows) {
    let cursor = Math.max(open, from);
    for (const a of busy) {
      if (a.startMin >= close) break;
      if (a.startMin - cursor >= MIN_FREE) out.push({ start: cursor, end: a.startMin });
      cursor = Math.max(cursor, a.startMin + a.durationMin);
    }
    if (close - cursor >= MIN_FREE) out.push({ start: cursor, end: close });
  }
  return out;
}

export type DayRow =
  | { kind: "appointment"; start: number; appointment: Appointment }
  | { kind: "free"; start: number; end: number }
  | { kind: "break"; start: number; end: number };

/** Righe della giornata in ordine di orario: appuntamenti, spazi liberi e pausa. */
export function dayRows(list: Appointment[], h: OpeningHours, from: number): DayRow[] {
  const rows: DayRow[] = [
    ...list.map((appointment): DayRow => ({ kind: "appointment", start: appointment.startMin, appointment })),
    ...freeSlots(list, h, from).map((s): DayRow => ({ kind: "free", ...s })),
  ];
  if (h.breakStart !== null && h.breakEnd !== null) rows.push({ kind: "break", start: h.breakStart, end: h.breakEnd });
  return rows.sort((a, b) => a.start - b.start); // stabile: a parità prima gli appuntamenti
}

/** Da che ora proporre spazi liberi: tutto il giorno se è futuro, dal prossimo quarto d'ora se è oggi. */
export function freeFrom(day: string, today: string, now: Date): number {
  if (day !== today) return day > today ? 0 : 24 * 60;
  return Math.ceil((now.getHours() * 60 + now.getMinutes()) / 15) * 15;
}

/** `2026-12-19` più `n` giorni. */
export function addDays(iso: string, n: number): string {
  const [y, m, d] = iso.split("-").map(Number);
  return new Date(Date.UTC(y, m - 1, d + n)).toISOString().slice(0, 10);
}

const longDay = new Intl.DateTimeFormat("it-IT", { weekday: "long", day: "numeric", month: "long", year: "numeric" });

/** `2026-12-19` → `sabato 19 dicembre 2026`. */
export function formatDay(iso: string): string {
  const [y, m, d] = iso.split("-").map(Number);
  return longDay.format(new Date(y, m - 1, d));
}

/** Dati da rimandare a Rust per cambiare un appuntamento esistente. */
export function inputOf(a: Appointment): AppointmentInput {
  return { patientId: a.patientId, label: a.patientId ? "" : a.name, day: a.day, startMin: a.startMin, durationMin: a.durationMin, reason: a.reason };
}
