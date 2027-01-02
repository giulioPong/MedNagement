// Tipi dei dati scambiati con Rust. Quelli delle DTO sono generati da `src-tauri` con ts-rs
// in `./generated/` (`npm run gen:types`, mai a mano); qui solo il punto di import unico e
// quello che esiste solo nel frontend (elenchi a runtime, ordinamenti).

export type { Anamnesis } from "./generated/Anamnesis";
export type { AnamnesisInput } from "./generated/AnamnesisInput";
export type { Appointment } from "./generated/Appointment";
export type { AppointmentInput } from "./generated/AppointmentInput";
export type { AppointmentStatus } from "./generated/AppointmentStatus";
export type { AppointmentTime } from "./generated/AppointmentTime";
export type { ArchiveExport } from "./generated/ArchiveExport";
export type { AuditExportResult } from "./generated/AuditExportResult";
export type { AuditStatus } from "./generated/AuditStatus";
export type { BackupConfig } from "./generated/BackupConfig";
export type { BackupStatus } from "./generated/BackupStatus";
export type { CategoryTag } from "./generated/CategoryTag";
export type { ClinicalSummary } from "./generated/ClinicalSummary";
export type { CommandError } from "./generated/CommandError";
export type { DocumentInfo } from "./generated/DocumentInfo";
export type { ErrorCode } from "./generated/ErrorCode";
export type { ExportResult } from "./generated/ExportResult";
export type { FontScale } from "./generated/FontScale";
export type { ImportIssue } from "./generated/ImportIssue";
export type { ImportPatient } from "./generated/ImportPatient";
export type { ImportPreview } from "./generated/ImportPreview";
export type { ImportReport } from "./generated/ImportReport";
export type { IntegrityProblem } from "./generated/IntegrityProblem";
export type { IntegrityProblemKind } from "./generated/IntegrityProblemKind";
export type { IntegrityReport } from "./generated/IntegrityReport";
export type { KeyRotationEstimate } from "./generated/KeyRotationEstimate";
export type { KeyRotationStatus } from "./generated/KeyRotationStatus";
export type { LastBackup } from "./generated/LastBackup";
export type { MaintenanceReport } from "./generated/MaintenanceReport";
export type { NoteInput } from "./generated/NoteInput";
export type { Patient } from "./generated/Patient";
export type { PatientHit } from "./generated/PatientHit";
export type { PatientFilters } from "./generated/PatientFilters";
export type { PatientList } from "./generated/PatientList";
export type { PatientListItem } from "./generated/PatientListItem";
export type { PatientNote } from "./generated/PatientNote";
export type { PhoneEnd } from "./generated/PhoneEnd";
export type { PhoneLink } from "./generated/PhoneLink";
export type { PhonePatient } from "./generated/PhonePatient";
export type { PhoneStatus } from "./generated/PhoneStatus";
export type { OpeningHours } from "./generated/OpeningHours";
export type { PatientTab } from "./generated/PatientTab";
export type { Preferences } from "./generated/Preferences";
export type { PrintTemplates } from "./generated/PrintTemplates";
export type { Privacy } from "./generated/Privacy";
export type { Progress } from "./generated/Progress";
export type { PurgeResult } from "./generated/PurgeResult";
export type { QuarantinedFile } from "./generated/QuarantinedFile";
export type { Recall } from "./generated/Recall";
export type { RestoreReport } from "./generated/RestoreReport";
export type { Sex } from "./generated/Sex";
export type { Guardian } from "./generated/Guardian";
export type { GuardianInput } from "./generated/GuardianInput";
export type { GuardianRole } from "./generated/GuardianRole";
export type { Status } from "./generated/Status";
export type { StatsReport } from "./generated/StatsReport";
export type { ProblemReport } from "./generated/ProblemReport";
export type { ProblemEmail } from "./generated/ProblemEmail";
export type { MonthCount } from "./generated/MonthCount";
export type { SystemInfo } from "./generated/SystemInfo";
export type { Theme } from "./generated/Theme";
export type { ToothCondition } from "./generated/ToothCondition";
export type { ToothState } from "./generated/ToothState";
export type { Trash } from "./generated/Trash";
export type { TrashedDocument } from "./generated/TrashedDocument";
export type { TrashedPatient } from "./generated/TrashedPatient";
export type { TrashSettings } from "./generated/TrashSettings";
export type { UnlockInfo } from "./generated/UnlockInfo";
export type { UpdateInfo } from "./generated/UpdateInfo";
export type { UploadedFile } from "./generated/UploadedFile";
export type { UploadFailure } from "./generated/UploadFailure";
export type { UploadItem } from "./generated/UploadItem";
export type { UploadReport } from "./generated/UploadReport";

import type { CategoryTag } from "./generated/CategoryTag";
import type { ToothCondition } from "./generated/ToothCondition";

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
] as const satisfies readonly ToothCondition[];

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
] as const satisfies readonly CategoryTag[];

/** Minuti di inattività prima del blocco; 0 = mai (restano Win+L e sospensione). */
export const IDLE_TIMEOUT_CHOICES = [5, 10, 15, 30, 0] as const;

/** Ordinamento dell'elenco dei pazienti (parametro `sort` di `list_patients`). */
export type PatientSort = "created" | "lastOpened" | "name" | "youngest" | "oldest";
