// Formati per l'interfaccia (italiano).

import { isoToItalian } from "./dates";

const dateFmt = new Intl.DateTimeFormat("it-IT", { day: "numeric", month: "long", year: "numeric" });

/** `1958-03-14` → `14 marzo 1958`. */
export function formatDate(iso: string): string {
  const [y, m, d] = iso.slice(0, 10).split("-").map(Number);
  if (!y || !m || !d) return iso;
  return dateFmt.format(new Date(y, m - 1, d));
}

/** Età compiuta a oggi. */
export function ageFrom(iso: string, today = new Date()): number | null {
  const [y, m, d] = iso.slice(0, 10).split("-").map(Number);
  if (!y || !m || !d) return null;
  let age = today.getFullYear() - y;
  if (today.getMonth() + 1 < m || (today.getMonth() + 1 === m && today.getDate() < d)) age--;
  return age;
}

export function formatAge(iso: string): string {
  const a = ageFrom(iso);
  if (a === null) return "";
  return a === 1 ? "1 anno" : `${a} anni`;
}

/** `1958-03-14` → `14/03/1958 (68 anni)`: la sola età non distingue due omonimi. */
export function formatBirth(iso: string): string {
  const age = formatAge(iso);
  return `${isoToItalian(iso.slice(0, 10))}${age && ` (${age})`}`;
}

/** Chi è, dove c'è posto solo per un testo: `Rossi Mario · 14/03/1958 (68 anni)`. */
export function identityText(name: string, birthDate: string | null): string {
  return birthDate ? `${name} · ${formatBirth(birthDate)}` : name;
}

/** Lo stesso, da una scheda. */
export const patientIdentity = (p: { lastName: string; firstName: string; birthDate: string }) =>
  identityText(`${p.lastName} ${p.firstName}`, p.birthDate);

const dateTimeFmt = new Intl.DateTimeFormat("it-IT", {
  day: "numeric",
  month: "long",
  year: "numeric",
  hour: "2-digit",
  minute: "2-digit",
});

/** Millisecondi dal 1970 → `29 novembre 2026, 14:08` (ora locale). */
export function formatDateTime(ms: number): string {
  return dateTimeFmt.format(new Date(ms));
}

/** "adesso", "12 minuti fa", "3 ore fa", "ieri", "5 giorni fa". */
export function formatRelative(ms: number, now = Date.now()): string {
  const min = Math.max(0, Math.round((now - ms) / 60_000));
  if (min < 1) return "adesso";
  if (min < 60) return min === 1 ? "1 minuto fa" : `${min} minuti fa`;
  const h = Math.round(min / 60);
  if (h < 24) return h === 1 ? "1 ora fa" : `${h} ore fa`;
  const d = Math.round(h / 24);
  return d === 1 ? "ieri" : `${d} giorni fa`;
}

/** Durata arrotondata per una stima: "40 secondi", "12 minuti", "2 ore e 10 minuti". */
export function formatDuration(seconds: number): string {
  if (seconds < 60) return plural(Math.max(5, Math.ceil(seconds / 5) * 5), "secondo", "secondi");
  const min = Math.ceil(seconds / 60);
  if (min < 60) return plural(min, "minuto", "minuti");
  const total = Math.ceil(min / 10) * 10;
  const h = Math.floor(total / 60);
  const rest = total % 60;
  return rest === 0 ? plural(h, "ora", "ore") : `${plural(h, "ora", "ore")} e ${rest} minuti`;
}

const sizeFmt = new Intl.NumberFormat("it-IT", { maximumFractionDigits: 1 });

const countFmt = new Intl.NumberFormat("it-IT");

/** "1 paziente", "1.250 pazienti": numero con i separatori e parola al singolare o al plurale. */
export function plural(n: number, one: string, many: string): string {
  return `${countFmt.format(n)} ${n === 1 ? one : many}`;
}

export function formatBytes(n: number): string {
  if (n < 1024) return `${n} byte`;
  const units = ["KB", "MB", "GB", "TB"];
  let v = n / 1024;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${sizeFmt.format(v)} ${units[i]}`;
}
