// Comandi Rust con i loro tipi. I nomi degli argomenti sono in camelCase: Tauri li
// converte nei parametri snake_case di Rust (`oldPassword` → `old_password`).

import { NO_FILTERS } from "../filters";
import { call } from "./client";
import type {
  AnamnesisInput,
  AppointmentInput,
  AppointmentStatus,
  CategoryTag,
  GuardianInput,
  Patient,
  PrintTemplates,
  ToothCondition,
  NoteInput,
  PatientFilters,
  PatientSort,
  Preferences,
  UploadItem,
} from "./types";

export const api = {
  // sessione
  status: () => call("status"),
  setupVault: (password: string) => call("setup_vault", { password }),
  unlock: (password: string) => call("unlock", { password }),
  lock: () => call("lock_vault"),
  /** Password dimenticata: nuova password con la chiave di recupero (apre la sessione). */
  recoverVault: (recoveryKey: string, newPassword: string) => call("recover_vault", { recoveryKey, newPassword }),
  /** Nuova chiave di recupero: la precedente smette di valere. Serve la password attuale. */
  regenerateRecoveryKey: (password: string) => call("regenerate_recovery_key", { password }),
  /** La chiave mostrata è al sicuro: da adesso vale lei, e la precedente non più. */
  confirmRecoveryKey: () => call("confirm_recovery_key"),
  keepAlive: () => call("keep_alive"),
  changePassword: (oldPassword: string, newPassword: string) =>
    call("change_password", { oldPassword, newPassword }),

  /** Nuova chiave principale: documenti, tempo e spazio, provati su questo computer. */
  estimateKeyRotation: () => call("estimate_key_rotation"),
  /** Prepara password e chiave nuove e restituisce la chiave di recupero. Vale dopo `confirmKeyRotation`. */
  prepareKeyRotation: (password: string, newPassword: string) => call("prepare_key_rotation", { password, newPassword }),
  confirmKeyRotation: () => call("confirm_key_rotation"),
  pauseKeyRotation: () => call("pause_key_rotation"),
  resumeKeyRotation: () => call("resume_key_rotation"),
  /** A che punto è la ricifratura dei documenti. Non conta come attività per il blocco automatico. */
  keyRotationStatus: () => call("key_rotation_status"),

  // pazienti
  searchPatients: (query: string, limit = 20) => call("search_patients", { query, limit }),
  /** Elenco a pagine; con `query` e `filters` solo i pazienti che corrispondono. */
  listPatients: (sort: PatientSort, limit: number, offset = 0, query = "", filters: PatientFilters = NO_FILTERS) =>
    call("list_patients", { query, filters, sort, limit, offset }),
  createPatient: (p: Pick<Patient, "firstName" | "lastName" | "birthDate" | "fiscalCode" | "phone" | "email" | "address" | "sex" | "birthPlace" | "birthPlaceCode"> & { guardian: GuardianInput | null }) =>
    call("create_patient", { ...p }),
  updatePatient: (
    p: Pick<Patient, "id" | "dataVersion" | "firstName" | "lastName" | "birthDate" | "fiscalCode" | "phone" | "email" | "address" | "sex" | "birthPlace" | "birthPlaceCode"> & { guardian: GuardianInput | null },
  ) => call("update_patient", { ...p }),
  listNotes: (patientId: string) => call("list_notes", { patientId }),
  addNote: (patientId: string, note: NoteInput) => call("add_note", { patientId, note }),
  updateNote: (noteId: string, note: NoteInput) => call("update_note", { noteId, note }),
  /** Richiami in scadenza o scaduti da poco, per la pagina iniziale. */
  listRecalls: () => call("list_recalls"),
  /** Agenda di un giorno (`AAAA-MM-GG`), in ordine di orario. */
  listAppointments: (day: string) => call("list_appointments", { day }),
  addAppointment: (appointment: AppointmentInput) => call("add_appointment", { appointment }),
  updateAppointment: (id: string, appointment: AppointmentInput) => call("update_appointment", { id, appointment }),
  setAppointmentStatus: (id: string, status: AppointmentStatus) => call("set_appointment_status", { id, status }),
  /** Eliminazione definitiva: non passa dal cestino. */
  deleteAppointment: (id: string) => call("delete_appointment", { id }),
  /** Statistiche dell'archivio: totali, spazio e serie mensili (solo conteggi). */
  getStats: () => call("get_stats"),
  /** `base`: l'`updatedAt` dell'anamnesi da cui si è partiti; se è cambiata, STALE_DATA. */
  saveAnamnesis: (patientId: string, base: string | null, anamnesis: AnamnesisInput) =>
    call("save_anamnesis", { patientId, base, anamnesis }),
  /** Condizioni di un dente (vuoto = sano). */
  setTooth: (patientId: string, tooth: number, conditions: ToothCondition[]) =>
    call("set_tooth", { patientId, tooth, conditions }),
  /** Orientamento di un'immagine: 0, 90, 180 o 270 gradi in senso orario. */
  setDocumentRotation: (docId: string, rotation: number) => call("set_document_rotation", { docId, rotation }),
  /** Da chiamare PRIMA di stampare un documento: lo scrive nel registro degli accessi. */
  recordDocumentPrint: (docId: string) => call("record_document_print", { docId }),
  setDocumentTeeth: (docId: string, teeth: number[]) => call("set_document_teeth", { docId, teeth }),
  /** Firma dell'informativa privacy: data e documento firmato (entrambi `null` per toglierla). */
  setPrivacy: (patientId: string, signedOn: string | null, documentId: string | null) =>
    call("set_privacy", { patientId, signedOn, documentId }),
  getPrintTemplates: () => call("get_print_templates"),
  setPrintTemplates: (templates: PrintTemplates) => call("set_print_templates", { templates }),
  deleteNote: (noteId: string) => call("delete_note", { noteId }),
  /** Apertura esplicita della scheda: registra VIEW_PATIENT. */
  getPatient: (id: string) => call("get_patient", { id }),
  deletePatient: (id: string) => call("delete_patient", { id }),
  /** `clearFiscalCode` dopo DUPLICATE_FISCAL_CODE: ripristina togliendo il codice fiscale. */
  restorePatient: (id: string, clearFiscalCode = false) => call("restore_patient", { id, clearFiscalCode }),

  // documenti
  listDocuments: (patientId: string, tag?: CategoryTag) =>
    call("list_documents", { patientId, tag: tag ?? null }),
  deleteDocument: (id: string) => call("delete_document", { id }),
  restoreDocument: (id: string) => call("restore_document", { id }),
  /** Cambio di categoria (es. dopo un caricamento di file misti). Registra UPDATE_DOCUMENT. */
  updateDocumentCategory: (docId: string, category: CategoryTag) =>
    call("update_document_category", { docId, category }),
  reassignDocument: (docId: string, newPatientId: string) =>
    call("reassign_document", { docId, newPatientId }),
  listTrash: () => call("list_trash"),
  /** `password` serve solo se le impostazioni del cestino la chiedono. */
  purgeTrash: (password: string | null, documentIds: string[], patientIds: string[]) =>
    call("purge_trash", { password, documentIds, patientIds }),
  getTrashSettings: () => call("get_trash_settings"),
  /** Cambiarle chiede sempre la password. `retentionDays: null` = mai. */
  setTrashSettings: (password: string, retentionDays: number | null, requirePassword: boolean) =>
    call("set_trash_settings", { password, retentionDays, requirePassword }),
  /** Percorsi reali su disco (drag-and-drop nativo o dialog), anche cartelle. */
  uploadDocuments: (patientId: string, items: UploadItem[]) => call("upload_documents", { patientId, items }),
  /** "Collega telefono": apre il collegamento (QR); lo stato arriva con `EVENTS.phoneStatus`. */
  phoneStart: () => call("phone_start"),
  /** Scheda aperta qui, che il telefono segue; risponde con nome e data di nascita che mostra. */
  phonePatient: (patientId: string | null) => call("phone_patient", { patientId }),
  /** "Disconnetti", per quel collegamento (`PhoneLink.session`). */
  phoneStop: (session: number) => call("phone_stop", { session }),
  phoneStatus: () => call("phone_status"),
  /** Byte in chiaro: tenerli solo in un Blob e scartarli alla chiusura. */
  openDocument: (id: string) => call("open_document", { id }),
  /** Scarica in chiaro un solo documento; restituisce i byte scritti. */
  exportDocument: (id: string, destPath: string) => call("export_document", { id, destPath }),
  exportPatientZip: (patientId: string, destPath: string) =>
    call("export_patient_zip", { patientId, destPath }),

  // import, registro, manutenzione
  previewImport: (rootPath: string) => call("preview_import", { rootPath }),
  importDirectory: (rootPath: string) => call("import_directory", { rootPath }),
  exportAuditCsv: (destPath: string, dateFrom: string | null, dateTo: string | null) =>
    call("export_audit_csv", { destPath, dateFrom, dateTo }),
  runMaintenance: () => call("run_maintenance"),

  // impostazioni
  getPreferences: () => call("get_preferences"),
  setPreferences: (preferences: Preferences) => call("set_preferences", { preferences }),
  backupStatus: () => call("backup_status"),
  backupConfig: () => call("backup_config"),
  /** Salva cartella e ora, crea l'attività pianificata e fa subito il primo backup. */
  configureBackup: (folder: string, time: string) => call("configure_backup", { folder, time }),
  runBackupNow: () => call("run_backup_now"),
  disableBackup: () => call("disable_backup"),
  /** Riapre una copia (cartella del backup o ZIP) senza toccare l'archivio in uso. */
  verifyBackup: (source: string, password: string) => call("verify_backup", { source, password }),
  /** Ad archivio bloccato: la copia prende il posto dell'archivio (che resta da parte). */
  restoreBackup: (source: string, password: string) => call("restore_backup", { source, password }),
  auditStatus: () => call("audit_status"),
  verifyAuditNow: () => call("verify_audit_now"),
  systemInfo: () => call("system_info"),
  verifyArchive: () => call("verify_archive"),
  listQuarantine: () => call("list_quarantine"),
  /** Byte da mostrare (TIFF e DICOM già convertiti in PNG). */
  openQuarantined: (name: string) => call("open_quarantined", { name }),
  restoreQuarantined: (name: string, patientId: string, filename: string, category: CategoryTag) =>
    call("restore_quarantined", { name, patientId, filename, category }),
  exportLogs: (destPath: string) => call("export_logs", { destPath }),
  /** Testo della segnalazione di un problema, da copiare (funziona anche ad archivio bloccato). */
  problemReport: (description: string, logsFile: string | null) => call("problem_report", { description, logsFile }),
  /** Apre il programma di posta con la segnalazione verso l'assistenza di MedNagement (indirizzo fisso). */
  openProblemEmail: (description: string, logsFile: string | null) => call("open_problem_email", { description, logsFile }),
  /** Copia completa dell'archivio, cifrato, in uno ZIP. Serve la password. */
  exportArchiveZip: (password: string, destPath: string) => call("export_archive_zip", { password, destPath }),
  /** Chiude l'app e avvia il disinstallatore; `deleteData` (con password) elimina anche l'archivio. */
  uninstallApp: (deleteData: boolean, password: string | null) => call("uninstall_app", { deleteData, password }),
  /** `null` se non ci sono aggiornamenti. Non scarica nulla. */
  checkUpdate: () => call("check_update"),
  /** Scarica, verifica la firma, chiude l'archivio e avvia l'installer: l'app si riapre aggiornata. */
  installUpdate: () => call("install_update"),
  /** Licenza di MedNagement o avvisi di terze parti (testo). */
  readLicense: (which: "license" | "notices") => call("read_license", { which }),
  /** Copia un recapito negli appunti, fuori dalla cronologia di Windows (Win+V). */
  copyPrivate: (text: string) => call("copy_private", { text }),
  /** "Prosegui" nell'avviso di `EVENTS.externalLink`: apre nel browser quel link, e solo quello. */
  openExternalLink: (url: string) => call("open_external_link", { url }),
  /** Errore dell'interfaccia nei log, GIÀ ripulito da `errorReporting.ts` (niente dati personali). */
  logFrontendError: (kind: string, message: string, stack: string | null) =>
    call("log_frontend_error", { kind, message, stack }),
};

/** Eventi emessi da Rust. */
export const EVENTS = {
  vaultLocked: "vault-locked",
  idleWarning: "idle-warning",
  backupError: "backup-error",
  maintenanceReport: "maintenance-report",
  maintenanceError: "maintenance-error",
  auditWarning: "audit-warning",
  uploadProgress: "upload-progress",
  importProgress: "import-progress",
  verifyProgress: "verify-progress",
  updateProgress: "update-progress",
  phoneStatus: "phone-status",
  externalLink: "external-link",
} as const;
