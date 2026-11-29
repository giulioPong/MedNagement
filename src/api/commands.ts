// Comandi Rust con i loro tipi. I nomi degli argomenti sono in camelCase: Tauri li
// converte nei parametri snake_case di Rust (`oldPassword` → `old_password`).

import { call } from "./client";
import type {
  AuditExportResult,
  CategoryTag,
  DocumentInfo,
  ExportResult,
  ImportPreview,
  ImportReport,
  MaintenanceReport,
  Patient,
  PatientHit,
  PurgeResult,
  AuditStatus,
  BackupStatus,
  IntegrityReport,
  Preferences,
  QuarantinedFile,
  SystemInfo,
  UpdateInfo,
  Status,
  Trash,
  UnlockInfo,
  UploadReport,
} from "./types";

export const api = {
  // sessione
  status: () => call<Status>("status"),
  setupVault: (password: string) => call<UnlockInfo>("setup_vault", { password }),
  unlock: (password: string) => call<UnlockInfo>("unlock", { password }),
  lock: () => call<void>("lock_vault"),
  /** Password dimenticata: nuova password con la chiave di recupero (apre la sessione). */
  recoverVault: (recoveryKey: string, newPassword: string) => call<UnlockInfo>("recover_vault", { recoveryKey, newPassword }),
  /** Nuova chiave di recupero: la precedente smette di valere. Serve la password attuale. */
  regenerateRecoveryKey: (password: string) => call<string>("regenerate_recovery_key", { password }),
  keepAlive: () => call<void>("keep_alive"),
  changePassword: (oldPassword: string, newPassword: string) =>
    call<void>("change_password", { oldPassword, newPassword }),

  // pazienti
  searchPatients: (query: string, limit = 20) => call<PatientHit[]>("search_patients", { query, limit }),
  createPatient: (firstName: string, lastName: string, birthDate: string, fiscalCode: string | null) =>
    call<string>("create_patient", { firstName, lastName, birthDate, fiscalCode }),
  updatePatient: (p: Pick<Patient, "id" | "firstName" | "lastName" | "birthDate" | "fiscalCode" | "notes">) =>
    call<void>("update_patient", { ...p }),
  /** Apertura esplicita della scheda: registra VIEW_PATIENT. */
  getPatient: (id: string) => call<Patient>("get_patient", { id }),
  deletePatient: (id: string) => call<void>("delete_patient", { id }),
  /** `clearFiscalCode` dopo DUPLICATE_FISCAL_CODE: ripristina togliendo il codice fiscale. */
  restorePatient: (id: string, clearFiscalCode = false) => call<void>("restore_patient", { id, clearFiscalCode }),

  // documenti
  listDocuments: (patientId: string, tag?: CategoryTag) =>
    call<DocumentInfo[]>("list_documents", { patientId, tag: tag ?? null }),
  deleteDocument: (id: string) => call<void>("delete_document", { id }),
  restoreDocument: (id: string) => call<void>("restore_document", { id }),
  /** Cambio di categoria (es. dopo un caricamento di file misti). Registra UPDATE_DOCUMENT. */
  updateDocumentCategory: (docId: string, category: CategoryTag) =>
    call<void>("update_document_category", { docId, category }),
  reassignDocument: (docId: string, newPatientId: string) =>
    call<void>("reassign_document", { docId, newPatientId }),
  listTrash: () => call<Trash>("list_trash"),
  purgeTrash: (password: string, documentIds: string[], patientIds: string[]) =>
    call<PurgeResult>("purge_trash", { password, documentIds, patientIds }),
  /** Percorsi reali su disco (drag-and-drop nativo o dialog), anche cartelle. */
  uploadDocuments: (patientId: string, paths: string[], categoryTag: CategoryTag) =>
    call<UploadReport>("upload_documents", { patientId, paths, categoryTag }),
  /** Byte in chiaro: tenerli solo in un Blob e scartarli alla chiusura. */
  openDocument: (id: string) => call<ArrayBuffer>("open_document", { id }),
  exportPatientZip: (patientId: string, destPath: string) =>
    call<ExportResult>("export_patient_zip", { patientId, destPath }),

  // import, registro, manutenzione
  previewImport: (rootPath: string) => call<ImportPreview>("preview_import", { rootPath }),
  importDirectory: (rootPath: string) => call<ImportReport>("import_directory", { rootPath }),
  exportAuditCsv: (destPath: string, dateFrom: string | null, dateTo: string | null) =>
    call<AuditExportResult>("export_audit_csv", { destPath, dateFrom, dateTo }),
  runMaintenance: () => call<MaintenanceReport>("run_maintenance"),

  // impostazioni
  getPreferences: () => call<Preferences>("get_preferences"),
  setPreferences: (preferences: Preferences) => call<Preferences>("set_preferences", { preferences }),
  backupStatus: () => call<BackupStatus>("backup_status"),
  auditStatus: () => call<AuditStatus | null>("audit_status"),
  verifyAuditNow: () => call<AuditStatus>("verify_audit_now"),
  systemInfo: () => call<SystemInfo>("system_info"),
  verifyArchive: () => call<IntegrityReport>("verify_archive"),
  listQuarantine: () => call<QuarantinedFile[]>("list_quarantine"),
  /** Byte da mostrare (TIFF e DICOM già convertiti in PNG). */
  openQuarantined: (name: string) => call<ArrayBuffer>("open_quarantined", { name }),
  restoreQuarantined: (name: string, patientId: string, filename: string, category: CategoryTag) =>
    call<string>("restore_quarantined", { name, patientId, filename, category }),
  exportLogs: (destPath: string) => call<number>("export_logs", { destPath }),
  /** `null` se non ci sono aggiornamenti. Non scarica nulla. */
  checkUpdate: () => call<UpdateInfo | null>("check_update"),
  /** Scarica, verifica la firma, chiude l'archivio e avvia l'installer: l'app si riapre aggiornata. */
  installUpdate: () => call<void>("install_update"),
  /** Licenza di MedNagement o avvisi di terze parti (testo). */
  readLicense: (which: "license" | "notices") => call<string>("read_license", { which }),
};

/** Eventi emessi da Rust. */
export const EVENTS = {
  vaultLocked: "vault-locked",
  backupError: "backup-error",
  maintenanceReport: "maintenance-report",
  maintenanceError: "maintenance-error",
  uploadProgress: "upload-progress",
  importProgress: "import-progress",
  verifyProgress: "verify-progress",
  updateProgress: "update-progress",
} as const;
