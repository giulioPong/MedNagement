// API simulata, SOLO per `npm run dev` aperto in un browser: permette di vedere e provare
// le schermate senza Tauri. Dati inventati, nulla viene salvato. Non entra nella build
// (viene importata dinamicamente solo con `import.meta.env.DEV`).
//
// Password dell'archivio simulato: "prova prova 123". Nell'indirizzo: `?nuovo` parte da un
// archivio da creare, `?audit` simula il registro alterato.

import type { ClinicalSummary, CommandError, DocumentInfo, NoteInput, Patient, PatientNote, Preferences, PrintTemplates, ToothCondition } from "./types";
import { isTooth } from "../teeth";
import { lastVisitOf } from "../components/ClinicalSummaryLine";

const MOCK_PASSWORD = "prova prova 123";
const MOCK_RECOVERY_KEY = "ABCD-EFGH-JKMN-PQRS-TVWX-YZ01-2345-6789";
const params = new URLSearchParams(location.search);
const state = { initialized: !params.has("nuovo"), unlocked: false, failures: 0 };

const now = new Date().toISOString();
const emptyAnamnesis = (): Patient["anamnesis"] => ({ allergies: "", conditions: "", medications: "", clinicalNotes: "", updatedAt: null });
/** Il riassunto si calcola a ogni lettura, come in Rust. */
type MockPatient = Omit<Patient, "summary">;
const patients: MockPatient[] = [
  { id: "p1", firstName: "Mario", lastName: "Rossi", birthDate: "1958-03-14", fiscalCode: "RSSMRA58C14H501X", createdAt: now, updatedAt: now, inTrash: false, phone: null, email: null, address: null, sex: null, birthPlace: null, birthPlaceCode: null, anamnesis: emptyAnamnesis(), chart: [], privacy: { signedOn: null, documentId: null } },
  { id: "p2", firstName: "Maria Grazia", lastName: "De Luca", birthDate: "1972-11-02", fiscalCode: "DLCMGR72S42F839K", createdAt: now, updatedAt: now, inTrash: false, phone: null, email: null, address: null, sex: null, birthPlace: null, birthPlaceCode: null, anamnesis: emptyAnamnesis(), chart: [], privacy: { signedOn: null, documentId: null } },
  { id: "p3", firstName: "Giovanni", lastName: "Esposito", birthDate: "1990-06-21", fiscalCode: null, createdAt: now, updatedAt: now, inTrash: false, phone: null, email: null, address: null, sex: null, birthPlace: null, birthPlaceCode: null, anamnesis: emptyAnamnesis(), chart: [], privacy: { signedOn: null, documentId: null } },
  { id: "p4", firstName: "Francesca", lastName: "Romano", birthDate: "2011-01-30", fiscalCode: null, createdAt: now, updatedAt: now, inTrash: false, phone: null, email: null, address: null, sex: null, birthPlace: null, birthPlaceCode: null, anamnesis: emptyAnamnesis(), chart: [], privacy: { signedOn: null, documentId: null } },
  { id: "p5", firstName: "Luca", lastName: "Rossini", birthDate: "1985-09-09", fiscalCode: null, createdAt: now, updatedAt: now, inTrash: false, phone: null, email: null, address: null, sex: null, birthPlace: null, birthPlaceCode: null, anamnesis: emptyAnamnesis(), chart: [], privacy: { signedOn: null, documentId: null } },
];

const doc = (id: string, patientId: string, name: string, mime: string, tag: DocumentInfo["categoryTag"], size: number, date: string): DocumentInfo => ({
  id, patientId, originalFilename: name, mimeType: mime, categoryTag: tag, sizeBytes: size, createdAt: date, deletedAt: null, teeth: [],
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
patients.push({ id: "p9", firstName: "Maria Grazia", lastName: "De Luca", birthDate: "1972-11-02", fiscalCode: "DLCMGR72S42F839K", createdAt: now, updatedAt: now, inTrash: true, phone: null, email: null, address: null, sex: null, birthPlace: null, birthPlaceCode: null, anamnesis: emptyAnamnesis(), chart: [], privacy: { signedOn: null, documentId: null } });
trashedAt.set("p9", daysAgo(3));
patients.push({ id: "p8", firstName: "Paolo", lastName: "Gallo", birthDate: "1949-07-07", fiscalCode: null, createdAt: now, updatedAt: now, inTrash: true, phone: null, email: null, address: null, sex: null, birthPlace: null, birthPlaceCode: null, anamnesis: emptyAnamnesis(), chart: [], privacy: { signedOn: null, documentId: null } });
trashedAt.set("p8", daysAgo(12));
documents.push(doc("d8", "p8", "Panoramica 2019.jpg", "image/jpeg", "Panoramica", 2_100_000, "2019-04-02T09:00:00Z"));
documents[documents.length - 1].deletedAt = daysAgo(12);
withPatient.add("d8");
documents.find((d) => d.id === "d3")!.deletedAt = daysAgo(25);

const prefs: Preferences = {
  idleTimeoutMinutes: 15, fontScale: "normal", checkUpdatesOnStart: true, theme: "dark", studioName: "", patientTab: "overview", lockOnSessionEvents: true,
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
const opened = new Map<string, string>([["p2", daysAgo(1)], ["p1", daysAgo(3)]]);
const audit = {
  ok: true, message: null as string | null, checkedAtMs: Date.now() - 40 * 60_000, events: 1287,
  full: false, fullCheckAtMs: Date.now() - 3 * 86_400_000 as number | null,
};
const quarantine = [
  { name: "7c9e6679-7425-40de-944b-e07fc1f90ae7.enc", encryptedBytes: 2_310_000, modifiedMs: Date.now() - 5 * 86_400_000, kind: "jpg", readable: true },
  { name: "16fd2706-8baf-433b-82eb-8c7fada847da.enc", encryptedBytes: 190_000, modifiedMs: Date.now() - 5 * 86_400_000, kind: "pdf", readable: true },
];

const listeners = new Map<string, Set<(p: unknown) => void>>();

function fail(code: CommandError["code"], message: string, detail?: string): never {
  throw { code, message, detail } satisfies CommandError;
}
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
function requireUnlocked() {
  if (!state.unlocked) fail("LOCKED", "Archivio bloccato.");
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
/** Come `Db::clinical_summary` in Rust. */
function summaryOf(id: string): ClinicalSummary {
  const p = patients.find((x) => x.id === id);
  const raw = (p?.anamnesis.allergies ?? "").replace(/\s+/g, " ").trim();
  const allergies = !raw ? null : raw.length > 60 ? `${raw.slice(0, 59).trimEnd()}…` : raw;
  const toTreat = (p?.chart ?? []).filter((t) => t.conditions.some((c) => c === "carie" || c === "da_estrarre")).map((t) => t.tooth);
  return { allergies, toTreat: toTreat.sort((x, y) => x - y), ...lastVisitOf(notes.filter((n) => n.patientId === id)) };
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

export async function mockInvoke<T>(cmd: string, a: Record<string, unknown> = {}): Promise<T> {
  await wait(cmd === "unlock" || cmd === "setup_vault" ? 450 : cmd === "export_patient_zip" ? 900 : 60);
  if (!["status", "setup_vault", "unlock", "lock_vault", "recover_vault", "get_preferences", "read_license", "verify_backup", "restore_backup"].includes(cmd)) requireUnlocked();
  const ok = undefined as T;
  switch (cmd) {
    case "status":
      return { initialized: state.initialized, unlocked: state.unlocked, hasRecovery: state.initialized } as T;
    case "setup_vault":
      if ([...String(a.password ?? "")].length < 10) fail("INVALID_INPUT", "Password troppo corta (minimo 10 caratteri).");
      Object.assign(state, { initialized: true, unlocked: true });
      return { auditOk: true, auditMessage: null, auditRowId: null, recoveryKey: MOCK_RECOVERY_KEY } as T;
    case "unlock":
      if (state.failures >= 5) fail("TOO_MANY_ATTEMPTS", "Troppi tentativi: riprova tra 30 secondi.", "30");
      if (a.password !== MOCK_PASSWORD) {
        state.failures++;
        fail("WRONG_PASSWORD", "Password errata.");
      }
      Object.assign(state, { failures: 0, unlocked: true });
      return (params.has("audit")
        ? { auditOk: false, auditMessage: "Registro degli accessi non coerente: catena spezzata alla riga 412", auditRowId: 412 }
        : { auditOk: true, auditMessage: null, auditRowId: null }) as T;
    case "lock_vault":
      state.unlocked = false;
      listeners.get("vault-locked")?.forEach((h) => h(null));
      return ok;
    case "keep_alive":
      return ok;
    case "recover_vault":
      if (state.unlocked) fail("INVALID_STATE", "L'archivio è già aperto: cambia la password dalle Impostazioni.");
      if (String(a.recoveryKey).replace(/[^0-9A-Za-z]/g, "").length !== 32)
        fail("INVALID_INPUT", "Chiave di recupero non valida: controlla di averla copiata tutta (32 lettere e cifre, a gruppi di 4).");
      if (String(a.recoveryKey).toUpperCase() !== MOCK_RECOVERY_KEY) fail("WRONG_PASSWORD", "Chiave di recupero errata.");
      if ([...String(a.newPassword ?? "")].length < 10) fail("INVALID_INPUT", "Password troppo corta (minimo 10 caratteri).");
      state.unlocked = true;
      return { auditOk: true, auditMessage: null, auditRowId: null } as T;
    case "regenerate_recovery_key":
      await wait(450);
      if (a.password !== MOCK_PASSWORD) fail("WRONG_PASSWORD", "La password non è corretta.");
      return "7K3Q-9XMT-0P2A-H6WN-4RZB-8CJD-1FVE-5GSY" as T;

    case "search_patients": {
      const terms = String(a.query ?? "").toLowerCase().split(/\s+/).filter(Boolean);
      if (terms.length === 0) return [] as T;
      return patients
        .filter((p) => !p.inTrash && terms.every((t) => `${p.lastName} ${p.firstName} ${p.fiscalCode ?? ""}`.toLowerCase().includes(t)))
        .map(({ id, firstName, lastName, birthDate }) => ({ id, firstName, lastName, birthDate, summary: summaryOf(id) })) as T;
    }
    case "get_patient":
      opened.set(String(a.id), new Date().toISOString());
      return { ...structuredClone(findPatient(a.id)), summary: summaryOf(String(a.id)) } as T;
    case "create_patient": {
      const fiscalCode = checkCf(a.fiscalCode);
      const p: MockPatient = {
        id: `p${patients.length + 1}-${Date.now()}`,
        firstName: String(a.firstName), lastName: String(a.lastName), birthDate: String(a.birthDate),
        fiscalCode, createdAt: new Date().toISOString(), updatedAt: new Date().toISOString(), inTrash: false, anamnesis: emptyAnamnesis(),
        chart: [], privacy: { signedOn: null, documentId: null },
        phone: (a.phone as string | null) || null, email: (a.email as string | null) || null,
        address: (a.address as string | null) || null,
        ...birthFields(a),
      };
      patients.push(p);
      return p.id as T;
    }
    case "update_patient": {
      const p = findPatient(a.id);
      const fiscalCode = checkCf(a.fiscalCode, p.id);
      Object.assign(p, {
        firstName: a.firstName, lastName: a.lastName, birthDate: a.birthDate, fiscalCode, updatedAt: new Date().toISOString(),
        phone: (a.phone as string | null) || null, email: (a.email as string | null) || null,
        address: (a.address as string | null) || null,
        ...birthFields(a),
      });
      return ok;
    }
    case "delete_patient": {
      const p = findPatient(a.id);
      p.inTrash = true;
      trashedAt.set(p.id, new Date().toISOString());
      documents
        .filter((d) => d.patientId === p.id && !d.deletedAt)
        .forEach((d) => {
          d.deletedAt = new Date().toISOString();
          withPatient.add(d.id);
        });
      return ok;
    }
    case "restore_patient": {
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
      return ok;
    }
    case "list_trash":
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
      } as T;
    case "purge_trash": {
      await wait(450);
      if (trashSettings.requirePassword && a.password !== MOCK_PASSWORD) fail("WRONG_PASSWORD", "La password non è corretta.");
      const docIds = new Set(a.documentIds as string[]);
      const patIds = new Set(a.patientIds as string[]);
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
      return { documents: docs, patients: pats, failedFiles: 0, deferredFiles: 0, skipped: 0 } as T;
    }
    case "change_password":
      await wait(450);
      if (a.oldPassword !== MOCK_PASSWORD) fail("WRONG_PASSWORD", "Password errata.");
      if ([...String(a.newPassword ?? "")].length < 10) fail("INVALID_INPUT", "Password troppo corta (minimo 10 caratteri).");
      return ok;
    case "export_audit_csv":
      return { rows: 128, auditOk: !params.has("audit"), auditMessage: params.has("audit") ? "Registro degli accessi non coerente: catena spezzata alla riga 412" : null } as T;
    case "preview_import":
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
      } as T;
    case "import_directory": {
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
      } as T;
    }

    case "list_documents":
      return documents.filter((d) => d.patientId === a.patientId && !d.deletedAt && (!a.tag || d.categoryTag === a.tag)) as T;
    case "delete_document": {
      const d = documents.find((x) => x.id === a.id) ?? fail("NOT_FOUND", "Elemento non trovato.");
      d.deletedAt = new Date().toISOString();
      return ok;
    }
    case "restore_document": {
      const d = documents.find((x) => x.id === a.id) ?? fail("NOT_FOUND", "Elemento non trovato.");
      d.deletedAt = null;
      return ok;
    }
    case "update_document_category": {
      const d = documents.find((x) => x.id === a.docId) ?? fail("NOT_FOUND", "Elemento non trovato.");
      if (d.deletedAt) fail("INVALID_STATE", "Operazione non consentita: il documento è nel cestino.");
      d.categoryTag = a.category as DocumentInfo["categoryTag"];
      return ok;
    }
    case "reassign_document": {
      const d = documents.find((x) => x.id === a.docId) ?? fail("NOT_FOUND", "Elemento non trovato.");
      if (!patients.some((p) => p.id === a.newPatientId && !p.inTrash)) fail("NOT_FOUND", "Elemento non trovato.");
      d.patientId = String(a.newPatientId);
      return ok;
    }
    case "run_maintenance":
      return { quarantinedFiles: 0, autoPurged: 0, interrupted: false, alreadyRunning: false } as T;
    case "export_patient_zip": {
      const list = documents.filter((d) => d.patientId === a.patientId && !d.deletedAt);
      if (!String(a.destPath).toLowerCase().endsWith(".zip")) fail("INVALID_INPUT", "Il file di destinazione deve avere estensione .zip.");
      return { documents: list.length, plainBytes: list.reduce((s, d) => s + d.sizeBytes, 0) } as T;
    }
    case "upload_documents": {
      const items = (a.items as { path: string; category: DocumentInfo["categoryTag"] }[]) ?? [];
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
      return report as T;
    }
    case "get_preferences":
      return { ...prefs } as T;
    case "set_preferences": {
      const p = a.preferences as typeof prefs;
      if (![5, 10, 15, 30, 0].includes(p.idleTimeoutMinutes)) fail("INVALID_INPUT", "Tempo di blocco non valido.");
      Object.assign(prefs, p);
      return { ...prefs } as T;
    }
    case "backup_status":
      // `?backupko` simula un backup notturno fallito
      return {
        lastSnapshotMs: Date.now() - 12 * 60_000,
        lastBackup: params.has("backupko")
          ? { atMs: Date.now() - 3 * 86_400_000, ok: false, message: "ERRORE cartella di staging non accessibile (dopo 12 ms)" }
          : { atMs: Date.now() - 9 * 3_600_000, ok: true, message: "OK 1843200 byte (app chiusa, database attuale) in 410 ms" },
      } as T;
    case "audit_status":
      return audit as T;
    case "verify_audit_now":
      await wait(500);
      audit.checkedAtMs = Date.now();
      audit.full = true;
      audit.fullCheckAtMs = audit.checkedAtMs;
      return { ...audit } as T;
    case "system_info":
      return { appVersion: "0.3.0", schemaVersion: 10, dataDir: "C:\\Users\\Studio\\AppData\\Roaming\\com.p0ng.mednagement" } as T;
    case "verify_archive": {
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
      } as T;
    }
    case "list_quarantine":
      return quarantine.map((q) => ({ ...q })) as T;
    case "open_quarantined": {
      const q = quarantine.find((x) => x.name === a.name) ?? fail("NOT_FOUND", "Elemento non trovato.");
      return (q.kind === "pdf" ? fakePdf("Documento recuperato") : await fakeRadiograph("Recuperato dalla quarantena")) as T;
    }
    case "restore_quarantined": {
      const i = quarantine.findIndex((x) => x.name === a.name);
      if (i < 0) fail("NOT_FOUND", "Elemento non trovato.");
      const name = String(a.filename ?? "").trim();
      if (!name) fail("INVALID_INPUT", "Scrivi un nome per il documento.");
      const q = quarantine[i];
      const filename = name.includes(".") || !q.kind ? name : `${name}.${q.kind}`;
      const mime = q.kind === "pdf" ? "application/pdf" : q.kind === "dcm" ? "application/dicom" : "image/jpeg";
      const id = q.name.slice(0, 36);
      documents.push(doc(id, String(a.patientId), filename, mime, a.category as DocumentInfo["categoryTag"], q.encryptedBytes, new Date().toISOString()));
      quarantine.splice(i, 1);
      return id as T;
    }
    case "check_update":
      await wait(700);
      // `?offline` simula il computer senza rete; `?aggiornato` nessuna versione nuova
      if (params.has("offline"))
        fail("IO_ERROR", "Non è stato possibile contattare il server degli aggiornamenti: il computer è offline o il server non risponde.");
      return (params.has("aggiornato")
        ? null
        : { version: "0.3.1", currentVersion: "0.3.0", notes: "- Anteprima delle radiografie più veloce\n- Correzioni minori", date: "2026-12-05" }) as T;
    case "install_update": {
      const total = 18_400_000;
      for (let done = 0; done <= total; done += 2_300_000) {
        await wait(250);
        listeners.get("update-progress")?.forEach((h) => h({ done: Math.min(done, total), total }));
      }
      // nella simulazione non si installa nulla: si blocca come farebbe la chiusura vera
      state.unlocked = false;
      listeners.get("vault-locked")?.forEach((h) => h(null));
      return ok;
    }
    case "log_frontend_error":
      console.info("[simulazione] log_frontend_error", a);
      return undefined as T;
    case "read_license":
      return (a.which === "license"
        ? "                                 Apache License\n                           Version 2.0, January 2004\n\n[simulazione: nell'app c'è il testo completo]"
        : "MedNagement - Avvisi e licenze di terze parti\n\n[simulazione: nell'app ci sono tutti i componenti]\n\nreact 19 (pacchetto npm) - MIT\ntauri 2 (crate Rust) - Apache-2.0 OR MIT") as T;
    case "list_patients": {
      const active = patients.filter((p) => !p.inTrash);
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
      } as T;
    }
    case "export_document": {
      await wait(400);
      const d = documents.find((x) => x.id === a.id && !x.deletedAt) ?? fail("NOT_FOUND", "Elemento non trovato.");
      return d.sizeBytes as T;
    }
    case "list_notes":
      return notes
        .filter((n) => n.patientId === a.patientId)
        .sort((x, y) => y.visitDate.localeCompare(x.visitDate) || y.createdAt.localeCompare(x.createdAt))
        .map((n) => ({ ...n, documentIds: n.documentIds.filter((id) => documents.some((d) => d.id === id && !d.deletedAt)) })) as T;
    case "add_note": {
      const p = findPatient(a.patientId);
      if (p.inTrash) fail("PATIENT_IN_TRASH", "Il paziente è nel cestino.");
      const n: PatientNote = { id: `n${Date.now()}`, patientId: p.id, ...checkNote(a.note), createdAt: new Date().toISOString(), updatedAt: null };
      notes.push(n);
      return { ...n } as T;
    }
    case "update_note": {
      const n = notes.find((x) => x.id === a.noteId) ?? fail("NOT_FOUND", "Elemento non trovato.");
      Object.assign(n, checkNote(a.note), { updatedAt: new Date().toISOString() });
      return { ...n } as T;
    }
    case "delete_note": {
      const i = notes.findIndex((x) => x.id === a.noteId);
      if (i < 0) fail("NOT_FOUND", "Elemento non trovato.");
      notes.splice(i, 1);
      return ok;
    }
    case "list_recalls": {
      // stessa regola di Rust (e del riassunto clinico): l'ultimo richiamo non ancora superato
      const latest = new Map<string, PatientNote>();
      for (const id of new Set(notes.map((n) => n.patientId))) {
        const own = notes.filter((n) => n.patientId === id);
        const next = lastVisitOf(own).nextVisit;
        const n = next ? [...own].sort((x, y) => y.visitDate.localeCompare(x.visitDate)).find((x) => x.nextVisitDate === next) : undefined;
        if (n) latest.set(id, n);
      }
      return [...latest.values()]
        .filter((n) => !findPatient(n.patientId).inTrash && n.nextVisitDate! >= dayIso(-90) && n.nextVisitDate! <= dayIso(30))
        .sort((x, y) => x.nextVisitDate!.localeCompare(y.nextVisitDate!))
        .map((n) => {
          const p = findPatient(n.patientId);
          return { patientId: p.id, firstName: p.firstName, lastName: p.lastName, birthDate: p.birthDate, nextVisitDate: n.nextVisitDate, reason: n.reason };
        }) as T;
    }
    case "save_anamnesis": {
      const p = findPatient(a.patientId);
      if (p.inTrash) fail("PATIENT_IN_TRASH", "Il paziente è nel cestino.");
      const x = a.anamnesis as Omit<Patient["anamnesis"], "updatedAt">;
      p.anamnesis = {
        allergies: x.allergies.trim(), conditions: x.conditions.trim(), medications: x.medications.trim(),
        clinicalNotes: x.clinicalNotes.trim(), updatedAt: new Date().toISOString(),
      };
      return { ...p.anamnesis } as T;
    }
    case "backup_config":
      return {
        ...backup, defaultFolder: DEFAULT_BACKUP_FOLDER, folderAvailable: !params.has("discoassente"),
        sameDisk: backup.folder.startsWith("C:"),
      } as T;
    case "configure_backup": {
      const folder = String(a.folder ?? "");
      if (!folder) fail("INVALID_INPUT", "La cartella non esiste: collega il disco del backup e riprova.");
      Object.assign(backup, { enabled: true, folder, time: String(a.time), taskActive: true });
      await wait(900);
      return { atMs: Date.now(), ok: true, message: "OK backup completo: 11 documenti (11 nuovi), 68000000 byte copiati (app aperta) in 900 ms" } as T;
    }
    case "run_backup_now":
      if (!backup.enabled) fail("INVALID_STATE", "Il backup notturno non è attivo.");
      await wait(700);
      if (params.has("discoassente")) fail("IO_ERROR", "Backup non riuscito: cartella del backup non trovata: il disco del backup è collegato?.");
      return { atMs: Date.now(), ok: true, message: "OK backup completo: 11 documenti (0 nuovi), 1843200 byte copiati (app aperta) in 700 ms" } as T;
    case "disable_backup":
      Object.assign(backup, { enabled: false, taskActive: false });
      return ok;
    case "verify_backup":
    case "restore_backup": {
      await wait(900);
      if (a.password !== MOCK_PASSWORD) fail("WRONG_PASSWORD", "Password errata per questa copia: serve la password che l'archivio aveva quando è stata fatta.");
      const hadArchive = state.initialized;
      if (cmd === "restore_backup") {
        if (state.unlocked) fail("INVALID_STATE", "Blocca l'archivio prima di ripristinare una copia.");
        state.initialized = true;
      }
      return {
        patients: patients.filter((p) => !p.inTrash).length, documents: documents.length, missingFiles: 0, auditOk: true,
        setAside: cmd === "restore_backup" && hadArchive ? "archivio-sostituito-2026-12-01_09-30-00" : null,
      } as T;
    }
    case "set_tooth": {
      const p = findPatient(a.patientId);
      if (p.inTrash) fail("PATIENT_IN_TRASH", "Il paziente è nel cestino.");
      const tooth = Number(a.tooth);
      if (!isTooth(tooth)) fail("INVALID_INPUT", "Dato non valido: numero di dente non valido (numerazione FDI, es. 36).");
      const order = ["carie", "otturazione", "devitalizzato", "corona", "ponte", "impianto", "da_estrarre", "mancante"];
      const conditions = [...new Set(a.conditions as ToothCondition[])].sort((x, y) => order.indexOf(x) - order.indexOf(y));
      p.chart = p.chart.filter((t) => t.tooth !== tooth);
      if (conditions.length) p.chart = [...p.chart, { tooth, conditions }].sort((x, y) => x.tooth - y.tooth);
      return conditions as T;
    }
    case "set_document_teeth": {
      const d = documents.find((x) => x.id === a.docId && !x.deletedAt) ?? fail("NOT_FOUND", "Elemento non trovato.");
      const teeth = [...new Set(a.teeth as number[])].sort((x, y) => x - y);
      if (teeth.some((t) => !isTooth(t))) fail("INVALID_INPUT", "Dato non valido: numero di dente non valido (numerazione FDI, es. 36).");
      d.teeth = teeth;
      return teeth as T;
    }
    case "set_privacy": {
      const p = findPatient(a.patientId);
      if (p.inTrash) fail("PATIENT_IN_TRASH", "Il paziente è nel cestino.");
      p.privacy = { signedOn: (a.signedOn as string | null) || null, documentId: (a.documentId as string | null) || null };
      return { ...p.privacy } as T;
    }
    case "get_print_templates":
      return { ...templates } as T;
    case "set_print_templates":
      Object.assign(templates, a.templates as PrintTemplates);
      return { ...templates } as T;
    case "get_trash_settings":
      return { ...trashSettings } as T;
    case "set_trash_settings":
      if (a.password !== MOCK_PASSWORD) fail("WRONG_PASSWORD", "La password non è corretta.");
      Object.assign(trashSettings, { retentionDays: (a.retentionDays as number | null) ?? null, requirePassword: Boolean(a.requirePassword) });
      return { ...trashSettings } as T;
    case "export_archive_zip":
      await wait(800);
      if (a.password !== MOCK_PASSWORD) fail("WRONG_PASSWORD", "La password non è corretta.");
      return { files: documents.length + 5, bytes: documents.reduce((s, d) => s + d.sizeBytes, 0) } as T;
    case "uninstall_app":
      if (a.deleteData && a.password !== MOCK_PASSWORD) fail("WRONG_PASSWORD", "La password non è corretta.");
      return fail("INVALID_STATE", "Disinstallatore non trovato: funziona solo nell'app installata. Usa Impostazioni di Windows → App.");
    case "export_logs":
      await wait(300);
      return 12 as T;
    case "open_document": {
      const d = documents.find((x) => x.id === a.id && !x.deletedAt) ?? fail("NOT_FOUND", "Elemento non trovato.");
      return (d.mimeType === "application/pdf" ? fakePdf(d.originalFilename) : await fakeRadiograph(d.originalFilename)) as T;
    }
    default:
      fail("INTERNAL", `Comando non disponibile nella simulazione: ${cmd}`);
  }
}

/** Immagine finta "da radiografia" (arcata stilizzata), come byte PNG. */
async function fakeRadiograph(label: string): Promise<ArrayBuffer> {
  const c = document.createElement("canvas");
  c.width = 1600;
  c.height = 900;
  const g = c.getContext("2d")!;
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
  g.fillStyle = "#cfd6d4";
  g.font = "28px sans-serif";
  g.fillText(`[simulazione] ${label}`, 40, 860);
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
