// API simulata, SOLO per `npm run dev` aperto in un browser: permette di vedere e provare
// le schermate senza Tauri. Dati inventati, nulla viene salvato. Non entra nella build
// (viene importata dinamicamente solo con `import.meta.env.DEV`).
//
// Password dell'archivio simulato: "prova prova 123". Nell'indirizzo: `?nuovo` parte da un
// archivio da creare, `?audit` simula il registro alterato.

import type { CommandError, DocumentInfo, Patient } from "./types";

const MOCK_PASSWORD = "prova prova 123";
const params = new URLSearchParams(location.search);
const state = { initialized: !params.has("nuovo"), unlocked: false, failures: 0 };

const now = new Date().toISOString();
const patients: Patient[] = [
  { id: "p1", firstName: "Mario", lastName: "Rossi", birthDate: "1958-03-14", fiscalCode: "RSSMRA58C14H501X", notes: "Allergia alla penicillina.\nPortatore di protesi mobile superiore.", createdAt: now, inTrash: false },
  { id: "p2", firstName: "Maria Grazia", lastName: "De Luca", birthDate: "1972-11-02", fiscalCode: "DLCMGR72S42F839K", notes: "", createdAt: now, inTrash: false },
  { id: "p3", firstName: "Giovanni", lastName: "Esposito", birthDate: "1990-06-21", fiscalCode: null, notes: "", createdAt: now, inTrash: false },
  { id: "p4", firstName: "Francesca", lastName: "Romano", birthDate: "2011-01-30", fiscalCode: null, notes: "", createdAt: now, inTrash: false },
  { id: "p5", firstName: "Luca", lastName: "Rossini", birthDate: "1985-09-09", fiscalCode: null, notes: "", createdAt: now, inTrash: false },
];

const doc = (id: string, patientId: string, name: string, mime: string, tag: DocumentInfo["categoryTag"], size: number, date: string): DocumentInfo => ({
  id, patientId, originalFilename: name, mimeType: mime, categoryTag: tag, sizeBytes: size, createdAt: date, deletedAt: null,
});
const documents: DocumentInfo[] = [
  doc("d1", "p1", "Panoramica 2024.jpg", "image/jpeg", "Panoramica", 2_480_000, "2024-02-12T09:30:00Z"),
  doc("d2", "p1", "Endorale 36.png", "image/png", "Endorale", 640_000, "2024-05-03T10:10:00Z"),
  doc("d3", "p1", "Endorale 46 controllo.png", "image/png", "Endorale", 610_000, "2025-01-20T15:00:00Z"),
  doc("d4", "p1", "Consenso informato implantologia.pdf", "application/pdf", "Consenso", 182_000, "2025-01-20T15:05:00Z"),
  doc("d5", "p1", "Arcata superiore.stl", "model/stl", "Scan 3D", 48_200_000, "2025-03-01T11:00:00Z"),
  doc("d6", "p2", "Preventivo ortodonzia.pdf", "application/pdf", "Preventivo", 95_000, "2025-06-10T09:00:00Z"),
];

const listeners = new Map<string, Set<(p: unknown) => void>>();

function fail(code: CommandError["code"], message: string, detail?: string): never {
  throw { code, message, detail } satisfies CommandError;
}
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
function requireUnlocked() {
  if (!state.unlocked) fail("LOCKED", "Archivio bloccato.");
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
  if (!["status", "setup_vault", "unlock", "lock_vault"].includes(cmd)) requireUnlocked();
  const ok = undefined as T;
  switch (cmd) {
    case "status":
      return { initialized: state.initialized, unlocked: state.unlocked } as T;
    case "setup_vault":
      if ([...String(a.password ?? "")].length < 10) fail("INVALID_INPUT", "Password troppo corta (minimo 10 caratteri).");
      Object.assign(state, { initialized: true, unlocked: true });
      return { auditOk: true, auditMessage: null, auditRowId: null } as T;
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

    case "search_patients": {
      const terms = String(a.query ?? "").toLowerCase().split(/\s+/).filter(Boolean);
      if (terms.length === 0) return [] as T;
      return patients
        .filter((p) => !p.inTrash && terms.every((t) => `${p.lastName} ${p.firstName} ${p.fiscalCode ?? ""}`.toLowerCase().includes(t)))
        .map(({ id, firstName, lastName, birthDate }) => ({ id, firstName, lastName, birthDate })) as T;
    }
    case "get_patient":
      return { ...findPatient(a.id) } as T;
    case "create_patient": {
      const fiscalCode = checkCf(a.fiscalCode);
      const p: Patient = {
        id: `p${patients.length + 1}-${Date.now()}`,
        firstName: String(a.firstName), lastName: String(a.lastName), birthDate: String(a.birthDate),
        fiscalCode, notes: "", createdAt: new Date().toISOString(), inTrash: false,
      };
      patients.push(p);
      return p.id as T;
    }
    case "update_patient": {
      const p = findPatient(a.id);
      const fiscalCode = checkCf(a.fiscalCode, p.id);
      Object.assign(p, { firstName: a.firstName, lastName: a.lastName, birthDate: a.birthDate, fiscalCode, notes: a.notes });
      return ok;
    }
    case "delete_patient": {
      const p = findPatient(a.id);
      p.inTrash = true;
      documents.filter((d) => d.patientId === p.id && !d.deletedAt).forEach((d) => (d.deletedAt = new Date().toISOString()));
      return ok;
    }
    case "restore_patient": {
      const p = findPatient(a.id);
      p.inTrash = false;
      documents.filter((d) => d.patientId === p.id).forEach((d) => (d.deletedAt = null));
      return ok;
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
    case "export_patient_zip": {
      const list = documents.filter((d) => d.patientId === a.patientId && !d.deletedAt);
      if (!String(a.destPath).toLowerCase().endsWith(".zip")) fail("INVALID_INPUT", "Il file di destinazione deve avere estensione .zip.");
      return { documents: list.length, plainBytes: list.reduce((s, d) => s + d.sizeBytes, 0) } as T;
    }
    default:
      fail("INTERNAL", `Comando non disponibile nella simulazione: ${cmd}`);
  }
}

export async function mockListen<T>(event: string, handler: (payload: T) => void) {
  const set = listeners.get(event) ?? new Set();
  set.add(handler as (p: unknown) => void);
  listeners.set(event, set);
  return () => set.delete(handler as (p: unknown) => void);
}
