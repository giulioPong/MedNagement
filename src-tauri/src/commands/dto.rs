//! Strutture serializzate verso il frontend.

use super::*;

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub initialized: bool,
    pub unlocked: bool,
    /// Esiste `vault.recovery`: si può recuperare l'accesso senza password.
    pub has_recovery: bool,
}

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct UnlockInfo {
    /// `false` se il registro degli accessi non coincide con l'ultimo checkpoint salvato.
    pub audit_ok: bool,
    pub audit_message: Option<String>,
    /// Prima riga del registro dove la verifica fallisce, per il banner di allerta.
    pub audit_row_id: Option<i64>,
    /// Solo alla creazione dell'archivio: la chiave di recupero da stampare, mostrata una volta.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub recovery_key: Option<String>,
}

impl UnlockInfo {
    pub(super) fn ok() -> Self {
        UnlockInfo { audit_ok: true, audit_message: None, audit_row_id: None, recovery_key: None }
    }
    pub(super) fn warn(message: impl Into<String>, row_id: Option<i64>) -> Self {
        UnlockInfo { audit_ok: false, audit_message: Some(message.into()), audit_row_id: row_id, recovery_key: None }
    }
}

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "AuditExportResult")]
#[serde(rename_all = "camelCase")]
pub struct AuditExportDto {
    pub rows: u32,
    /// Esito della verifica della catena al momento dell'export.
    pub audit_ok: bool,
    pub audit_message: Option<String>,
}

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "PatientHit")]
#[serde(rename_all = "camelCase")]
pub struct PatientHitDto {
    pub id: String,
    pub first_name: String,
    pub last_name: String,
    pub birth_date: String,
    pub summary: ClinicalSummaryDto,
}

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "PatientNote")]
#[serde(rename_all = "camelCase")]
pub struct PatientNoteDto {
    pub id: String,
    pub patient_id: String,
    pub visit_date: String,
    pub reason: String,
    pub body: String,
    pub next_visit_date: Option<String>,
    pub teeth: Vec<u8>,
    pub document_ids: Vec<String>,
    pub created_at: String,
    pub updated_at: Option<String>,
}

impl From<crate::db::PatientNote> for PatientNoteDto {
    fn from(n: crate::db::PatientNote) -> Self {
        Self {
            id: n.id,
            patient_id: n.patient_id,
            visit_date: n.visit_date,
            reason: n.reason,
            body: n.body,
            next_visit_date: n.next_visit_date,
            teeth: n.teeth,
            document_ids: n.document_ids,
            created_at: n.created_at,
            updated_at: n.updated_at,
        }
    }
}

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "Anamnesis")]
#[serde(rename_all = "camelCase")]
pub struct AnamnesisDto {
    pub allergies: String,
    pub conditions: String,
    pub medications: String,
    pub clinical_notes: String,
    pub updated_at: Option<String>,
}

impl From<crate::db::Anamnesis> for AnamnesisDto {
    fn from(a: crate::db::Anamnesis) -> Self {
        Self {
            allergies: a.allergies,
            conditions: a.conditions,
            medications: a.medications,
            clinical_notes: a.clinical_notes,
            updated_at: a.updated_at,
        }
    }
}

/// Scheda mostrata sul telefono, per dirlo anche sul PC.
#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "PhonePatient")]
#[serde(rename_all = "camelCase")]
pub struct PhonePatientDto {
    /// "Rossi Mario".
    pub name: String,
    pub birth_date: String,
}

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "Recall")]
#[serde(rename_all = "camelCase")]
pub struct RecallDto {
    pub patient_id: String,
    pub first_name: String,
    pub last_name: String,
    pub birth_date: String,
    pub next_visit_date: String,
    pub reason: String,
}

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "PatientListItem")]
#[serde(rename_all = "camelCase")]
pub struct PatientListItemDto {
    pub id: String,
    pub first_name: String,
    pub last_name: String,
    pub birth_date: String,
    pub created_at: String,
    pub last_opened: Option<String>,
    pub documents: u32,
    pub summary: ClinicalSummaryDto,
}

/// Riassunto clinico (vedi `db::ClinicalSummary`).
#[derive(ts_rs::TS, Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[ts(export, rename = "ClinicalSummary")]
#[serde(rename_all = "camelCase")]
pub struct ClinicalSummaryDto {
    pub allergies: Option<String>,
    /// Denti con carie o da estrarre.
    pub to_treat: Vec<u8>,
    /// `YYYY-MM-DD`
    pub last_visit_date: Option<String>,
    pub last_visit_reason: Option<String>,
    /// Richiamo indicato nell'ultima visita, `YYYY-MM-DD`.
    pub next_visit: Option<String>,
    /// Primo appuntamento fissato da oggi in poi.
    pub next_appointment: Option<AppointmentTimeDto>,
    /// Annotazioni del diario clinico in tutto.
    pub visits: u32,
}

impl From<crate::db::ClinicalSummary> for ClinicalSummaryDto {
    fn from(s: crate::db::ClinicalSummary) -> Self {
        let (last_visit_date, last_visit_reason) = match s.last_visit {
            Some((d, r)) => (Some(d), Some(r).filter(|r| !r.trim().is_empty())),
            None => (None, None),
        };
        Self { allergies: s.allergies, to_treat: s.to_treat, last_visit_date, last_visit_reason, next_visit: s.next_visit, next_appointment: s.next_appointment.map(|(day, start_min)| AppointmentTimeDto { day, start_min }), visits: s.visits }
    }
}

/// Quando: giorno (`YYYY-MM-DD`) e minuti dalla mezzanotte.
#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "AppointmentTime")]
#[serde(rename_all = "camelCase")]
pub struct AppointmentTimeDto {
    pub day: String,
    pub start_min: u16,
}

/// Appuntamento dell'agenda (vedi `db::Appointment`).
#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "Appointment")]
#[serde(rename_all = "camelCase")]
pub struct AppointmentDto {
    pub id: String,
    /// `null`: senza scheda.
    pub patient_id: Option<String>,
    /// "Cognome Nome", o il testo scritto a mano se è senza scheda.
    pub name: String,
    pub birth_date: Option<String>,
    /// Del paziente o, se manca, del genitore o tutore.
    pub phone: Option<String>,
    pub allergies: Option<String>,
    pub day: String,
    /// Minuti dalla mezzanotte.
    pub start_min: u16,
    pub duration_min: u16,
    pub reason: String,
    #[ts(as = "crate::commands::ts_types::AppointmentStatus")]
    pub status: String,
}

impl From<crate::db::Appointment> for AppointmentDto {
    fn from(a: crate::db::Appointment) -> Self {
        Self {
            id: a.id,
            patient_id: a.patient_id,
            name: a.name,
            birth_date: a.birth_date,
            phone: a.phone,
            allergies: a.allergies,
            day: a.day,
            start_min: a.start_min,
            duration_min: a.duration_min,
            reason: a.reason,
            status: a.status,
        }
    }
}

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "PatientList")]
#[serde(rename_all = "camelCase")]
pub struct PatientListDto {
    pub items: Vec<PatientListItemDto>,
    /// Pazienti in totale (fuori dal cestino), per "mostra altri".
    pub total: u32,
}

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "Patient")]
#[serde(rename_all = "camelCase")]
pub struct PatientDto {
    pub id: String,
    pub first_name: String,
    pub last_name: String,
    pub birth_date: String,
    pub fiscal_code: Option<String>,
    pub created_at: String,
    /// Ultima modifica della scheda (vedi `Db::patient_last_change`).
    pub updated_at: Option<String>,
    /// Versione di dati e recapiti, da ridare a `update_patient`. Diversa da `updated_at`: non
    /// cambia con visite, documenti o anamnesi (che ha la sua).
    pub data_version: Option<String>,
    pub in_trash: bool,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub address: Option<String>,
    /// `"M"` o `"F"`.
    #[ts(as = "Option<crate::commands::ts_types::Sex>")]
    pub sex: Option<String>,
    pub birth_place: Option<String>,
    /// Codice catastale del luogo di nascita (`H501`).
    pub birth_place_code: Option<String>,
    /// Anamnesi (vuota se mai compilata): arriva con la scheda, sotto lo stesso VIEW_PATIENT.
    pub anamnesis: AnamnesisDto,
    /// Odontogramma: i denti con almeno una condizione.
    pub chart: Vec<ToothDto>,
    pub privacy: PrivacyDto,
    pub summary: ClinicalSummaryDto,
    /// Genitore, tutore legale o amministratore di sostegno, se indicato.
    pub guardian: Option<GuardianDto>,
}

/// Referente della scheda: chi firma per il paziente (minore o con amministratore di sostegno).
#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "Guardian")]
#[serde(rename_all = "camelCase")]
pub struct GuardianDto {
    #[ts(as = "crate::commands::ts_types::GuardianRole")]
    pub role: String,
    pub name: String,
    pub fiscal_code: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
}

impl From<crate::db::Guardian> for GuardianDto {
    fn from(g: crate::db::Guardian) -> Self {
        Self { role: g.role, name: g.name, fiscal_code: g.fiscal_code, phone: g.phone, email: g.email }
    }
}

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "DocumentInfo")]
#[serde(rename_all = "camelCase")]
pub struct DocumentDto {
    pub id: String,
    pub patient_id: String,
    pub original_filename: String,
    pub mime_type: String,
    #[ts(as = "crate::commands::ts_types::CategoryTag")]
    pub category_tag: String,
    pub size_bytes: u64,
    pub created_at: String,
    pub deleted_at: Option<String>,
    pub teeth: Vec<u8>,
    /// Orientamento nel visualizzatore: 0, 90, 180 o 270 gradi in senso orario.
    pub rotation: u16,
}

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "TrashedPatient")]
#[serde(rename_all = "camelCase")]
pub struct TrashedPatientDto {
    pub id: String,
    pub first_name: String,
    pub last_name: String,
    pub birth_date: String,
    pub fiscal_code: Option<String>,
    pub deleted_at: String,
    pub documents: u32,
}

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "Trash")]
#[serde(rename_all = "camelCase")]
pub struct TrashDto {
    pub patients: Vec<TrashedPatientDto>,
    pub documents: Vec<TrashedDocumentDto>,
}

/// Documento nel cestino: i campi del documento più il nome del paziente.
#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "TrashedDocument")]
#[serde(rename_all = "camelCase")]
pub struct TrashedDocumentDto {
    #[serde(flatten)]
    pub document: DocumentDto,
    pub patient_first_name: String,
    pub patient_last_name: String,
}

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "UploadedFile")]
#[serde(rename_all = "camelCase")]
pub struct UploadedDto {
    pub id: String,
    pub name: String,
}

/// Un elemento da caricare (file o cartella, con tutto il contenuto) e la sua categoria.
#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct UploadItem {
    pub path: String,
    #[ts(as = "crate::commands::ts_types::CategoryTag")]
    pub category: String,
}

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct UploadFailure {
    pub name: String,
    pub code: ErrorCode,
    pub message: String,
}

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct UploadReport {
    pub uploaded: Vec<UploadedDto>,
    pub failed: Vec<UploadFailure>,
}

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "ExportResult")]
#[serde(rename_all = "camelCase")]
pub struct ExportDto {
    pub documents: u32,
    pub plain_bytes: u64,
}

/// Esito di `purge_trash`.
#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[ts(export, rename = "PurgeResult")]
#[serde(rename_all = "camelCase")]
pub struct PurgeResultDto {
    pub documents: u32,
    pub patients: u32,
    /// File non rimossi: la riga resta nel cestino, si può riprovare.
    pub failed_files: u32,
    /// Eliminati, ma con un file da finire di pulire al prossimo sblocco.
    pub deferred_files: u32,
    /// Non più nel cestino (ripristinati nel frattempo): lasciati com'erano.
    pub skipped: u32,
}

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct MaintenanceReport {
    /// File senza riga nel database spostati in quarantena.
    pub quarantined_files: u32,
    /// Elementi eliminati dallo svuotamento automatico del cestino (schede e documenti).
    pub auto_purged: u32,
    /// Interrotta dal blocco dell'archivio: riprende al prossimo sblocco.
    pub interrupted: bool,
    /// Un'altra manutenzione era già in corso: questa non ha fatto nulla.
    pub already_running: bool,
}

impl From<DocumentRecord> for DocumentDto {
    fn from(d: DocumentRecord) -> Self {
        Self {
            id: d.id, patient_id: d.patient_id, original_filename: d.original_filename, mime_type: d.mime_type,
            category_tag: d.category_tag, size_bytes: d.size_bytes, created_at: d.created_at, deleted_at: d.deleted_at,
            teeth: d.teeth, rotation: d.rotation,
        }
    }
}

// ───────── Import dello storico ─────────

/// Problema su una cartella o su un file dell'import. `file` è il percorso relativo alla
/// cartella del paziente (assente se il problema riguarda la cartella).
#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "ImportIssue")]
#[serde(rename_all = "camelCase")]
pub struct ImportIssueDto {
    pub folder: String,
    pub file: Option<String>,
    pub code: ErrorCode,
    pub message: String,
}

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "ImportPatient")]
#[serde(rename_all = "camelCase")]
pub struct ImportPatientDto {
    pub folder: String,
    pub last_name: String,
    pub first_name: String,
    pub birth_date: String,
    pub fiscal_code: Option<String>,
    /// Scheda già presente a cui verranno aggiunti i documenti; `None` = verrà creata.
    pub existing_id: Option<String>,
    pub files: u32,
    pub bytes: u64,
}

/// Anteprima: cosa farebbe l'import, senza scrivere nulla.
#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[ts(export, rename = "ImportPreview")]
#[serde(rename_all = "camelCase")]
pub struct ImportPreviewDto {
    pub patients: Vec<ImportPatientDto>,
    pub problems: Vec<ImportIssueDto>,
    pub total_files: u32,
    pub total_bytes: u64,
}

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[ts(export, rename = "ImportReport")]
#[serde(rename_all = "camelCase")]
pub struct ImportReportDto {
    pub patients_created: u32,
    pub patients_matched: u32,
    pub uploaded: u32,
    /// File già presenti per quel paziente (stesso contenuto): saltati.
    pub duplicates: Vec<ImportIssueDto>,
    /// Cartelle o file non importati, con il motivo.
    pub failed: Vec<ImportIssueDto>,
}

/// Un mese di una serie delle statistiche.
#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "MonthCount")]
#[serde(rename_all = "camelCase")]
pub struct MonthCountDto {
    /// `YYYY-MM`
    pub month: String,
    pub count: u32,
}

impl From<crate::db::MonthCount> for MonthCountDto {
    fn from(m: crate::db::MonthCount) -> Self {
        Self { month: m.month, count: m.count }
    }
}

/// Pagina "Statistiche": conteggi anonimi dell'archivio e spazio occupato.
#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "StatsReport")]
#[serde(rename_all = "camelCase")]
pub struct StatsReportDto {
    /// Byte (in chiaro) dei documenti attivi.
    pub archive_bytes: u64,
    /// Byte (in chiaro) dei documenti nel cestino.
    pub trash_bytes: u64,
    /// Il backup notturno è attivo.
    pub backup_configured: bool,
    /// Spazio libero sul disco della cartella del backup; `null` se il backup non è attivo
    /// o il disco non è raggiungibile.
    pub backup_free_bytes: Option<u64>,
    pub active_patients: u32,
    pub trashed_patients: u32,
    pub active_documents: u32,
    pub trashed_documents: u32,
    /// Richiami da fare (stessa regola dell'elenco della pagina iniziale).
    pub pending_recalls: u32,
    /// Schede nuove negli ultimi 12 mesi, dal più vecchio; zero nei mesi vuoti.
    pub new_patients_by_month: Vec<MonthCountDto>,
    /// Visite (annotazioni del diario) negli ultimi 12 mesi, dal più vecchio.
    pub visits_by_month: Vec<MonthCountDto>,
}
