// Contratto dei comandi Rust: nome → argomenti → risultato. Lo usano `call()` (client.ts),
// `api` (commands.ts) e la simulazione (mock.ts), quindi i tre non possono divergere tra loro.
//
// Verso Rust: un test (`la_mappa_dei_comandi_coincide_con_rust`, commands/tests.rs) controlla
// che i comandi siano quelli registrati in `generate_handler!`, che gli argomenti abbiano gli
// stessi nomi (camelCase) e che quelli `Option<_>` in Rust siano `| null` qui. I tipi dei dati
// arrivano da `./generated` (ts-rs).
//
// Formato, che il test legge: una riga per comando, argomenti in un oggetto piatto.

import type {
  Anamnesis,
  AnamnesisInput,
  ArchiveExport,
  AuditExportResult,
  AuditStatus,
  Appointment,
  AppointmentInput,
  AppointmentStatus,
  BackupConfig,
  BackupStatus,
  CategoryTag,
  DocumentInfo,
  GuardianInput,
  ExportResult,
  ImportPreview,
  ImportReport,
  IntegrityReport,
  KeyRotationEstimate,
  KeyRotationStatus,
  LastBackup,
  MaintenanceReport,
  NoteInput,
  Patient,
  PatientHit,
  PatientFilters,
  PatientList,
  PatientNote,
  PatientSort,
  PhoneLink,
  PhonePatient,
  PhoneStatus,
  Preferences,
  PrintTemplates,
  Privacy,
  PurgeResult,
  QuarantinedFile,
  Recall,
  StatsReport,
  ProblemEmail,
  ProblemReport,
  RestoreReport,
  Sex,
  Status,
  SystemInfo,
  ToothCondition,
  Trash,
  TrashSettings,
  UnlockInfo,
  UpdateInfo,
  UploadItem,
  UploadReport,
} from "./types";

/** Comando senza argomenti. */
export type NoArgs = Record<string, never>;

interface Cmd<A, R> {
  args: A;
  ret: R;
}

export interface CommandMap {
  // sessione
  status: Cmd<NoArgs, Status>;
  setup_vault: Cmd<{ password: string }, UnlockInfo>;
  unlock: Cmd<{ password: string }, UnlockInfo>;
  recover_vault: Cmd<{ recoveryKey: string; newPassword: string }, UnlockInfo>;
  regenerate_recovery_key: Cmd<{ password: string }, string>;
  confirm_recovery_key: Cmd<NoArgs, void>;
  lock_vault: Cmd<NoArgs, void>;
  keep_alive: Cmd<NoArgs, void>;
  estimate_key_rotation: Cmd<NoArgs, KeyRotationEstimate>;
  prepare_key_rotation: Cmd<{ password: string; newPassword: string }, string>;
  confirm_key_rotation: Cmd<NoArgs, void>;
  pause_key_rotation: Cmd<NoArgs, void>;
  resume_key_rotation: Cmd<NoArgs, void>;
  key_rotation_status: Cmd<NoArgs, KeyRotationStatus>;
  change_password: Cmd<{ oldPassword: string; newPassword: string }, void>;

  // pazienti
  search_patients: Cmd<{ query: string; limit: number | null }, PatientHit[]>;
  list_patients: Cmd<{ query: string; filters: PatientFilters; sort: PatientSort; limit: number; offset: number }, PatientList>;
  create_patient: Cmd<{ firstName: string; lastName: string; birthDate: string; fiscalCode: string | null; phone: string | null; email: string | null; address: string | null; sex: Sex | null; birthPlace: string | null; birthPlaceCode: string | null; guardian: GuardianInput | null }, string>;
  update_patient: Cmd<{ id: string; dataVersion: string | null; firstName: string; lastName: string; birthDate: string; fiscalCode: string | null; phone: string | null; email: string | null; address: string | null; sex: Sex | null; birthPlace: string | null; birthPlaceCode: string | null; guardian: GuardianInput | null }, void>;
  get_patient: Cmd<{ id: string }, Patient>;
  delete_patient: Cmd<{ id: string }, void>;
  restore_patient: Cmd<{ id: string; clearFiscalCode: boolean | null }, void>;
  list_notes: Cmd<{ patientId: string }, PatientNote[]>;
  add_note: Cmd<{ patientId: string; note: NoteInput }, PatientNote>;
  update_note: Cmd<{ noteId: string; note: NoteInput }, PatientNote>;
  delete_note: Cmd<{ noteId: string }, void>;
  list_recalls: Cmd<NoArgs, Recall[]>;
  list_appointments: Cmd<{ day: string }, Appointment[]>;
  add_appointment: Cmd<{ appointment: AppointmentInput }, Appointment>;
  update_appointment: Cmd<{ id: string; appointment: AppointmentInput }, Appointment>;
  set_appointment_status: Cmd<{ id: string; status: AppointmentStatus }, Appointment>;
  delete_appointment: Cmd<{ id: string }, void>;
  get_stats: Cmd<NoArgs, StatsReport>;
  save_anamnesis: Cmd<{ patientId: string; base: string | null; anamnesis: AnamnesisInput }, Anamnesis>;
  set_tooth: Cmd<{ patientId: string; tooth: number; conditions: ToothCondition[] }, ToothCondition[]>;
  set_document_teeth: Cmd<{ docId: string; teeth: number[] }, number[]>;
  set_document_rotation: Cmd<{ docId: string; rotation: number }, void>;
  record_document_print: Cmd<{ docId: string }, void>;
  set_privacy: Cmd<{ patientId: string; signedOn: string | null; documentId: string | null }, Privacy>;
  get_print_templates: Cmd<NoArgs, PrintTemplates>;
  set_print_templates: Cmd<{ templates: PrintTemplates }, PrintTemplates>;

  // documenti e cestino
  list_documents: Cmd<{ patientId: string; tag: CategoryTag | null }, DocumentInfo[]>;
  delete_document: Cmd<{ id: string }, void>;
  restore_document: Cmd<{ id: string }, void>;
  update_document_category: Cmd<{ docId: string; category: CategoryTag }, void>;
  reassign_document: Cmd<{ docId: string; newPatientId: string }, void>;
  upload_documents: Cmd<{ patientId: string; items: UploadItem[] }, UploadReport>;
  phone_start: Cmd<NoArgs, PhoneLink>;
  phone_patient: Cmd<{ patientId: string | null }, PhonePatient | null>;
  phone_stop: Cmd<{ session: number }, void>;
  phone_status: Cmd<NoArgs, PhoneStatus>;
  open_document: Cmd<{ id: string }, ArrayBuffer>;
  export_document: Cmd<{ id: string; destPath: string }, number>;
  export_patient_zip: Cmd<{ patientId: string; destPath: string }, ExportResult>;
  list_trash: Cmd<NoArgs, Trash>;
  purge_trash: Cmd<{ password: string | null; documentIds: string[]; patientIds: string[] }, PurgeResult>;
  get_trash_settings: Cmd<NoArgs, TrashSettings>;
  set_trash_settings: Cmd<{ password: string; retentionDays: number | null; requirePassword: boolean }, TrashSettings>;

  // import, registro, manutenzione
  preview_import: Cmd<{ rootPath: string }, ImportPreview>;
  import_directory: Cmd<{ rootPath: string }, ImportReport>;
  export_audit_csv: Cmd<{ destPath: string; dateFrom: string | null; dateTo: string | null }, AuditExportResult>;
  run_maintenance: Cmd<NoArgs, MaintenanceReport>;

  // impostazioni e sistema
  get_preferences: Cmd<NoArgs, Preferences>;
  set_preferences: Cmd<{ preferences: Preferences }, Preferences>;
  backup_status: Cmd<NoArgs, BackupStatus>;
  backup_config: Cmd<NoArgs, BackupConfig>;
  configure_backup: Cmd<{ folder: string; time: string }, LastBackup>;
  run_backup_now: Cmd<NoArgs, LastBackup>;
  disable_backup: Cmd<NoArgs, void>;
  verify_backup: Cmd<{ source: string; password: string }, RestoreReport>;
  restore_backup: Cmd<{ source: string; password: string }, RestoreReport>;
  audit_status: Cmd<NoArgs, AuditStatus | null>;
  verify_audit_now: Cmd<NoArgs, AuditStatus>;
  system_info: Cmd<NoArgs, SystemInfo>;
  verify_archive: Cmd<NoArgs, IntegrityReport>;
  list_quarantine: Cmd<NoArgs, QuarantinedFile[]>;
  open_quarantined: Cmd<{ name: string }, ArrayBuffer>;
  restore_quarantined: Cmd<{ name: string; patientId: string; filename: string; category: CategoryTag }, string>;
  export_logs: Cmd<{ destPath: string }, number>;
  problem_report: Cmd<{ description: string; logsFile: string | null }, ProblemReport>;
  open_problem_email: Cmd<{ description: string; logsFile: string | null }, ProblemEmail>;
  export_archive_zip: Cmd<{ password: string; destPath: string }, ArchiveExport>;
  uninstall_app: Cmd<{ deleteData: boolean; password: string | null }, void>;
  check_update: Cmd<NoArgs, UpdateInfo | null>;
  install_update: Cmd<NoArgs, void>;
  read_license: Cmd<{ which: "license" | "notices" }, string>;
  copy_private: Cmd<{ text: string }, void>;
  open_external_link: Cmd<{ url: string }, void>;
  log_frontend_error: Cmd<{ kind: string; message: string; stack: string | null }, void>;
}

export type Command = keyof CommandMap;
export type ArgsOf<K extends Command> = CommandMap[K]["args"];
export type RetOf<K extends Command> = CommandMap[K]["ret"];
/** Argomenti di `call()`: nessuno per i comandi senza argomenti. */
export type CallArgs<K extends Command> = ArgsOf<K> extends NoArgs ? [] : [args: ArgsOf<K>];
