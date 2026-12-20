// Conti dell'agenda: orari in minuti dalla mezzanotte, spazi liberi e sovrapposizioni.

import type { Appointment, AppointmentInput, AppointmentStatus, OpeningHours } from "./api/types";

export const STATUS_LABELS: Record<AppointmentStatus, string> = {
  fissato: "Fissato",
  completato: "Completato",
  annullato: "Annullato",
  assente: "Assente",
};

/** Sotto questa durata uno spazio tra due appuntamenti non si propone. */
export const MIN_FREE = 15;
export const DEFAULT_DURATION = 30;
/** Limiti della durata, come in `db::appointments`. */
export const MIN_DURATION = 5;
export const MAX_DURATION = 720;

/** `570` → `09:30`. */
export function formatTime(min: number): string {
  return `${String(Math.floor(min / 60)).padStart(2, "0")}:${String(min % 60).padStart(2, "0")}`;
}

/** `09:30–10:15`. */
export function formatRange(a: { startMin: number; durationMin: number }): string {
  return `${formatTime(a.startMin)}–${formatTime(a.startMin + a.durationMin)}`;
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

/** Da che ora proporre spazi liberi: tutto il giorno se è futuro, dal prossimo quarto d'ora se è oggi. */
export function freeFrom(day: string, today: string, now: Date): number {
  if (day !== today) return day > today ? 0 : 24 * 60;
  return Math.ceil((now.getHours() * 60 + now.getMinutes()) / 15) * 15;
}

/** Giorni in cui cercare il primo spazio libero per un appuntamento nuovo. */
export const SEARCH_DAYS = 14;

/**
 * Primo spazio libero per un appuntamento di `durationMin`, da adesso in poi: `days` sono i
 * giorni in ordine, da oggi, con i loro appuntamenti. `null` se in quei giorni non c'è posto.
 */
export function firstFree(
  days: { day: string; list: Appointment[] }[], h: OpeningHours, today: string, now: Date, durationMin = DEFAULT_DURATION,
): { day: string; startMin: number } | null {
  for (const { day, list } of days) {
    const slot = freeSlots(list, h, freeFrom(day, today, now)).find((s) => s.end - s.start >= durationMin);
    if (slot) return { day, startMin: slot.start };
  }
  return null;
}

/** `2026-12-19` più `n` giorni. */
export function addDays(iso: string, n: number): string {
  const [y, m, d] = iso.split("-").map(Number);
  return new Date(Date.UTC(y, m - 1, d + n)).toISOString().slice(0, 10);
}

/** I sette giorni della settimana di `iso`, dal lunedì. */
export function weekOf(iso: string): string[] {
  const [y, m, d] = iso.split("-").map(Number);
  const sinceMonday = (new Date(Date.UTC(y, m - 1, d)).getUTCDay() + 6) % 7;
  return Array.from({ length: 7 }, (_, i) => addDays(iso, i - sinceMonday));
}

/** Ore intere mostrate nella settimana: l'orario dello studio, allargato se c'è un impegno fuori. */
export function weekSpan(list: Appointment[], h: OpeningHours): { start: number; end: number } {
  const start = Math.min(h.open, ...list.map((a) => a.startMin));
  const end = Math.max(h.close, ...list.map((a) => a.startMin + a.durationMin));
  return { start: Math.floor(start / 60) * 60, end: Math.ceil(end / 60) * 60 };
}

/** A quest'ora lo studio è aperto, pausa esclusa. */
export function isOpen(h: OpeningHours, min: number): boolean {
  const onBreak = h.breakStart !== null && h.breakEnd !== null && min >= h.breakStart && min < h.breakEnd;
  return min >= h.open && min < h.close && !onBreak;
}

/** Posti affiancati per un giorno: chi si tocca nello stesso momento divide la larghezza. */
export function layoutDay(list: Appointment[]): { appointment: Appointment; lane: number; lanes: number }[] {
  const out: { appointment: Appointment; lane: number; lanes: number }[] = [];
  let group: typeof out = [];
  let ends: number[] = []; // fine dell'ultimo impegno di ogni corsia del gruppo
  const close = () => {
    for (const x of group) x.lanes = ends.length;
    out.push(...group);
    group = [];
    ends = [];
  };
  for (const a of [...list].sort((x, y) => x.startMin - y.startMin || y.durationMin - x.durationMin)) {
    if (ends.every((e) => e <= a.startMin)) close();
    const free = ends.findIndex((e) => e <= a.startMin);
    const lane = free === -1 ? ends.length : free;
    ends[lane] = a.startMin + Math.max(a.durationMin, MIN_FREE); // i più corti si disegnano alti un quarto d'ora
    group.push({ appointment: a, lane, lanes: 1 });
  }
  close();
  return out;
}

const longDay = new Intl.DateTimeFormat("it-IT", { weekday: "long", day: "numeric", month: "long", year: "numeric" });

/** `2026-12-19` → `sabato 19 dicembre 2026`. */
export function formatDay(iso: string): string {
  const [y, m, d] = iso.split("-").map(Number);
  return longDay.format(new Date(y, m - 1, d));
}

const shortDay = new Intl.DateTimeFormat("it-IT", { weekday: "short" });

/** `2026-12-19` → `sab`. */
export function formatShortDay(iso: string): string {
  const [y, m, d] = iso.split("-").map(Number);
  return shortDay.format(new Date(y, m - 1, d));
}

/** `14 – 20 dicembre 2026`, `28 dicembre 2026 – 3 gennaio 2027`. */
export function formatWeek(days: string[]): string {
  const words = (iso: string) => formatDay(iso).split(" ").slice(1);
  const [a, b] = [words(days[0]), words(days[6])];
  const from = a[2] !== b[2] ? a : a[1] !== b[1] ? a.slice(0, 2) : a.slice(0, 1);
  return `${from.join(" ")} – ${b.join(" ")}`;
}

/** Dati da rimandare a Rust per cambiare un appuntamento esistente. */
export function inputOf(a: Appointment): AppointmentInput {
  return { patientId: a.patientId, label: a.patientId ? "" : a.name, day: a.day, startMin: a.startMin, durationMin: a.durationMin, reason: a.reason };
}
