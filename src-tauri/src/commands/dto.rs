//! Strutture serializzate verso il frontend.

use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub initialized: bool,
    pub unlocked: bool,
    /// Esiste `vault.recovery`: si può recuperare l'accesso senza password.
    pub has_recovery: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnlockInfo {
    /// `false` se il registro degli accessi non coincide con l'ultimo checkpoint salvato.
    pub audit_ok: bool,
    pub audit_message: Option<String>,
    /// Prima riga del registro dove la verifica fallisce, per il banner di allerta.
    pub audit_row_id: Option<i64>,
    /// Solo alla creazione dell'archivio: la chiave di recupero da stampare, mostrata una volta.
    #[serde(skip_serializing_if = "Option::is_none")]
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditExportDto {
    pub rows: u32,
    /// Esito della verifica della catena al momento dell'export.
    pub audit_ok: bool,
    pub audit_message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PatientHitDto {
    pub id: String,
    pub first_name: String,
    pub last_name: String,
    pub birth_date: String,
    pub summary: ClinicalSummaryDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecallDto {
    pub patient_id: String,
    pub first_name: String,
    pub last_name: String,
    pub birth_date: String,
    pub next_visit_date: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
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
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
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
}

impl From<crate::db::ClinicalSummary> for ClinicalSummaryDto {
    fn from(s: crate::db::ClinicalSummary) -> Self {
        let (last_visit_date, last_visit_reason) = match s.last_visit {
            Some((d, r)) => (Some(d), Some(r).filter(|r| !r.trim().is_empty())),
            None => (None, None),
        };
        Self { allergies: s.allergies, to_treat: s.to_treat, last_visit_date, last_visit_reason, next_visit: s.next_visit }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PatientListDto {
    pub items: Vec<PatientListItemDto>,
    /// Pazienti in totale (fuori dal cestino), per "mostra altri".
    pub total: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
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
    pub in_trash: bool,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub address: Option<String>,
    /// `"M"` o `"F"`.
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
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentDto {
    pub id: String,
    pub patient_id: String,
    pub original_filename: String,
    pub mime_type: String,
    pub category_tag: String,
    pub size_bytes: u64,
    pub created_at: String,
    pub deleted_at: Option<String>,
    pub teeth: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashDto {
    pub patients: Vec<TrashedPatientDto>,
    pub documents: Vec<TrashedDocumentDto>,
}

/// Documento nel cestino: i campi del documento più il nome del paziente.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashedDocumentDto {
    #[serde(flatten)]
    pub document: DocumentDto,
    pub patient_first_name: String,
    pub patient_last_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadedDto {
    pub id: String,
    pub name: String,
}

/// Un elemento da caricare (file o cartella, con tutto il contenuto) e la sua categoria.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadItem {
    pub path: String,
    pub category: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadFailure {
    pub name: String,
    pub code: ErrorCode,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadReport {
    pub uploaded: Vec<UploadedDto>,
    pub failed: Vec<UploadFailure>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportDto {
    pub documents: u32,
    pub plain_bytes: u64,
}

/// Esito di `purge_trash`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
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

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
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
            teeth: d.teeth,
        }
    }
}

// ───────── Import dello storico ─────────

/// Problema su una cartella o su un file dell'import. `file` è il percorso relativo alla
/// cartella del paziente (assente se il problema riguarda la cartella).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportIssueDto {
    pub folder: String,
    pub file: Option<String>,
    pub code: ErrorCode,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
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
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreviewDto {
    pub patients: Vec<ImportPatientDto>,
    pub problems: Vec<ImportIssueDto>,
    pub total_files: u32,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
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
