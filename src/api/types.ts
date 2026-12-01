// Tipi dei dati scambiati con Rust (`src-tauri/src/commands/dto.rs`, serializzati in camelCase).

export type ErrorCode =
  | "LOCKED"
  | "WRONG_PASSWORD"
  | "TOO_MANY_ATTEMPTS"
  | "INVALID_INPUT"
  | "NOT_FOUND"
  | "INVALID_STATE"
  | "DUPLICATE_FISCAL_CODE"
  | "PATIENT_IN_TRASH"
  | "TOO_LARGE"
  | "CORRUPTED"
  | "FILE_MISSING"
  | "DB_MISSING"
  | "VAULT_MISSING"
  | "VAULT_NOT_EMPTY"
  | "ALREADY_INITIALIZED"
  | "ALREADY_EXISTS"
  | "AUDIT_TAMPERED"
  | "CLEANUP_FAILED"
  | "DB_ERROR"
  | "IO_ERROR"
  | "INTERNAL";

/** Errore restituito da ogni comando: `message` è già pensato per essere mostrato. */
export interface CommandError {
  code: ErrorCode;
  message: string;
  detail?: string;
}

export interface Status {
  initialized: boolean;
  unlocked: boolean;
  /** Esiste una chiave di recupero (`vault.recovery`). */
  hasRecovery: boolean;
}

export interface UnlockInfo {
  auditOk: boolean;
  auditMessage: string | null;
  auditRowId: number | null;
  /** Solo alla creazione dell'archivio: la chiave di recupero da stampare, mostrata una volta. */
  recoveryKey?: string;
}

/** Colpo d'occhio sul caso clinico, ricavato dai dati della scheda. */
export interface ClinicalSummary {
  /** Allergie dell'anamnesi, accorciate. */
  allergies: string | null;
  /** Denti con carie o da estrarre. */
  toTreat: number[];
  lastVisitDate: string | null;
  lastVisitReason: string | null;
  /** Richiamo indicato nell'ultima visita. */
  nextVisit: string | null;
}

export interface PatientHit {
  id: string;
  firstName: string;
  lastName: string;
  birthDate: string;
  summary: ClinicalSummary;
}

export interface Patient {
  id: string;
  firstName: string;
  lastName: string;
  birthDate: string;
  fiscalCode: string | null;
  createdAt: string;
  /** Ultima modifica della scheda (dati, anamnesi, visite, odontogramma, documenti), ISO UTC. */
  updatedAt: string | null;
  inTrash: boolean;
  /** Cellulare, facoltativo. */
  phone: string | null;
  /** Email, facoltativa. */
  email: string | null;
  /** Indirizzo su una riga, facoltativo. */
  address: string | null;
  /** Sesso, facoltativo (serve al codice fiscale). */
  sex: "M" | "F" | null;
  /** Comune o stato di nascita come si legge ("Roma (RM)"), facoltativo. */
  birthPlace: string | null;
  /** Codice catastale del luogo di nascita (`H501`, `Z112`), facoltativo. */
  birthPlaceCode: string | null;
  /** Anamnesi (campi vuoti se mai compilata). */
  anamnesis: Anamnesis;
  /** Odontogramma: i denti con almeno una condizione. */
  chart: ToothState[];
  privacy: Privacy;
  summary: ClinicalSummary;
}

/** Condizioni di un dente, nell'ordine della legenda; uguali a `TOOTH_CONDITIONS` in Rust (lo controlla un test). */
export const TOOTH_CONDITIONS = [
  "carie",
  "otturazione",
  "devitalizzato",
  "corona",
  "ponte",
  "impianto",
  "da_estrarre",
  "mancante",
] as const;
export type ToothCondition = (typeof TOOTH_CONDITIONS)[number];

export interface ToothState {
  /** Numerazione FDI (11–48 permanenti, 51–85 decidui). */
  tooth: number;
  conditions: ToothCondition[];
}

/** Informativa privacy firmata. */
export interface Privacy {
  /** `YYYY-MM-DD` */
  signedOn: string | null;
  documentId: string | null;
}

/** Testi dei moduli da stampare; `null` = testo di serie. */
export interface PrintTemplates {
  consent: string | null;
  privacy: string | null;
}

export interface Anamnesis {
  allergies: string;
  /** Patologie rilevanti. */
  conditions: string;
  /** Terapie / farmaci in corso. */
  medications: string;
  clinicalNotes: string;
  updatedAt: string | null;
}

export type AnamnesisInput = Omit<Anamnesis, "updatedAt">;

/** Annotazione del diario clinico: una visita (o una telefonata, un controllo). */
export interface PatientNote {
  id: string;
  patientId: string;
  /** `YYYY-MM-DD` */
  visitDate: string;
  /** Motivo / prestazione, anche vuoto. */
  reason: string;
  body: string;
  /** Richiamo: quando rivedere il paziente. */
  nextVisitDate: string | null;
  /** Denti (FDI) a cui si riferisce. */
  teeth: number[];
  /** Documenti collegati (fuori dal cestino). */
  documentIds: string[];
  createdAt: string;
  updatedAt: string | null;
}

export type NoteInput = Pick<PatientNote, "visitDate" | "reason" | "body" | "nextVisitDate" | "documentIds" | "teeth">;

/** Richiamo in scadenza (pagina iniziale). */
export interface Recall {
  patientId: string;
  firstName: string;
  lastName: string;
  birthDate: string;
  /** `YYYY-MM-DD` */
  nextVisitDate: string;
  reason: string;
}

/** Ordine mostrato nell'interfaccia; uguale a `CATEGORY_TAGS` in schema.rs (lo controlla un test Rust). */
export const CATEGORY_TAGS = [
  "Panoramica",
  "Endorale",
  "Scan 3D",
  "Foto",
  "Consenso",
  "Preventivo",
  "Certificato",
  "Referto",
  "Documenti cartacei",
  "Altro",
] as const;
export type CategoryTag = (typeof CATEGORY_TAGS)[number];

export interface DocumentInfo {
  id: string;
  patientId: string;
  originalFilename: string;
  mimeType: string;
  categoryTag: CategoryTag;
  sizeBytes: number;
  createdAt: string;
  deletedAt: string | null;
  /** Denti (FDI) a cui si riferisce. */
  teeth: number[];
}

export interface TrashedPatient {
  id: string;
  firstName: string;
  lastName: string;
  birthDate: string;
  fiscalCode: string | null;
  deletedAt: string;
  documents: number;
}

/** Documento cestinato da solo, con il nome del suo paziente. */
export interface TrashedDocument extends DocumentInfo {
  patientFirstName: string;
  patientLastName: string;
}

export interface Trash {
  patients: TrashedPatient[];
  documents: TrashedDocument[];
}

// ───── impostazioni ─────

export type FontScale = "normal" | "large";
export type Theme = "dark" | "light";
/** Minuti di inattività prima del blocco; 0 = mai (restano Win+L e sospensione). */
export const IDLE_TIMEOUT_CHOICES = [5, 10, 15, 30, 0] as const;

export type PatientSort = "created" | "lastOpened" | "name" | "youngest" | "oldest";
/** Tab della scheda del paziente. */
export type PatientTab = "overview" | "chart" | "diary" | "documents";

export interface PatientListItem {
  id: string;
  firstName: string;
  lastName: string;
  birthDate: string;
  createdAt: string;
  /** Ultima apertura della scheda, se mai aperta. */
  lastOpened: string | null;
  documents: number;
  summary: ClinicalSummary;
}

export interface PatientList {
  items: PatientListItem[];
  total: number;
}

export interface Preferences {
  idleTimeoutMinutes: number;
  fontScale: FontScale;
  /** Controllo degli aggiornamenti dopo lo sblocco (una richiesta a GitHub). */
  checkUpdatesOnStart: boolean;
  theme: Theme;
  /** Nome dello studio, mostrato nella schermata iniziale e in alto ("" = non impostato). */
  studioName: string;
  /** Tab della scheda del paziente aperta all'ingresso (l'ultima consultata). */
  patientTab: PatientTab;
  /** Win+L, blocco dello schermo e sospensione chiudono l'archivio (di serie sì). */
  lockOnSessionEvents: boolean;
}

export interface UpdateInfo {
  version: string;
  currentVersion: string;
  notes: string | null;
  /** `YYYY-MM-DD` */
  date: string | null;
}

export interface LastBackup {
  atMs: number;
  ok: boolean;
  message: string;
}

export interface BackupStatus {
  /** Ultimo snapshot scritto dall'app (al blocco o ogni 30 minuti). */
  lastSnapshotMs: number | null;
  /** Ultimo backup notturno, se ne è mai girato uno. */
  lastBackup: LastBackup | null;
}

export interface BackupConfig {
  /** Backup notturno attivo (si attiva da solo alla prima apertura, salvo "Disattiva"). */
  enabled: boolean;
  /** Cartella usata, o quella che si userebbe (il backup va in `MedNagement-backup` lì dentro). */
  folder: string | null;
  /** Cartella predefinita: quella dell'utente di Windows. */
  defaultFolder: string | null;
  /** `HH:MM` */
  time: string;
  /** L'attività pianificata di Windows esiste. */
  taskActive: boolean;
  /** Il disco del backup è raggiungibile adesso. */
  folderAvailable: boolean;
  /** Stesso disco dei dati (non protegge da un guasto). */
  sameDisk: boolean;
}

/** Copia dell'archivio aperta (verifica o ripristino). */
export interface RestoreReport {
  patients: number;
  documents: number;
  missingFiles: number;
  auditOk: boolean;
  /** Solo dopo un ripristino: cartella con l'archivio messo da parte. */
  setAside: string | null;
}

export interface AuditStatus {
  ok: boolean;
  message: string | null;
  checkedAtMs: number;
  /** Righe del registro. */
  events: number | null;
  /** `true`: controllate tutte le righe; `false`: solo le nuove dopo il checkpoint. */
  full: boolean;
  /** Ultimo controllo completo riuscito. */
  fullCheckAtMs: number | null;
}

export interface SystemInfo {
  appVersion: string;
  schemaVersion: number;
  dataDir: string;
}

export interface IntegrityProblem {
  documentId: string;
  patientId: string;
  patientName: string;
  filename: string;
  inTrash: boolean;
  problem: "missing" | "corrupted" | "mismatch";
}

export interface IntegrityReport {
  checked: number;
  bytes: number;
  problems: IntegrityProblem[];
  orphans: number;
  quarantined: number;
}

export interface QuarantinedFile {
  name: string;
  encryptedBytes: number;
  modifiedMs: number | null;
  /** Estensione riconosciuta dal contenuto (`jpg`, `pdf`, `dcm`…). */
  kind: string | null;
  readable: boolean;
}

/** Impostazioni del cestino. */
export interface TrashSettings {
  /** Giorni dopo cui il cestino si svuota da solo; `null` = mai. */
  retentionDays: number | null;
  /** Serve la password per eliminare definitivamente. */
  requirePassword: boolean;
}

/** Esito di un'eliminazione definitiva dal cestino. */
export interface PurgeResult {
  documents: number;
  patients: number;
  /** File non rimossi: restano nel cestino, si può riprovare. */
  failedFiles: number;
  /** Eliminati, con un file da finire di pulire al prossimo sblocco. */
  deferredFiles: number;
  /** Non più nel cestino (ripristinati nel frattempo). */
  skipped: number;
}

/** Elemento da caricare (file o cartella) con la sua categoria. */
export interface UploadItem {
  path: string;
  category: CategoryTag;
}

/** Copia completa dell'archivio cifrato in uno ZIP. */
export interface ArchiveExport {
  files: number;
  bytes: number;
}

export interface UploadReport {
  uploaded: { id: string; name: string }[];
  failed: { name: string; code: ErrorCode; message: string }[];
}

export interface ExportResult {
  documents: number;
  plainBytes: number;
}

export interface AuditExportResult {
  rows: number;
  auditOk: boolean;
  auditMessage: string | null;
}

export interface MaintenanceReport {
  /** File senza riga nel database spostati in quarantena. */
  quarantinedFiles: number;
  /** Elementi eliminati dallo svuotamento automatico del cestino. */
  autoPurged: number;
  /** Interrotta dal blocco dell'archivio. */
  interrupted: boolean;
  /** Un'altra manutenzione era già in corso. */
  alreadyRunning: boolean;
}

export interface ImportIssue {
  folder: string;
  file: string | null;
  code: ErrorCode;
  message: string;
}

export interface ImportPatient {
  folder: string;
  lastName: string;
  firstName: string;
  birthDate: string;
  fiscalCode: string | null;
  existingId: string | null;
  files: number;
  bytes: number;
}

export interface ImportPreview {
  patients: ImportPatient[];
  problems: ImportIssue[];
  totalFiles: number;
  totalBytes: number;
}

export interface ImportReport {
  patientsCreated: number;
  patientsMatched: number;
  uploaded: number;
  duplicates: ImportIssue[];
  failed: ImportIssue[];
}

export interface Progress {
  done: number;
  total: number;
}
