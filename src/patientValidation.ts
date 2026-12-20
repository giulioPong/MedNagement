// Dati del modulo del paziente: controlli (gli stessi di Rust, per dirlo subito), calcolo del
// codice fiscale, dati da inviare e "modifiche non salvate". Niente React: si prova da sola
// (patientValidation.test.ts) e il modulo (screens/PatientForm.tsx) si occupa solo della UI.

import type { ArgsOf } from "./api/commandMap";
import type { Guardian, GuardianRole, Patient } from "./api/types";
import type { BirthPlace, Sex } from "./components/BirthFields";
import { isoToItalian } from "./dates";
import { computeFiscalCode, missingForFiscalCode, PLACE_CODE } from "./fiscalCode";

export interface PatientValues {
  lastName: string;
  firstName: string;
  /** ISO; `""` se vuota, `null` se il testo scritto non è una data valida. */
  birthDate: string | null;
  fiscalCode: string;
  phone: string;
  email: string;
  address: string;
  sex: Sex;
  birthPlace: BirthPlace;
  guardian: GuardianValues;
}

/** Genitore, tutore legale o amministratore di sostegno nel modulo (tutto vuoto = nessuno). */
export interface GuardianValues {
  role: GuardianRole;
  name: string;
  fiscalCode: string;
  phone: string;
  email: string;
}

/** Valori del modulo per il referente salvato (o vuoti, con "genitore" proposto). */
export function guardianValues(g: Guardian | null | undefined): GuardianValues {
  return { role: g?.role ?? "genitore", name: g?.name ?? "", fiscalCode: g?.fiscalCode ?? "", phone: g?.phone ?? "", email: g?.email ?? "" };
}

/** Qualcosa del referente è compilato. */
export const hasGuardian = (g: GuardianValues) => [g.name, g.fiscalCode, g.phone, g.email].some((x) => x.trim() !== "");

/** Valori del modulo per la scheda salvata (tutti vuoti per un paziente nuovo). */
export function patientValues(p: Patient | undefined): PatientValues {
  return {
    lastName: p?.lastName ?? "",
    firstName: p?.firstName ?? "",
    birthDate: p?.birthDate ?? "",
    fiscalCode: p?.fiscalCode ?? "",
    phone: p?.phone ?? "",
    email: p?.email ?? "",
    address: p?.address ?? "",
    sex: p?.sex ?? "",
    birthPlace: { name: p?.birthPlace ?? "", code: p?.birthPlaceCode ?? "" },
    guardian: guardianValues(p?.guardian),
  };
}

/** Campi confrontati quando la scheda è cambiata nel frattempo, con il nome da mostrare. */
export const PATIENT_FIELDS: [keyof PatientValues, string][] = [
  ["lastName", "Cognome"],
  ["firstName", "Nome"],
  ["birthDate", "Data di nascita"],
  ["sex", "Sesso"],
  ["birthPlace", "Luogo di nascita"],
  ["fiscalCode", "Codice fiscale"],
  ["phone", "Cellulare"],
  ["email", "Email"],
  ["address", "Indirizzo"],
  ["guardian", "Genitore o tutore"],
];

/** Un campo del modulo come testo: per confrontare due versioni e per mostrarle. */
export function patientFieldText(v: PatientValues, k: keyof PatientValues): string {
  switch (k) {
    case "birthPlace":
      return [collapse(v.birthPlace.name), v.birthPlace.code.trim().toUpperCase()].filter(Boolean).join(", ");
    case "guardian": {
      const g = v.guardian;
      if (!hasGuardian(g)) return "";
      return [collapse(g.name), g.role, normalizeFiscalCode(g.fiscalCode), g.phone.trim(), g.email.trim()].filter(Boolean).join(", ");
    }
    case "birthDate":
      return v.birthDate ? isoToItalian(v.birthDate) : "";
    case "fiscalCode":
      return normalizeFiscalCode(v.fiscalCode);
    default:
      return collapse(v[k]);
  }
}

export type FieldKey =
  | "lastName"
  | "firstName"
  | "birthDate"
  | "birthPlaceCode"
  | "fiscalCode"
  | "phone"
  | "email"
  | "address"
  | "guardianName"
  | "guardianFiscalCode"
  | "guardianPhone"
  | "guardianEmail";
export type FieldErrors = Partial<Record<FieldKey, string>>;

/** Campi nell'ordine in cui compaiono: il primo con un errore riceve il focus. */
export const FIELD_IDS: [FieldKey, string][] = [
  ["lastName", "pf-last"],
  ["firstName", "pf-first"],
  ["birthDate", "pf-birth"],
  ["birthPlaceCode", "pf-place-code"],
  ["fiscalCode", "pf-cf"],
  ["phone", "pf-phone"],
  ["email", "pf-email"],
  ["address", "pf-address"],
  ["guardianName", "pf-g-name"],
  ["guardianFiscalCode", "pf-g-cf"],
  ["guardianPhone", "pf-g-phone"],
  ["guardianEmail", "pf-g-email"],
];

/** Dati per il calcolo del codice fiscale. */
export function fiscalCodeInput(v: PatientValues) {
  return {
    lastName: v.lastName,
    firstName: v.firstName,
    birthDate: v.birthDate ?? "",
    sex: v.sex || undefined,
    placeCode: v.birthPlace.code,
  };
}

/** Codice fiscale calcolato dai dati del modulo, o `null` se ne manca qualcuno. */
export function computedFiscalCode(v: PatientValues): string | null {
  const input = fiscalCodeInput(v);
  return missingForFiscalCode(input).length === 0 ? computeFiscalCode(input as Parameters<typeof computeFiscalCode>[0]) : null;
}

/** Codice fiscale come lo salva Rust: senza spazi, maiuscolo. */
export const normalizeFiscalCode = (raw: string) => raw.replace(/\s+/g, "").toUpperCase();

/** Stessi controlli di Rust (`normalize_contacts`). */
export function phoneError(raw: string): string | null {
  const p = raw.trim();
  if (!p) return null;
  const digits = p.replace(/\D/g, "").length;
  if (!/^\+?[0-9 ()./-]+$/.test(p) || digits < 6 || digits > 15) return "Il numero di cellulare non è valido.";
  return null;
}

export function emailError(raw: string): string | null {
  const e = raw.trim();
  if (!e) return null;
  if (!/^[^\s@]+@[^\s@.][^\s@]*\.[^\s@]*[^\s@.]$/.test(e)) return "L'indirizzo email non è valido.";
  return null;
}

const collapse = (s: string) => s.replace(/\s+/g, " ").trim();

/** Tutti gli errori del modulo insieme, campo per campo (stessi controlli di Rust). */
export function validatePatient(v: PatientValues): FieldErrors {
  const e: FieldErrors = {};
  if (!v.lastName.trim()) e.lastName = "Scrivi il cognome.";
  if (!v.firstName.trim()) e.firstName = "Scrivi il nome.";
  if (v.birthDate === "") e.birthDate = "Indica la data di nascita.";
  // data scritta ma non valida: il messaggio preciso lo mostra il campo stesso
  else if (v.birthDate === null) e.birthDate = "La data di nascita non è valida: scrivila come gg/mm/aaaa.";
  const placeCode = v.birthPlace.code.trim().toUpperCase();
  if (placeCode && !PLACE_CODE.test(placeCode)) e.birthPlaceCode = "Una lettera e tre cifre (es. Z112).";
  const cf = normalizeFiscalCode(v.fiscalCode);
  if (cf && !/^[A-Z0-9]{16}$/.test(cf)) e.fiscalCode = "Il codice fiscale deve avere 16 lettere e cifre.";
  const phone = phoneError(v.phone);
  if (phone) e.phone = phone;
  const email = emailError(v.email);
  if (email) e.email = email;
  const address = collapse(v.address);
  if (address && address.length < 3) e.address = "L'indirizzo è troppo corto.";
  const g = v.guardian;
  if (hasGuardian(g)) {
    if (!g.name.trim()) e.guardianName = "Scrivi cognome e nome del genitore o tutore.";
    const gcf = normalizeFiscalCode(g.fiscalCode);
    if (gcf && !/^[A-Z0-9]{16}$/.test(gcf)) e.guardianFiscalCode = "Il codice fiscale deve avere 16 lettere e cifre.";
    const gp = phoneError(g.phone);
    if (gp) e.guardianPhone = gp;
    const ge = emailError(g.email);
    if (ge) e.guardianEmail = ge;
  }
  return e;
}

export type PatientInput = ArgsOf<"create_patient">;

/** Dati da inviare a Rust, ripuliti; `null` se il modulo ha errori. */
export function toPatientInput(v: PatientValues): PatientInput | null {
  if (Object.keys(validatePatient(v)).length > 0 || !v.birthDate) return null;
  return {
    firstName: v.firstName.trim(),
    lastName: v.lastName.trim(),
    birthDate: v.birthDate,
    fiscalCode: normalizeFiscalCode(v.fiscalCode) || null,
    phone: v.phone.trim() || null,
    email: v.email.trim() || null,
    address: collapse(v.address) || null,
    sex: v.sex || null,
    birthPlace: collapse(v.birthPlace.name) || null,
    birthPlaceCode: v.birthPlace.code.trim().toUpperCase() || null,
    guardian: hasGuardian(v.guardian)
      ? {
          role: v.guardian.role,
          name: collapse(v.guardian.name),
          fiscalCode: normalizeFiscalCode(v.guardian.fiscalCode) || null,
          phone: v.guardian.phone.trim() || null,
          email: v.guardian.email.trim() || null,
        }
      : null,
  };
}

/**
 * Modificato rispetto all'apertura? Il codice fiscale compilato in automatico non conta: non
 * l'ha scritto l'utente e si ricalcola uguale.
 */
export function isPatientDirty(initial: PatientValues, v: PatientValues, computed: string | null): boolean {
  const plain = (["lastName", "firstName", "birthDate", "phone", "email", "address", "sex"] as const).some((k) => initial[k] !== v[k]);
  const place = initial.birthPlace.name !== v.birthPlace.name || initial.birthPlace.code !== v.birthPlace.code;
  const g = (["role", "name", "fiscalCode", "phone", "email"] as const).some((k) => initial.guardian[k] !== v.guardian[k]);
  const cf = normalizeFiscalCode(v.fiscalCode);
  return plain || place || g || (cf !== normalizeFiscalCode(initial.fiscalCode) && cf !== computed);
}
