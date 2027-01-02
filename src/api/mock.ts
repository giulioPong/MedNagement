// API simulata, SOLO per `npm run dev` aperto in un browser e per la demo pubblica
// (`npm run build:demo`): permette di vedere e provare le schermate senza Tauri. Dati inventati,
// nulla viene salvato. Non entra nella build dell'app (viene importata dinamicamente solo con
// `import.meta.env.DEV || __DEMO__`).
//
// Password dell'archivio simulato: "prova prova 123" (nella demo quella di demo.ts). Nell'indirizzo: `?nuovo` parte da un
// archivio da creare, `?audit` simula il registro alterato.

import { version } from "../../package.json";
import type { ArgsOf, Command, RetOf } from "./commandMap";
import type { Appointment, AppointmentInput, ClinicalSummary, CommandError, DocumentInfo, Guardian, GuardianInput, NoteInput, Patient, PatientFilters, PatientNote, PhoneEnd, PhoneStatus, Preferences, PrintTemplates, RestoreReport } from "./types";
import { DEMO_PASSWORD, DEMO_STUDIO_NAME } from "../demo";
import { buildDemoCases } from "./demoCases";
import { DEMO_XRAY } from "./demoXray";
import { isTooth } from "../teeth";
import { lastVisitOf, toTreatOf } from "../components/ClinicalSummaryLine";
import { todayIso } from "../dates";
import { ageFrom } from "../format";

const MOCK_PASSWORD = __DEMO__ ? DEMO_PASSWORD : "prova prova 123";
// Cercata da sito.yml per controllare che questo file non finisca nella build dell'app.
const MOCK_RECOVERY_KEY = "ABCD-EFGH-JKMN-PQRS-TVWX-YZ01-2345-6789";
const params = new URLSearchParams(location.search);
const state = { initialized: !params.has("nuovo"), unlocked: false, failures: 0 };

const now = new Date().toISOString();
/** Come `next_version` in Rust: mai due volte la stessa. */
let lastVersion = 0;
const nextVersion = () => new Date((lastVersion = Math.max(Date.now(), lastVersion + 1))).toISOString();
const stale = (): never => fail("STALE_DATA", "Questi dati sono stati cambiati nel frattempo, dal computer o dal telefono.");

const emptyAnamnesis = (): Patient["anamnesis"] => ({ allergies: "", conditions: "", medications: "", clinicalNotes: "", updatedAt: null });
/** Il riassunto si calcola a ogni lettura, come in Rust. */
type MockPatient = Omit<Patient, "summary">;
const patients: MockPatient[] = [
  { id: "p1", firstName: "Mario", lastName: "Rossi", birthDate: "1958-03-14", fiscalCode: "RSSMRA58C14H501X", createdAt: now, updatedAt: now, dataVersion: null, inTrash: false, phone: null, email: null, address: null, sex: null, birthPlace: null, birthPlaceCode: null, guardian: null, anamnesis: emptyAnamnesis(), chart: [], privacy: { signedOn: null, documentId: null } },
  { id: "p2", firstName: "Maria Grazia", lastName: "De Luca", birthDate: "1972-11-02", fiscalCode: "DLCMGR72S42F839K", createdAt: now, updatedAt: now, dataVersion: null, inTrash: false, phone: null, email: null, address: null, sex: null, birthPlace: null, birthPlaceCode: null, guardian: null, anamnesis: emptyAnamnesis(), chart: [], privacy: { signedOn: null, documentId: null } },
  { id: "p3", firstName: "Giovanni", lastName: "Esposito", birthDate: "1990-06-21", fiscalCode: null, createdAt: now, updatedAt: now, dataVersion: null, inTrash: false, phone: null, email: null, address: null, sex: null, birthPlace: null, birthPlaceCode: null, guardian: null, anamnesis: emptyAnamnesis(), chart: [], privacy: { signedOn: null, documentId: null } },
  { id: "p4", firstName: "Francesca", lastName: "Romano", birthDate: "2011-01-30", fiscalCode: null, createdAt: now, updatedAt: now, dataVersion: null, inTrash: false, phone: null, email: null, address: null, sex: null, birthPlace: null, birthPlaceCode: null, guardian: { role: "genitore", name: "Romano Paola", fiscalCode: null, phone: "+39 347 765 4321", email: null }, anamnesis: emptyAnamnesis(), chart: [], privacy: { signedOn: null, documentId: null } },
  { id: "p5", firstName: "Luca", lastName: "Rossini", birthDate: "1985-09-09", fiscalCode: null, createdAt: now, updatedAt: now, dataVersion: null, inTrash: false, phone: null, email: null, address: null, sex: null, birthPlace: null, birthPlaceCode: null, guardian: null, anamnesis: emptyAnamnesis(), chart: [], privacy: { signedOn: null, documentId: null } },
];

const doc = (id: string, patientId: string, name: string, mime: string, tag: DocumentInfo["categoryTag"], size: number, date: string): DocumentInfo => ({
  id, patientId, originalFilename: name, mimeType: mime, categoryTag: tag, sizeBytes: size, createdAt: date, deletedAt: null, teeth: [], rotation: 0,
});
const documents: DocumentInfo[] = [
  doc("d1", "p1", "Panoramica 2024.jpg", "image/jpeg", "Panoramica", 2_480_000, "2024-02-12T09:30:00Z"),
  doc("d2", "p1", "Endorale 36.png", "image/png", "Endorale", 640_000, "2024-05-03T10:10:00Z"),
  doc("d3", "p1", "Endorale 46 controllo.png", "image/png", "Endorale", 610_000, "2025-01-20T15:00:00Z"),
  doc("d4", "p1", "Consenso informato implantologia.pdf", "application/pdf", "Consenso", 182_000, "2025-01-20T15:05:00Z"),
  doc("d5", "p1", "Arcata superiore.stl", "model/stl", "Scan 3D", 48_200_000, "2025-03-01T11:00:00Z"),
  doc("d6", "p2", "Preventivo ortodonzia.pdf", "application/pdf", "Preventivo", 95_000, "2025-06-10T09:00:00Z"),
  doc("d10", "p1", "Endorale 11 sensore.tif", "image/tiff", "Endorale", 3_900_000, "2025-04-11T10:00:00Z"),
  doc("d11", "p1", "Panoramica 2025.dcm", "application/dicom", "Panoramica", 9_400_000, "2025-04-11T10:20:00Z"),
];

/** Sesso e luogo di nascita come li normalizza Rust (`normalize_birth_place`). */
function birthFields(a: Record<string, unknown>): Pick<Patient, "sex" | "birthPlace" | "birthPlaceCode"> {
  const sex = String(a.sex ?? "").trim().toUpperCase();
  if (sex && sex !== "M" && sex !== "F") fail("INVALID_INPUT", "Sesso non valido.");
  const code = String(a.birthPlaceCode ?? "").trim().toUpperCase();
  if (code && !/^[A-Z]\d{3}$/.test(code)) fail("INVALID_INPUT", "Codice catastale del luogo di nascita non valido (es. H501).");
  const place = String(a.birthPlace ?? "").replace(/\s+/g, " ").trim();
  return { sex: (sex || null) as Patient["sex"], birthPlace: place || null, birthPlaceCode: code || null };
}

/** Genitore o tutore come lo normalizza Rust (`normalize_guardian`). */
function guardianOf(g: GuardianInput | null): Guardian | null {
  if (!g) return null;
  const name = g.name.replace(/\s+/g, " ").trim();
  const fiscalCode = (g.fiscalCode ?? "").replace(/\s+/g, "").toUpperCase() || null;
  const phone = g.phone?.trim() || null;
  const email = g.email?.trim() || null;
  if (!name) {
    if (fiscalCode || phone || email) fail("INVALID_INPUT", "Dato non valido: indica cognome e nome del genitore o tutore.");
    return null;
  }
  if (fiscalCode && !/^[A-Z0-9]{16}$/.test(fiscalCode)) fail("INVALID_INPUT", "Dato non valido: codice fiscale del genitore o tutore non valido.");
  return { role: g.role, name, fiscalCode, phone, email };
}

// cestino simulato: quando è stata cestinata la scheda (e se i documenti erano andati con lei)
const daysAgo = (n: number) => new Date(Date.now() - n * 86_400_000).toISOString();
const dayIsoEarly = (n: number) => daysAgo(-n).slice(0, 10);
Object.assign(patients.find((p) => p.id === "p1")!, {
  phone: "+39 333 123 4567",
  email: "mario.rossi@example.it",
  address: "Via Roma 12, 00100 Roma",
  sex: "M",
  birthPlace: "Roma (RM)",
  birthPlaceCode: "H501",
  anamnesis: {
    allergies: "Penicillina",
    conditions: "Ipertensione",
    medications: "Ramipril 5 mg",
    clinicalNotes: "Portatore di protesi mobile superiore.",
    updatedAt: daysAgo(40),
  },
  chart: [
    { tooth: 16, conditions: ["otturazione"] },
    { tooth: 26, conditions: ["devitalizzato", "corona"] },
    { tooth: 36, conditions: ["mancante"] },
    { tooth: 46, conditions: ["carie"] },
    { tooth: 47, conditions: ["impianto"] },
  ],
  privacy: { signedOn: dayIsoEarly(-400), documentId: null },
});
documents.find((d) => d.id === "d2")!.teeth = [36];
// date di apertura delle schede diverse, per vedere gli ordinamenti dell'elenco
for (const [id, days] of [["p1", 400], ["p2", 120], ["p3", 30], ["p4", 5], ["p5", 60]] as const) {
  patients.find((p) => p.id === id)!.createdAt = daysAgo(days);
}
const trashedAt = new Map<string, string>();
const withPatient = new Set<string>();
// vecchia scheda di De Luca con lo stesso codice fiscale della scheda attiva p2: conflitto al ripristino
patients.push({ id: "p9", firstName: "Maria Grazia", lastName: "De Luca", birthDate: "1972-11-02", fiscalCode: "DLCMGR72S42F839K", createdAt: now, updatedAt: now, dataVersion: null, inTrash: true, phone: null, email: null, address: null, sex: null, birthPlace: null, birthPlaceCode: null, guardian: null, anamnesis: emptyAnamnesis(), chart: [], privacy: { signedOn: null, documentId: null } });
trashedAt.set("p9", daysAgo(3));
patients.push({ id: "p8", firstName: "Paolo", lastName: "Gallo", birthDate: "1949-07-07", fiscalCode: null, createdAt: now, updatedAt: now, dataVersion: null, inTrash: true, phone: null, email: null, address: null, sex: null, birthPlace: null, birthPlaceCode: null, guardian: null, anamnesis: emptyAnamnesis(), chart: [], privacy: { signedOn: null, documentId: null } });
trashedAt.set("p8", daysAgo(12));
documents.push(doc("d8", "p8", "Panoramica 2019.jpg", "image/jpeg", "Panoramica", 2_100_000, "2019-04-02T09:00:00Z"));
documents[documents.length - 1].deletedAt = daysAgo(12);
withPatient.add("d8");
documents.find((d) => d.id === "d3")!.deletedAt = daysAgo(25);

const prefs: Preferences = {
  idleTimeoutMinutes: 15, fontScale: "normal", checkUpdatesOnStart: true, theme: "light", studioName: __DEMO__ ? DEMO_STUDIO_NAME : "", patientTab: "overview", lockOnSessionEvents: true, animations: true, autoHideBar: true,
  agenda: true, openingHours: { open: 540, close: 1140, breakStart: 780, breakEnd: 840 },
};
const dayIso = (n: number) => daysAgo(-n).slice(0, 10);
const templates: PrintTemplates = { consent: null, privacy: null };
const trashSettings = { retentionDays: null as number | null, requirePassword: true };
// `?nobackup` parte senza backup configurato
const DEFAULT_BACKUP_FOLDER = "C:\\Users\\Studio";
const backup = {
  enabled: !params.has("nobackup"),
  folder: DEFAULT_BACKUP_FOLDER,
  time: "19:00",
  taskActive: !params.has("nobackup"),
};
const notes: PatientNote[] = [
  {
    id: "n1", patientId: "p1", visitDate: dayIso(-2), reason: "", body: "Ha chiamato per spostare il controllo: richiamare lunedì.",
    nextVisitDate: null, documentIds: [], teeth: [], createdAt: daysAgo(2), updatedAt: null,
  },
  {
    id: "n2", patientId: "p1", visitDate: dayIso(-20), reason: "Impianto 36: preventivo", body: "Preventivo impianto consegnato, aspetta di parlarne in famiglia.",
    nextVisitDate: dayIso(10), documentIds: ["d4"], teeth: [36], createdAt: daysAgo(20), updatedAt: null,
  },
  {
    id: "n3", patientId: "p2", visitDate: dayIso(-190), reason: "Igiene", body: "Tartaro abbondante arcata inferiore.",
    nextVisitDate: dayIso(-7), documentIds: [], teeth: [], createdAt: daysAgo(190), updatedAt: null,
  },
];
// agenda di oggi, con e senza scheda; nessuno di questi pazienti ha un richiamo da fare
type MockAppointment = Pick<Appointment, "id" | "patientId" | "day" | "startMin" | "durationMin" | "reason" | "status"> & { label: string };
const appointments: MockAppointment[] = [
  { id: "a1", patientId: "p3", label: "", day: todayIso(), startMin: 540, durationMin: 30, reason: "Controllo", status: "completato" },
  { id: "a2", patientId: "p5", label: "", day: todayIso(), startMin: 600, durationMin: 60, reason: "Otturazione 26", status: "fissato" },
  { id: "a3", patientId: null, label: "Mario, tel. 333 000 1122", day: todayIso(), startMin: 690, durationMin: 30, reason: "Prima visita", status: "annullato" },
  { id: "a4", patientId: "p4", label: "", day: todayIso(), startMin: 930, durationMin: 45, reason: "Igiene", status: "fissato" },
];
const opened = new Map<string, string>([["p2", daysAgo(1)], ["p1", daysAgo(3)]]);
if (__DEMO__) {
  // casi in più, per mostrare richiami e statistiche di uno studio avviato
  const demo = buildDemoCases(new Date());
  for (const p of demo.patients) {
    const known = patients.find((x) => x.id === p.id);
    if (known) Object.assign(known, p, { fiscalCode: known.fiscalCode ?? p.fiscalCode });
    else patients.push(p);
  }
  notes.push(...demo.notes);
  documents.push(...demo.documents);
}
const audit = {
  ok: true, message: null as string | null, checkedAtMs: Date.now() - 40 * 60_000, events: 1287,
  full: false, fullCheckAtMs: Date.now() - 3 * 86_400_000 as number | null,
};
const quarantine = [
  { name: "7c9e6679-7425-40de-944b-e07fc1f90ae7.enc", encryptedBytes: 2_310_000, modifiedMs: Date.now() - 5 * 86_400_000, kind: "jpg", readable: true },
  { name: "16fd2706-8baf-433b-82eb-8c7fada847da.enc", encryptedBytes: 190_000, modifiedMs: Date.now() - 5 * 86_400_000, kind: "pdf", readable: true },
];

const listeners = new Map<string, Set<(p: unknown) => void>>();
/** Solo per le prove: un evento come se arrivasse da Rust. */
export const mockEmit = (event: string, payload: unknown) => listeners.get(event)?.forEach((h) => h(payload));

function fail(code: CommandError["code"], message: string, detail?: string): never {
  throw { code, message, detail } satisfies CommandError;
}
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
function requireUnlocked() {
  if (!state.unlocked) fail("LOCKED", "Archivio bloccato.");
}

// Telefono simulato: si collega dopo poco e, con una scheda aperta, invia una foto e una nota.
let phonePatient: string | null = null;
let phoneSent = false;
let phone: PhoneStatus = { session: 0, active: false, paired: false, online: false, patientId: null, received: 0, updates: 0, ended: null };
let phoneTimers: ReturnType<typeof setTimeout>[] = [];
function phoneEmit(next: Partial<PhoneStatus>) {
  phone = { ...phone, ...next };
  listeners.get("phone-status")?.forEach((h) => h({ ...phone }));
}
function phoneEnd(why: PhoneEnd) {
  phoneTimers.forEach(clearTimeout);
  phoneTimers = [];
  if (phone.active) phoneEmit({ active: false, online: false, ended: why });
}
function phoneWork() {
  const patientId = phonePatient;
  if (!phone.paired || !phone.active || phoneSent || !patientId) return;
  phoneSent = true;
  phoneTimers.push(
    setTimeout(() => {
      const name = `Foto dal telefono ${new Date().toISOString().slice(0, 19).replace("T", " ").replaceAll(":", ".")}.jpg`;
      documents.push(doc(`d${Date.now()}-tel`, patientId, name, "image/jpeg", "Foto", 2_400_000, new Date().toISOString()));
      phoneEmit({ patientId, received: phone.received + 1 });
    }, 2500),
    setTimeout(() => {
      notes.push({
        id: `n${Date.now()}-tel`, patientId, visitDate: dayIso(0), reason: "Controllo", body: "Nota scritta dal telefono.",
        nextVisitDate: null, documentIds: [], teeth: [], createdAt: new Date().toISOString(), updatedAt: null,
      });
      phoneEmit({ patientId, updates: phone.updates + 1 });
    }, 4500),
  );
}
/** Disegno che somiglia a un QR (tre quadrati agli angoli), ma non porta da nessuna parte. */
function fakeQr(size: number): boolean[] {
  const out: boolean[] = [];
  let seed = 7;
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const corner = (cx: number, cy: number) => {
        const dx = x - cx;
        const dy = y - cy;
        if (dx < 0 || dy < 0 || dx > 6 || dy > 6) return null;
        const ring = Math.max(Math.abs(dx - 3), Math.abs(dy - 3));
        return ring !== 2;
      };
      const c = corner(0, 0) ?? corner(size - 7, 0) ?? corner(0, size - 7);
      seed = (seed * 1103515245 + 12345) & 0x7fffffff;
      const nearCorner = (x < 8 && y < 8) || (x >= size - 8 && y < 8) || (x < 8 && y >= size - 8);
      out.push(c ?? (nearCorner ? false : seed % 3 === 0));
    }
  }
  return out;
}
function checkNote(raw: unknown): NoteInput {
  const n = raw as NoteInput;
  const reason = n.reason.trim();
  const body = n.body.trim();
  if (!reason && !body) fail("INVALID_INPUT", "Dato non valido: l'annotazione è vuota.");
  const next = n.nextVisitDate?.trim() || null;
  if (next && next <= n.visitDate) fail("INVALID_INPUT", "Dato non valido: data del richiamo non valida: deve essere dopo la visita.");
  const teeth = [...new Set(n.teeth ?? [])].sort((x, y) => x - y);
  if (teeth.some((t) => !isTooth(t))) fail("INVALID_INPUT", "Dato non valido: numero di dente non valido (numerazione FDI, es. 36).");
  return { visitDate: n.visitDate, reason, body, nextVisitDate: next, documentIds: [...new Set(n.documentIds)], teeth };
}
/** Come in `db::appointments`: o il paziente o un nome, giorno vero, fine entro mezzanotte. */
function checkAppointment(i: AppointmentInput, status: Appointment["status"]) {
  if ((i.patientId !== null) === !!i.label.trim()) fail("INVALID_INPUT", "Dato non valido: indica il paziente oppure un nome.");
  if (i.patientId && findPatient(i.patientId).inTrash) fail("PATIENT_IN_TRASH", "Il paziente è nel cestino.");
  if (i.durationMin < 5 || i.durationMin > 720) fail("INVALID_INPUT", "Dato non valido: durata dell'appuntamento non valida.");
  if (i.startMin + i.durationMin > 1440) fail("INVALID_INPUT", "Dato non valido: l'appuntamento deve finire entro la mezzanotte.");
  checkAppointmentStatus(status, i.day);
  return { patientId: i.patientId, label: i.label.trim(), day: i.day, startMin: i.startMin, durationMin: i.durationMin, reason: i.reason.trim() };
}
function checkAppointmentStatus(status: Appointment["status"], day: string) {
  if ((status === "completato" || status === "assente") && day > todayIso())
    fail("INVALID_INPUT", "Dato non valido: l'appuntamento è in un giorno futuro: non può essere già completato o assente.");
}
function findAppointment(id: string): MockAppointment {
  return appointments.find((x) => x.id === id) ?? fail("NOT_FOUND", "Elemento non trovato.");
}
function appointmentOf({ label, ...a }: MockAppointment): Appointment {
  const p = a.patientId ? findPatient(a.patientId) : null;
  return {
    ...a, name: p ? `${p.lastName} ${p.firstName}` : label, birthDate: p?.birthDate ?? null,
    phone: p ? (p.phone || p.guardian?.phone || null) : null, allergies: p?.anamnesis.allergies.trim() || null,
  };
}
/** Richiamo ancora da fare, con la regola degli appuntamenti di `RECALL_STILL_DUE` in Rust. */
function visitsOf(id: string) {
  const own = notes.filter((n) => n.patientId === id);
  const v = lastVisitOf(own);
  const due = v.nextVisit;
  if (!due) return v;
  const from = todayIso(new Date(new Date(`${due}T12:00`).getTime() - 30 * 86_400_000));
  const noted = own.filter((n) => n.nextVisitDate === due).map((n) => n.visitDate).sort().at(-1) ?? "";
  const handled = appointments.some(
    (a) => a.patientId === id && ((a.status === "fissato" && a.day >= todayIso()) || (a.status === "completato" && a.day > noted && a.day >= from)),
  );
  return handled ? { ...v, nextVisit: null } : v;
}
/** Come `Db::clinical_summary` in Rust. */
function summaryOf(id: string): ClinicalSummary {
  const p = patients.find((x) => x.id === id);
  const raw = (p?.anamnesis.allergies ?? "").replace(/\s+/g, " ").trim();
  const allergies = !raw ? null : raw.length > 60 ? `${raw.slice(0, 59).trimEnd()}…` : raw;
  const toTreat = (p?.chart ?? []).filter((t) => t.conditions.some((c) => c === "carie" || c === "da_estrarre")).map((t) => t.tooth);
  const own = notes.filter((n) => n.patientId === id);
  const next = appointments
    .filter((a) => a.patientId === id && a.status === "fissato" && a.day >= todayIso())
    .sort((x, y) => x.day.localeCompare(y.day) || x.startMin - y.startMin)[0];
  return { allergies, toTreat: toTreat.sort((x, y) => x - y), ...visitsOf(id), nextAppointment: next ? { day: next.day, startMin: next.startMin } : null, visits: own.length };
}

function matchesQuery(p: MockPatient, query: string): boolean {
  const text = `${p.lastName} ${p.firstName} ${p.fiscalCode ?? ""}`.toLowerCase();
  return query.toLowerCase().split(/\s+/).every((t) => text.includes(t));
}

/** Come `db::filters::condition` in Rust. */
function matchesFilters(p: MockPatient, f: PatientFilters): boolean {
  const today = todayIso();
  const own = notes.filter((n) => n.patientId === p.id);
  const { lastVisitDate, nextVisit } = visitsOf(p.id);
  const age = ageFrom(p.birthDate) ?? 0;
  const inDays = (n: number) => todayIso(new Date(Date.now() + n * 86_400_000));
  const monthsAgo = (n: number) => {
    const d = new Date();
    d.setMonth(d.getMonth() - n);
    return todayIso(d);
  };
  const noPhone = !p.phone && !p.guardian?.phone;
  const noEmail = !p.email && !p.guardian?.email;
  const recallEnd = { overdue: "", next30: inDays(30), next60: inDays(60), next90: inDays(90) };
  const has = (category: string) => documents.some((d) => d.patientId === p.id && !d.deletedAt && d.categoryTag === category);
  return (
    (f.notSeenMonths === null || (!!lastVisitDate && lastVisitDate < monthsAgo(f.notSeenMonths))) &&
    (!f.neverVisited || own.length === 0) &&
    (!f.recall || (!!nextVisit && (f.recall === "overdue" ? nextVisit < today : nextVisit >= today && nextVisit <= recallEnd[f.recall]))) &&
    ((!f.visitedFrom && !f.visitedTo) || own.some((n) => n.visitDate >= (f.visitedFrom ?? "") && n.visitDate <= (f.visitedTo ?? "9999"))) &&
    (f.ageMin === null || age >= f.ageMin) &&
    (f.ageMax === null || age <= f.ageMax) &&
    (!f.teethToTreat || toTreatOf(p.chart).length > 0) &&
    (!f.toothCondition || p.chart.some((t) => t.conditions.includes(f.toothCondition!))) &&
    (!f.privacyMissing || !p.privacy.signedOn) &&
    (f.missingContact === null || { phone: noPhone, email: noEmail, both: noPhone && noEmail }[f.missingContact]) &&
    (!f.documentCategory || has(f.documentCategory) !== f.documentMissing)
  );
}

function findPatient(id: unknown) {
  return patients.find((p) => p.id === id) ?? fail("NOT_FOUND", "Elemento non trovato.");
}
function checkCf(cf: unknown, exceptId?: string): string | null {
  const v = typeof cf === "string" && cf.trim() ? cf.trim().toUpperCase() : null;
  const other = v && patients.find((p) => p.fiscalCode === v && !p.inTrash && p.id !== exceptId);
  if (other) fail("DUPLICATE_FISCAL_CODE", "Esiste già una scheda con questo codice fiscale.", other.id);
  return v;
}

/** `verify_backup` e `restore_backup`: stessa apertura della copia, il secondo la mette al posto dell'archivio. */
async function openBackup(a: ArgsOf<"verify_backup">, restore: boolean): Promise<RestoreReport> {
  await wait(900);
  if (a.password !== MOCK_PASSWORD) fail("WRONG_PASSWORD", "Password errata per questa copia: serve la password che l'archivio aveva quando è stata fatta.");
  const hadArchive = state.initialized;
  if (restore) {
    if (state.unlocked) fail("INVALID_STATE", "Blocca l'archivio prima di ripristinare una copia.");
    state.initialized = true;
    recovery.valid = MOCK_RECOVERY_KEY;
  }
  return {
    patients: patients.filter((p) => !p.inTrash).length, documents: documents.length, missingFiles: 0, corruptedFiles: 0, auditOk: true,
    setAside: restore && hadArchive ? "archivio-sostituito-2026-12-01_09-30-00" : null,
  };
}

/** Ricifratura simulata: `done` è la frazione fatta fino a `since`. */
const REKEY_SECONDS = 12;
const rekey: { state: "none" | "running" | "paused" | "finished"; done: number; since: number } = { state: "none", done: 0, since: 0 };
const rekeyDone = () =>
  rekey.state === "finished" ? 1 : Math.min(1, rekey.done + (rekey.state === "running" ? (Date.now() - rekey.since) / 1000 / REKEY_SECONDS : 0));

/** Come in Rust: quella mostrata vale solo dopo la conferma. */
const recovery: { valid: string | null; shown: string | null } = { valid: state.initialized ? MOCK_RECOVERY_KEY : null, shown: null };

type MockHandlers = { [K in Command]: (a: ArgsOf<K>) => RetOf<K> | Promise<RetOf<K>> };

const handlers: MockHandlers = {
  status: async (a) => {
    return { initialized: state.initialized, unlocked: state.unlocked, hasRecovery: recovery.valid !== null };
  },
  setup_vault: async (a) => {
    if (!a.password) fail("INVALID_INPUT", "Scrivi una password.");
    Object.assign(state, { initialized: true, unlocked: true });
    Object.assign(recovery, { valid: null, shown: MOCK_RECOVERY_KEY });
    return { auditOk: true, auditMessage: null, auditRowId: null, recoveryKey: MOCK_RECOVERY_KEY };
  },
  unlock: async (a) => {
    if (state.failures >= 5) fail("TOO_MANY_ATTEMPTS", "Troppi tentativi: riprova tra 30 secondi.", "30");
    if (a.password !== MOCK_PASSWORD) {
      state.failures++;
      fail("WRONG_PASSWORD", "Password errata.");
    }
    Object.assign(state, { failures: 0, unlocked: true });
    return (params.has("audit")
      ? { auditOk: false, auditMessage: "Registro degli accessi non coerente: catena spezzata alla riga 412", auditRowId: 412 }
      : { auditOk: true, auditMessage: null, auditRowId: null });
  },
  lock_vault: async (a) => {
    phoneEnd("locked");
    state.unlocked = false;
    recovery.shown = null; // non confermata: si scarta
    listeners.get("vault-locked")?.forEach((h) => h(null));
    return;
  },
  keep_alive: async (a) => {
    return;
  },
  recover_vault: async (a) => {
    if (state.unlocked) fail("INVALID_STATE", "L'archivio è già aperto: cambia la password dalle Impostazioni.");
    if (String(a.recoveryKey).replace(/[^0-9A-Za-z]/g, "").length !== 32)
      fail("INVALID_INPUT", "Chiave di recupero non valida: controlla di averla copiata tutta (32 lettere e cifre, a gruppi di 4).");
    if (String(a.recoveryKey).toUpperCase() !== recovery.valid) fail("WRONG_PASSWORD", "Chiave di recupero errata.");
    if (!a.newPassword) fail("INVALID_INPUT", "Scrivi una password.");
    state.unlocked = true;
    return { auditOk: true, auditMessage: null, auditRowId: null };
  },
  regenerate_recovery_key: async (a) => {
    await wait(450);
    if (a.password !== MOCK_PASSWORD) fail("WRONG_PASSWORD", "La password non è corretta.");
    return (recovery.shown = "7K3Q-9XMT-0P2A-H6WN-4RZB-8CJD-1FVE-5GSY");
  },
  confirm_recovery_key: async (a) => {
    if (recovery.shown === null) fail("INVALID_STATE", "Nessuna chiave di recupero da confermare: generane una nuova.");
    Object.assign(recovery, { valid: recovery.shown, shown: null });
  },
  search_patients: async (a) => {
    if (!a.query.trim()) return [];
    return patients
      .filter((p) => !p.inTrash && matchesQuery(p, a.query))
      .slice(0, a.limit ?? 20)
      .map(({ id, firstName, lastName, birthDate }) => ({ id, firstName, lastName, birthDate, summary: summaryOf(id) }));
  },
  get_patient: async (a) => {
    opened.set(String(a.id), new Date().toISOString());
    return { ...structuredClone(findPatient(a.id)), summary: summaryOf(String(a.id)) };
  },
  create_patient: async (a) => {
    const fiscalCode = checkCf(a.fiscalCode);
    const p: MockPatient = {
      id: `p${patients.length + 1}-${Date.now()}`,
      firstName: String(a.firstName), lastName: String(a.lastName), birthDate: String(a.birthDate),
      fiscalCode, createdAt: new Date().toISOString(), updatedAt: new Date().toISOString(), dataVersion: null, inTrash: false, anamnesis: emptyAnamnesis(),
      chart: [], privacy: { signedOn: null, documentId: null },
      phone: a.phone || null, email: a.email || null,
      address: a.address || null,
      ...birthFields(a),
      guardian: guardianOf(a.guardian),
    };
    patients.push(p);
    return p.id;
  },
  update_patient: async (a) => {
    const p = findPatient(a.id);
    if (a.dataVersion !== p.dataVersion) stale();
    const fiscalCode = checkCf(a.fiscalCode, p.id);
    Object.assign(p, {
      firstName: a.firstName, lastName: a.lastName, birthDate: a.birthDate, fiscalCode, updatedAt: new Date().toISOString(), dataVersion: nextVersion(),
      phone: a.phone || null, email: a.email || null,
      address: a.address || null,
      ...birthFields(a),
      guardian: guardianOf(a.guardian),
    });
    return;
  },
  delete_patient: async (a) => {
    const p = findPatient(a.id);
    p.inTrash = true;
    trashedAt.set(p.id, new Date().toISOString());
    documents
      .filter((d) => d.patientId === p.id && !d.deletedAt)
      .forEach((d) => {
        d.deletedAt = new Date().toISOString();
        withPatient.add(d.id);
      });
    return;
  },
  restore_patient: async (a) => {
    const p = findPatient(a.id);
    if (!p.inTrash) fail("INVALID_STATE", "Operazione non consentita: il paziente non è nel cestino.");
    if (a.clearFiscalCode) p.fiscalCode = null;
    else checkCf(p.fiscalCode, p.id);
    p.inTrash = false;
    trashedAt.delete(p.id);
    documents
      .filter((d) => d.patientId === p.id && withPatient.has(d.id))
      .forEach((d) => {
        d.deletedAt = null;
        withPatient.delete(d.id);
      });
    return;
  },
  list_trash: async (a) => {
    return {
      patients: patients
        .filter((p) => p.inTrash)
        .map((p) => ({
          id: p.id, firstName: p.firstName, lastName: p.lastName, birthDate: p.birthDate, fiscalCode: p.fiscalCode,
          deletedAt: trashedAt.get(p.id) ?? now, documents: documents.filter((d) => d.patientId === p.id).length,
        })),
      documents: documents
        .filter((d) => d.deletedAt && !withPatient.has(d.id))
        .map((d) => {
          const p = findPatient(d.patientId);
          return { ...d, patientFirstName: p.firstName, patientLastName: p.lastName };
        }),
    };
  },
  purge_trash: async (a) => {
    await wait(450);
    if (trashSettings.requirePassword && a.password !== MOCK_PASSWORD) fail("WRONG_PASSWORD", "La password non è corretta.");
    const docIds = new Set(a.documentIds);
    const patIds = new Set(a.patientIds);
    let docs = 0;
    let pats = 0;
    for (let i = documents.length - 1; i >= 0; i--) {
      const d = documents[i];
      if (d.deletedAt && (docIds.has(d.id) || patIds.has(d.patientId))) {
        documents.splice(i, 1);
        withPatient.delete(d.id);
        docs++;
      }
    }
    for (let i = patients.length - 1; i >= 0; i--) {
      const p = patients[i];
      if (p.inTrash && patIds.has(p.id) && !documents.some((d) => d.patientId === p.id)) {
        patients.splice(i, 1);
        trashedAt.delete(p.id);
        pats++;
      }
    }
    return { documents: docs, patients: pats, failedFiles: 0, deferredFiles: 0, skipped: 0 };
  },
  estimate_key_rotation: async (a) => {
    await wait(900);
    const bytes = documents.reduce((n, d) => n + d.sizeBytes, 0);
    return { files: documents.length, bytes, seconds: REKEY_SECONDS, neededBytes: 90_000_000, freeBytes: 120_000_000_000 };
  },
  prepare_key_rotation: async (a) => {
    await wait(450);
    if (a.password !== MOCK_PASSWORD) fail("WRONG_PASSWORD", "La password attuale non è corretta.");
    if (!a.newPassword) fail("INVALID_INPUT", "Scrivi una password.");
    return (recovery.shown = "2M8D-6WRT-9K1C-4XNB-7HQE-3PZA-5JVG-0FSY");
  },
  confirm_key_rotation: async (a) => {
    await wait(600);
    if (recovery.shown === null) fail("INVALID_STATE", "Nessuna chiave da attivare: ricomincia dalle Impostazioni.");
    Object.assign(recovery, { valid: recovery.shown, shown: null });
    Object.assign(rekey, { state: "running", done: 0, since: Date.now() });
  },
  pause_key_rotation: async (a) => {
    Object.assign(rekey, { done: rekeyDone(), state: "paused" });
  },
  resume_key_rotation: async (a) => {
    Object.assign(rekey, { state: "running", since: Date.now() });
  },
  key_rotation_status: async (a) => {
    const done = rekeyDone();
    if (rekey.state === "running" && done >= 1) rekey.state = "finished";
    const totalBytes = documents.reduce((n, d) => n + d.sizeBytes, 0);
    const none = rekey.state === "none";
    return {
      state: rekey.state,
      doneFiles: none ? 0 : Math.floor(documents.length * done),
      totalFiles: none ? 0 : documents.length,
      doneBytes: none ? 0 : Math.floor(totalBytes * done),
      totalBytes: none ? 0 : totalBytes,
      problems: 0,
      secondsLeft: rekey.state === "running" ? Math.ceil((1 - done) * REKEY_SECONDS) : null,
      error: null,
    };
  },
  change_password: async (a) => {
    await wait(450);
    if (a.oldPassword !== MOCK_PASSWORD) fail("WRONG_PASSWORD", "Password errata.");
    if (!a.newPassword) fail("INVALID_INPUT", "Scrivi una password.");
    return;
  },
  export_audit_csv: async (a) => {
    return { rows: 128, auditOk: !params.has("audit"), auditMessage: params.has("audit") ? "Registro degli accessi non coerente: catena spezzata alla riga 412" : null };
  },
  preview_import: async (a) => {
    return {
      patients: [
        { folder: "Rossi_Mario_1958-03-14", lastName: "Rossi", firstName: "Mario", birthDate: "1958-03-14", fiscalCode: null, existingId: "p1", files: 4, bytes: 9_800_000 },
        { folder: "Neri_Carla_03.03.1985", lastName: "Neri", firstName: "Carla", birthDate: "1985-03-03", fiscalCode: null, existingId: null, files: 2, bytes: 3_100_000 },
        { folder: "Conti_Luigi_1990-10-10_CNTLGU90R10F205Z", lastName: "Conti", firstName: "Luigi", birthDate: "1990-10-10", fiscalCode: "CNTLGU90R10F205Z", existingId: null, files: 3, bytes: 61_000_000 },
      ],
      problems: [
        { folder: "scansioni varie", file: null, code: "INVALID_INPUT", message: "Nome cartella non riconosciuto: usa Cognome_Nome_AAAA-MM-GG (codice fiscale facoltativo in fondo)." },
        { folder: "Gallo_Paolo_1949-07-07", file: null, code: "PATIENT_IN_TRASH", message: "Il paziente è nel cestino: ripristinalo prima di importare." },
        { folder: "elenco.xlsx", file: null, code: "INVALID_INPUT", message: "Non è la cartella di un paziente: ignorato." },
      ],
      totalFiles: 9,
      totalBytes: 73_900_000,
    };
  },
  import_directory: async (a) => {
    const total = 9;
    for (let i = 1; i <= total; i++) {
      await wait(300);
      listeners.get("import-progress")?.forEach((h) => h({ done: i, total }));
    }
    return {
      patientsCreated: 2,
      patientsMatched: 1,
      uploaded: 7,
      duplicates: [{ folder: "Rossi_Mario_1958-03-14", file: "Panoramica/panoramica 2024.jpg", code: "ALREADY_EXISTS", message: "Già presente: saltato." }],
      failed: [
        { folder: "Conti_Luigi_1990-10-10_CNTLGU90R10F205Z", file: "Scan 3D/arcata.stl", code: "IO_ERROR", message: "File non leggibile." },
        { folder: "scansioni varie", file: null, code: "INVALID_INPUT", message: "Nome cartella non riconosciuto: usa Cognome_Nome_AAAA-MM-GG (codice fiscale facoltativo in fondo)." },
      ],
    };
  },
  list_documents: async (a) => {
    return documents.filter((d) => d.patientId === a.patientId && !d.deletedAt && (!a.tag || d.categoryTag === a.tag));
  },
  delete_document: async (a) => {
    const d = documents.find((x) => x.id === a.id) ?? fail("NOT_FOUND", "Elemento non trovato.");
    d.deletedAt = new Date().toISOString();
    return;
  },
  restore_document: async (a) => {
    const d = documents.find((x) => x.id === a.id) ?? fail("NOT_FOUND", "Elemento non trovato.");
    d.deletedAt = null;
    return;
  },
  update_document_category: async (a) => {
    const d = documents.find((x) => x.id === a.docId) ?? fail("NOT_FOUND", "Elemento non trovato.");
    if (d.deletedAt) fail("INVALID_STATE", "Operazione non consentita: il documento è nel cestino.");
    d.categoryTag = a.category;
    return;
  },
  reassign_document: async (a) => {
    const d = documents.find((x) => x.id === a.docId) ?? fail("NOT_FOUND", "Elemento non trovato.");
    if (!patients.some((p) => p.id === a.newPatientId && !p.inTrash)) fail("NOT_FOUND", "Elemento non trovato.");
    d.patientId = String(a.newPatientId);
    return;
  },
  run_maintenance: async (a) => {
    return { quarantinedFiles: 0, autoPurged: 0, interrupted: false, alreadyRunning: false };
  },
  export_patient_zip: async (a) => {
    const list = documents.filter((d) => d.patientId === a.patientId && !d.deletedAt);
    if (!String(a.destPath).toLowerCase().endsWith(".zip")) fail("INVALID_INPUT", "Il file di destinazione deve avere estensione .zip.");
    return { documents: list.length, plainBytes: list.reduce((s, d) => s + d.sizeBytes, 0) };
  },
  upload_documents: async (a) => {
    const items = a.items ?? [];
    const paths = items.map((x) => x.path);
    const report = { uploaded: [] as { id: string; name: string }[], failed: [] as { name: string; code: CommandError["code"]; message: string }[] };
    for (let i = 0; i < paths.length; i++) {
      await wait(350);
      const name = paths[i].split(/[\\/]/).pop() ?? paths[i];
      if (name.toLowerCase().includes("rotto")) {
        report.failed.push({ name, code: "IO_ERROR", message: "File non leggibile." });
      } else {
        const ext = name.split(".").pop()?.toLowerCase() ?? "";
        const mime = ext === "pdf" ? "application/pdf" : ["jpg", "jpeg"].includes(ext) ? "image/jpeg" : ext === "png" ? "image/png" : ext === "stl" ? "model/stl" : "application/octet-stream";
        const id = `d${Date.now()}-${i}`;
        documents.push(doc(id, String(a.patientId), name, mime, items[i].category, 1_200_000, new Date().toISOString()));
        report.uploaded.push({ id, name });
      }
      listeners.get("upload-progress")?.forEach((h) => h({ done: i + 1, total: paths.length }));
    }
    return report;
  },
  phone_start: async (a) => {
    requireUnlocked();
    phoneEnd("disconnected");
    phoneSent = false;
    phone = { session: phone.session + 1, active: true, paired: false, online: false, patientId: null, received: 0, updates: 0, ended: null };
    phoneTimers = [
      setTimeout(() => {
        phoneEmit({ paired: true, online: true });
        phoneWork();
      }, 1500),
    ];
    const size = 33;
    return {
      session: phone.session,
      url: "http://192.168.1.50:53817/?t=simulazione#k=simulazione",
      address: "192.168.1.50:53817",
      qrSize: size,
      qrModules: fakeQr(size),
    };
  },
  phone_patient: async (a) => {
    requireUnlocked();
    const p = patients.find((x) => x.id === a.patientId && !x.inTrash);
    phonePatient = p?.id ?? null;
    phoneWork();
    return p ? { name: `${p.lastName} ${p.firstName}`, birthDate: p.birthDate } : null;
  },
  phone_stop: async (a) => {
    if (a.session === phone.session) phoneEnd("disconnected");
  },
  phone_status: async (a) => {
    return { ...phone };
  },
  get_preferences: async (a) => {
    return { ...prefs };
  },
  set_preferences: async (a) => {
    const p = a.preferences;
    if (![5, 10, 15, 30, 0].includes(p.idleTimeoutMinutes)) fail("INVALID_INPUT", "Tempo di blocco non valido.");
    Object.assign(prefs, p);
    return { ...prefs };
  },
  backup_status: async (a) => {
    // `?backupko` simula un backup notturno fallito, `?backupwarn` uno con documenti cambiati
    return {
      lastSnapshotMs: Date.now() - 12 * 60_000,
      lastBackup: params.has("backupko")
        ? { atMs: Date.now() - 3 * 86_400_000, ok: false, warning: false, message: "ERRORE cartella di staging non accessibile (dopo 12 ms)" }
        : params.has("backupwarn")
          ? {
              atMs: Date.now() - 9 * 3_600_000,
              ok: true,
              warning: true,
              message:
                "ATTENZIONE: 2 documenti risultano cambiati nell'archivio, cosa che non dovrebbe mai succedere (disco danneggiato o file alterati). Le copie precedenti sono conservate nel backup, nella cartella sostituiti. Backup completato: 11 documenti, 1843200 byte copiati in 700 ms",
            }
          : { atMs: Date.now() - 9 * 3_600_000, ok: true, warning: false, message: "OK 1843200 byte (app chiusa, database attuale) in 410 ms" },
    };
  },
  audit_status: async (a) => {
    return audit;
  },
  verify_audit_now: async (a) => {
    await wait(500);
    audit.checkedAtMs = Date.now();
    audit.full = true;
    audit.fullCheckAtMs = audit.checkedAtMs;
    return { ...audit };
  },
  system_info: async (a) => {
    return { appVersion: version, schemaVersion: 18, dataDir: "C:\\Users\\Studio\\AppData\\Roaming\\com.p0ng.mednagement" };
  },
  verify_archive: async (a) => {
    const list = documents;
    for (let i = 1; i <= list.length; i++) {
      await wait(250);
      listeners.get("verify-progress")?.forEach((h) => h({ done: i, total: list.length }));
    }
    const broken = documents.find((d) => d.id === "d2")!;
    const p = findPatient(broken.patientId);
    return {
      checked: list.length,
      bytes: list.reduce((n, d) => n + d.sizeBytes, 0),
      problems: params.has("rotto")
        ? [{ documentId: broken.id, patientId: p.id, patientName: `${p.lastName} ${p.firstName}`, filename: broken.originalFilename, inTrash: false, problem: "corrupted" }]
        : [],
      orphans: 0,
      quarantined: quarantine.length,
    };
  },
  list_quarantine: async (a) => {
    return quarantine.map((q) => ({ ...q }));
  },
  open_quarantined: async (a) => {
    const q = quarantine.find((x) => x.name === a.name) ?? fail("NOT_FOUND", "Elemento non trovato.");
    return (q.kind === "pdf" ? fakePdf("Documento recuperato") : await fakeRadiograph("Recuperato dalla quarantena"));
  },
  restore_quarantined: async (a) => {
    const i = quarantine.findIndex((x) => x.name === a.name);
    if (i < 0) fail("NOT_FOUND", "Elemento non trovato.");
    const name = String(a.filename ?? "").trim();
    if (!name) fail("INVALID_INPUT", "Scrivi un nome per il documento.");
    const q = quarantine[i];
    const filename = name.includes(".") || !q.kind ? name : `${name}.${q.kind}`;
    const mime = q.kind === "pdf" ? "application/pdf" : q.kind === "dcm" ? "application/dicom" : "image/jpeg";
    const id = q.name.slice(0, 36);
    documents.push(doc(id, String(a.patientId), filename, mime, a.category, q.encryptedBytes, new Date().toISOString()));
    quarantine.splice(i, 1);
    return id;
  },
  check_update: async (a) => {
    await wait(700);
    // `?offline` simula il computer senza rete; `?aggiornato` nessuna versione nuova.
    // Nella demo pubblica nessun aggiornamento finto: confonderebbe chi la prova.
    if (params.has("offline"))
      fail("IO_ERROR", "Non è stato possibile contattare il server degli aggiornamenti: il computer è offline o il server non risponde.");
    return (params.has("aggiornato") || __DEMO__
      ? null
      : { version: updateVersion, currentVersion: version, notes: "- Anteprima delle radiografie più veloce\n- Correzioni minori", date: "2026-12-05" });
  },
  install_update: async (a) => {
    const total = 18_400_000;
    for (let done = 0; done <= total; done += 2_300_000) {
      await wait(250);
      listeners.get("update-progress")?.forEach((h) => h({ done: Math.min(done, total), total }));
    }
    // nella simulazione non si installa nulla: si blocca come farebbe la chiusura vera
    state.unlocked = false;
    listeners.get("vault-locked")?.forEach((h) => h(null));
    return;
  },
  copy_private: async (a) => navigator.clipboard.writeText(a.text),
  open_external_link: async (a) => void window.open(a.url, "_blank", "noopener"),
  log_frontend_error: async (a) => {
    console.info("[simulazione] log_frontend_error", a);
    return undefined;
  },
  read_license: async (a) => {
    return (a.which === "license"
      ? "                                 Apache License\n                           Version 2.0, January 2004\n\n[simulazione: nell'app c'è il testo completo]"
      : "MedNagement - Avvisi e licenze di terze parti\n\n[simulazione: nell'app ci sono tutti i componenti]\n\nreact 19 (pacchetto npm) - MIT\ntauri 2 (crate Rust) - Apache-2.0 OR MIT");
  },
  list_patients: async (a) => {
    const active = patients.filter((p) => !p.inTrash && matchesQuery(p, a.query) && matchesFilters(p, a.filters));
    const by: Record<string, (x: MockPatient, y: MockPatient) => number> = {
      created: (x, y) => y.createdAt.localeCompare(x.createdAt) || x.id.localeCompare(y.id),
      lastOpened: (x, y) => (opened.get(y.id) ?? "").localeCompare(opened.get(x.id) ?? "") || y.createdAt.localeCompare(x.createdAt),
      name: (x, y) => x.lastName.localeCompare(y.lastName) || x.firstName.localeCompare(y.firstName),
      youngest: (x, y) => y.birthDate.localeCompare(x.birthDate),
      oldest: (x, y) => x.birthDate.localeCompare(y.birthDate),
    };
    const sorted = [...active].sort(by[String(a.sort)] ?? fail("INVALID_INPUT", "Ordinamento non valido."));
    const off = Number(a.offset ?? 0);
    return {
      total: sorted.length,
      items: sorted.slice(off, off + Number(a.limit)).map((p) => ({
        id: p.id, firstName: p.firstName, lastName: p.lastName, birthDate: p.birthDate, createdAt: p.createdAt,
        lastOpened: opened.get(p.id) ?? null,
        documents: documents.filter((d) => d.patientId === p.id && !d.deletedAt).length,
        summary: summaryOf(p.id),
      })),
    };
  },
  export_document: async (a) => {
    await wait(400);
    const d = documents.find((x) => x.id === a.id && !x.deletedAt) ?? fail("NOT_FOUND", "Elemento non trovato.");
    return d.sizeBytes;
  },
  list_notes: async (a) => {
    return notes
      .filter((n) => n.patientId === a.patientId)
      .sort((x, y) => y.visitDate.localeCompare(x.visitDate) || y.createdAt.localeCompare(x.createdAt))
      .map((n) => ({ ...n, documentIds: n.documentIds.filter((id) => documents.some((d) => d.id === id && !d.deletedAt)) }));
  },
  add_note: async (a) => {
    const p = findPatient(a.patientId);
    if (p.inTrash) fail("PATIENT_IN_TRASH", "Il paziente è nel cestino.");
    const n: PatientNote = { id: `n${Date.now()}`, patientId: p.id, ...checkNote(a.note), createdAt: new Date().toISOString(), updatedAt: null };
    notes.push(n);
    return { ...n };
  },
  update_note: async (a) => {
    const n = notes.find((x) => x.id === a.noteId) ?? fail("NOT_FOUND", "Elemento non trovato.");
    Object.assign(n, checkNote(a.note), { updatedAt: new Date().toISOString() });
    return { ...n };
  },
  delete_note: async (a) => {
    const i = notes.findIndex((x) => x.id === a.noteId);
    if (i < 0) fail("NOT_FOUND", "Elemento non trovato.");
    notes.splice(i, 1);
    return;
  },
  list_recalls: async (a) => {
    // stessa regola di Rust (e del riassunto clinico): l'ultimo richiamo non ancora superato
    const latest: { note: PatientNote; date: string }[] = [];
    for (const id of new Set(notes.map((n) => n.patientId))) {
      const own = notes.filter((n) => n.patientId === id);
      const date = visitsOf(id).nextVisit;
      const note = date ? [...own].sort((x, y) => y.visitDate.localeCompare(x.visitDate)).find((x) => x.nextVisitDate === date) : undefined;
      if (note && date) latest.push({ note, date });
    }
    return latest
      .filter(({ note, date }) => !findPatient(note.patientId).inTrash && date >= dayIso(-90) && date <= dayIso(30))
      .sort((x, y) => x.date.localeCompare(y.date))
      .map(({ note, date }) => {
        const p = findPatient(note.patientId);
        return { patientId: p.id, firstName: p.firstName, lastName: p.lastName, birthDate: p.birthDate, nextVisitDate: date, reason: note.reason };
      });
  },
  list_appointments: async (a) => {
    return appointments
      .filter((x) => x.day === a.day && !(x.patientId && findPatient(x.patientId).inTrash))
      .sort((x, y) => x.startMin - y.startMin)
      .map(appointmentOf);
  },
  add_appointment: async (a) => {
    const x: MockAppointment = { id: `a${Date.now()}`, status: "fissato", ...checkAppointment(a.appointment, "fissato") };
    appointments.push(x);
    return appointmentOf(x);
  },
  update_appointment: async (a) => {
    const x = findAppointment(a.id);
    Object.assign(x, checkAppointment(a.appointment, x.status));
    return appointmentOf(x);
  },
  set_appointment_status: async (a) => {
    const x = findAppointment(a.id);
    checkAppointmentStatus(a.status, x.day);
    x.status = a.status;
    return appointmentOf(x);
  },
  delete_appointment: async (a) => {
    appointments.splice(appointments.indexOf(findAppointment(a.id)), 1);
  },
  get_stats: async (a) => {
    // stesse regole di Rust: schede e visite fuori dal cestino, visite = annotazioni del diario
    const ym = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}`;
    const today = new Date();
    const months = Array.from({ length: 12 }, (_, i) => ym(new Date(today.getFullYear(), today.getMonth() - 11 + i, 1)));
    const series = (keys: string[]) => months.map((month) => ({ month, count: keys.filter((k) => k === month).length }));
    const active = patients.filter((p) => !p.inTrash);
    const activeDocs = documents.filter((d) => !d.deletedAt);
    const trashedDocs = documents.filter((d) => d.deletedAt);
    const bytes = (list: DocumentInfo[]) => list.reduce((n, d) => n + d.sizeBytes, 0);
    const configured = backup.enabled;
    return {
      archiveBytes: bytes(activeDocs),
      trashBytes: bytes(trashedDocs),
      backupConfigured: configured,
      // `?discoassente`: backup attivo ma disco scollegato; `?discopieno`: meno spazio dell'archivio
      backupFreeBytes: !configured || params.has("discoassente") ? null : params.has("discopieno") ? 9_500_000 : 42_900_000_000,
      activePatients: active.length,
      trashedPatients: patients.length - active.length,
      activeDocuments: activeDocs.length,
      trashedDocuments: trashedDocs.length,
      pendingRecalls: (await handlers.list_recalls(a)).length,
      newPatientsByMonth: series(active.map((p) => ym(new Date(p.createdAt)))),
      visitsByMonth: series(
        notes.filter((n) => !findPatient(n.patientId).inTrash).map((n) => n.visitDate.slice(0, 7)),
      ),
    };
  },
  save_anamnesis: async (a) => {
    const p = findPatient(a.patientId);
    if (p.inTrash) fail("PATIENT_IN_TRASH", "Il paziente è nel cestino.");
    if (a.base !== p.anamnesis.updatedAt) stale();
    const x = a.anamnesis;
    p.anamnesis = {
      allergies: x.allergies.trim(), conditions: x.conditions.trim(), medications: x.medications.trim(),
      clinicalNotes: x.clinicalNotes.trim(), updatedAt: nextVersion(),
    };
    return { ...p.anamnesis };
  },
  backup_config: async (a) => {
    return {
      ...backup, defaultFolder: DEFAULT_BACKUP_FOLDER, folderAvailable: !params.has("discoassente"),
      sameDisk: backup.folder.startsWith("C:"),
    };
  },
  configure_backup: async (a) => {
    const folder = String(a.folder ?? "");
    if (!folder) fail("INVALID_INPUT", "La cartella non esiste: collega il disco del backup e riprova.");
    Object.assign(backup, { enabled: true, folder, time: String(a.time), taskActive: true });
    await wait(900);
    return { atMs: Date.now(), ok: true, warning: false, message: "OK backup completo: 11 documenti (11 nuovi), 68000000 byte copiati in 900 ms (app aperta, snapshot di 0 minuti fa)" };
  },
  run_backup_now: async (a) => {
    if (!backup.enabled) fail("INVALID_STATE", "Il backup notturno non è attivo.");
    await wait(700);
    if (params.has("discoassente")) fail("IO_ERROR", "Backup non riuscito: cartella del backup non trovata: il disco del backup è collegato?.");
    return { atMs: Date.now(), ok: true, warning: false, message: "OK backup completo: 11 documenti (0 nuovi), 1843200 byte copiati in 700 ms (app aperta, snapshot di 0 minuti fa)" };
  },
  disable_backup: async (a) => {
    Object.assign(backup, { enabled: false, taskActive: false });
    return;
  },
  verify_backup: (a) => openBackup(a, false),
  restore_backup: (a) => openBackup(a, true),
  set_tooth: async (a) => {
    const p = findPatient(a.patientId);
    if (p.inTrash) fail("PATIENT_IN_TRASH", "Il paziente è nel cestino.");
    const tooth = Number(a.tooth);
    if (!isTooth(tooth)) fail("INVALID_INPUT", "Dato non valido: numero di dente non valido (numerazione FDI, es. 36).");
    const order = ["carie", "otturazione", "devitalizzato", "corona", "ponte", "impianto", "da_estrarre", "mancante"];
    const conditions = [...new Set(a.conditions)].sort((x, y) => order.indexOf(x) - order.indexOf(y));
    p.chart = p.chart.filter((t) => t.tooth !== tooth);
    if (conditions.length) p.chart = [...p.chart, { tooth, conditions }].sort((x, y) => x.tooth - y.tooth);
    return conditions;
  },
  set_document_teeth: async (a) => {
    const d = documents.find((x) => x.id === a.docId && !x.deletedAt) ?? fail("NOT_FOUND", "Elemento non trovato.");
    const teeth = [...new Set(a.teeth)].sort((x, y) => x - y);
    if (teeth.some((t) => !isTooth(t))) fail("INVALID_INPUT", "Dato non valido: numero di dente non valido (numerazione FDI, es. 36).");
    d.teeth = teeth;
    return teeth;
  },
  set_document_rotation: async (a) => {
    const d = documents.find((x) => x.id === a.docId && !x.deletedAt) ?? fail("NOT_FOUND", "Elemento non trovato.");
    if (![0, 90, 180, 270].includes(a.rotation)) fail("INVALID_INPUT", "Dato non valido: orientamento non valido.");
    d.rotation = a.rotation;
  },
  record_document_print: async (a) => {
    if (!documents.some((x) => x.id === a.docId && !x.deletedAt)) fail("NOT_FOUND", "Elemento non trovato.");
  },
  set_privacy: async (a) => {
    const p = findPatient(a.patientId);
    if (p.inTrash) fail("PATIENT_IN_TRASH", "Il paziente è nel cestino.");
    p.privacy = { signedOn: a.signedOn || null, documentId: a.documentId || null };
    return { ...p.privacy };
  },
  get_print_templates: async (a) => {
    return { ...templates };
  },
  set_print_templates: async (a) => {
    Object.assign(templates, a.templates);
    return { ...templates };
  },
  get_trash_settings: async (a) => {
    return { ...trashSettings };
  },
  set_trash_settings: async (a) => {
    if (a.password !== MOCK_PASSWORD) fail("WRONG_PASSWORD", "La password non è corretta.");
    Object.assign(trashSettings, { retentionDays: a.retentionDays ?? null, requirePassword: Boolean(a.requirePassword) });
    return { ...trashSettings };
  },
  export_archive_zip: async (a) => {
    await wait(800);
    if (a.password !== MOCK_PASSWORD) fail("WRONG_PASSWORD", "La password non è corretta.");
    return { files: documents.length + 5, bytes: documents.reduce((s, d) => s + d.sizeBytes, 0) };
  },
  uninstall_app: async (a) => {
    if (a.deleteData && a.password !== MOCK_PASSWORD) fail("WRONG_PASSWORD", "La password non è corretta.");
    return fail("INVALID_STATE", "Disinstallatore non trovato: funziona solo nell'app installata. Usa Impostazioni di Windows → App.");
  },
  export_logs: async (a) => {
    await wait(300);
    return 12;
  },
  problem_report: async (a) => mockProblemReport(a.description, a.logsFile),
  open_problem_email: async (a) => {
    const r = mockProblemReport(a.description, a.logsFile);
    console.info("[simulazione] email a", r.to ?? "(nessuno)", r.subject);
    return { complete: r.body.length < 1500 };
  },
  open_document: async (a) => {
    const d = documents.find((x) => x.id === a.id && !x.deletedAt) ?? fail("NOT_FOUND", "Elemento non trovato.");
    return (d.mimeType === "application/pdf" ? fakePdf(d.originalFilename) : await fakeRadiograph(d.originalFilename));
  },
};

export async function mockInvoke<K extends Command>(cmd: K, a?: ArgsOf<K>): Promise<RetOf<K>> {
  await wait(cmd === "unlock" || cmd === "setup_vault" ? 450 : cmd === "export_patient_zip" ? 900 : 60);
  if (!["status", "setup_vault", "unlock", "lock_vault", "recover_vault", "get_preferences", "read_license", "verify_backup", "restore_backup", "problem_report", "open_problem_email"].includes(cmd)) requireUnlocked();
  return handlers[cmd]((a ?? {}) as ArgsOf<K>);
}


/** Le endorali aprono la radiografia disegnata, le altre immagini un'arcata stilizzata. Byte PNG. */
async function fakeRadiograph(label: string): Promise<ArrayBuffer> {
  const xray = /^(endorale|bite-wing)/i.test(label);
  const c = document.createElement("canvas");
  c.width = xray ? 1200 : 1600;
  c.height = 900;
  const g = c.getContext("2d")!;
  if (xray) {
    const img = new Image();
    img.src = `data:image/svg+xml,${encodeURIComponent(DEMO_XRAY)}`;
    await img.decode();
    g.drawImage(img, 0, 0);
  } else {
    const bg = g.createRadialGradient(800, 450, 100, 800, 450, 900);
    bg.addColorStop(0, "#3a3f42");
    bg.addColorStop(1, "#0d0f10");
    g.fillStyle = bg;
    g.fillRect(0, 0, 1600, 900);
    for (let i = 0; i < 16; i++) {
      const x = 180 + i * 78;
      const y = 450 + Math.sin((i / 15) * Math.PI) * -120;
      const tooth = g.createLinearGradient(x, y - 160, x, y + 160);
      tooth.addColorStop(0, "#f2f2ee");
      tooth.addColorStop(1, "#8d918f");
      g.fillStyle = tooth;
      g.beginPath();
      g.ellipse(x, y, 30, 150, 0, 0, Math.PI * 2);
      g.fill();
    }
  }
  g.fillStyle = "#cfd6d4";
  g.font = `${xray ? 18 : 28}px sans-serif`;
  g.fillText(`[simulazione] ${label}`, xray ? 24 : 40, xray ? 880 : 860);
  const blob = await new Promise<Blob>((r) => c.toBlob((b) => r(b!), "image/png"));
  return blob.arrayBuffer();
}

/** PDF minimo valido di una pagina. */
function fakePdf(label: string): ArrayBuffer {
  const text = `[simulazione] ${label}`.replace(/[()\\]/g, "");
  const stream = `BT /F1 18 Tf 60 780 Td (${text}) Tj ET`;
  const objs = [
    "<< /Type /Catalog /Pages 2 0 R >>",
    "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>",
    `<< /Length ${stream.length} >>\nstream\n${stream}\nendstream`,
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
  ];
  let out = "%PDF-1.4\n";
  const offsets: number[] = [];
  objs.forEach((o, i) => {
    offsets.push(out.length);
    out += `${i + 1} 0 obj\n${o}\nendobj\n`;
  });
  const xref = out.length;
  out += `xref\n0 ${objs.length + 1}\n0000000000 65535 f \n`;
  offsets.forEach((o) => (out += `${String(o).padStart(10, "0")} 00000 n \n`));
  out += `trailer\n<< /Size ${objs.length + 1} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF`;
  return new TextEncoder().encode(out).buffer as ArrayBuffer;
}

export async function mockListen<T>(event: string, handler: (payload: T) => void) {
  const set = listeners.get(event) ?? new Set();
  set.add(handler as (p: unknown) => void);
  listeners.set(event, set);
  return () => set.delete(handler as (p: unknown) => void);
}

/** Una versione dopo quella attuale, per l'aggiornamento simulato. */
const updateVersion = version.replace(/\d+$/, (n) => String(Number(n) + 1));

/** Come `problem_texts` in Rust (`commands/support.rs`), con dati tecnici finti. */
function mockProblemReport(description: string, logsFile: string | null) {
  const what = description.trim() || "(da scrivere)";
  const name = logsFile?.split(/[\\/]/).pop()?.trim();
  const logs = name ? `Allego i log dell'app: ${name} (senza dati dei pazienti).` : "Non ho allegato i log dell'app.";
  const body =
    `Buongiorno,\nho un problema con MedNagement.\n\nCosa stavo facendo e cosa è successo:\n${what}\n\n${logs}\n\n` +
    `—\nDati tecnici (senza dati dei pazienti)\nMedNagement ${version} (simulazione), archivio versione 14\nWindows 11 (simulazione)\nWebView2 non nota\nData e ora: adesso\n`;
  return { to: "giuliopongetti@gmail.com", subject: `MedNagement ${version}: segnalazione di un problema`, body };
}
