//! Comandi di odontogramma, denti dei documenti, informativa privacy e modelli dei moduli
//! da stampare (consenso informato, informativa privacy).

use super::*;
use serde::Deserialize;

/// Testi dei moduli in `modelli.json` nella cartella dei dati: non contengono dati dei
/// pazienti (quelli si inseriscono al momento della stampa). Assente = modelli di serie.
/// Entra nel backup, nello ZIP dell'archivio e nel ripristino.
pub use crate::backup::TEMPLATES_FILE;
const MAX_TEMPLATE_CHARS: usize = 20_000;

#[derive(ts_rs::TS, Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[ts(export)]
#[serde(rename_all = "camelCase", default)]
pub struct PrintTemplates {
    /// Consenso informato; `None` = testo di serie.
    pub consent: Option<String>,
    /// Informativa privacy; `None` = testo di serie.
    pub privacy: Option<String>,
}

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "ToothState")]
#[serde(rename_all = "camelCase")]
pub struct ToothDto {
    pub tooth: u8,
    #[ts(as = "Vec<crate::commands::ts_types::ToothCondition>")]
    pub conditions: Vec<String>,
}

#[derive(ts_rs::TS, Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[ts(export, rename = "Privacy")]
#[serde(rename_all = "camelCase")]
pub struct PrivacyDto {
    /// Data della firma, `YYYY-MM-DD`.
    pub signed_on: Option<String>,
    pub document_id: Option<String>,
}

impl From<crate::db::PrivacyRecord> for PrivacyDto {
    fn from(p: crate::db::PrivacyRecord) -> Self {
        Self { signed_on: p.signed_on, document_id: p.document_id }
    }
}

impl From<crate::db::ToothState> for ToothDto {
    fn from(t: crate::db::ToothState) -> Self {
        Self { tooth: t.tooth, conditions: t.conditions }
    }
}

fn clean_template(t: Option<String>) -> Res<Option<String>> {
    match t {
        Some(s) if s.trim().is_empty() => Ok(None),
        Some(s) => {
            check_len(&s, MAX_TEMPLATE_CHARS)?;
            Ok(Some(s))
        }
        None => Ok(None),
    }
}

/// Testi dei moduli arrivati con una copia: leggibili e non più lunghi di quelli che si salvano.
pub(super) fn valid_templates(path: &Path) -> bool {
    let read = || -> Option<PrintTemplates> {
        if fs::metadata(path).ok()?.len() > 1024 * 1024 {
            return None;
        }
        serde_json::from_slice(&fs::read(path).ok()?).ok()
    };
    read().is_some_and(|t| clean_template(t.consent).is_ok() && clean_template(t.privacy).is_ok())
}

impl AppCore {
    pub fn set_tooth(&self, patient_id: &str, tooth: u8, conditions: &[String]) -> Res<Vec<String>> {
        let c: Vec<&str> = conditions.iter().map(String::as_str).collect();
        self.with_db(|db| db.set_tooth(patient_id, tooth, &c))
    }

    pub fn set_document_teeth(&self, doc_id: &str, teeth: &[u8]) -> Res<Vec<u8>> {
        self.with_db(|db| db.set_document_teeth(doc_id, teeth))
    }

    pub fn set_document_rotation(&self, doc_id: &str, rotation: u16) -> Res<()> {
        self.with_db(|db| db.set_document_rotation(doc_id, rotation))
    }

    /// Da chiamare prima di stampare un documento dal visualizzatore: come uno scaricamento, è una
    /// copia in chiaro che esce dall'archivio. Senza la riga nel registro non si stampa.
    pub fn record_document_print(&self, doc_id: &str) -> Res<()> {
        self.with_db(|db| {
            if db.get_document(doc_id)?.deleted_at.is_some() {
                return Err(DbError::InvalidState("il documento è nel cestino"));
            }
            db.log_audit("EXPORT_ZIP", Some(doc_id), Some("print=1"))
        })
    }

    pub fn set_privacy(&self, patient_id: &str, signed_on: Option<&str>, document_id: Option<&str>) -> Res<PrivacyDto> {
        Ok(self.with_db(|db| db.set_privacy(patient_id, signed_on, document_id))?.into())
    }

    fn templates_path(&self) -> PathBuf {
        self.data_dir().join(TEMPLATES_FILE)
    }

    pub fn print_templates(&self) -> Res<PrintTemplates> {
        self.auth()?;
        Ok(fs::read(self.templates_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default())
    }

    pub fn set_print_templates(&self, t: PrintTemplates) -> Res<PrintTemplates> {
        self.auth()?;
        let t = PrintTemplates { consent: clean_template(t.consent)?, privacy: clean_template(t.privacy)? };
        let json = serde_json::to_vec_pretty(&t).map_err(|_| CommandError::new(ErrorCode::Internal, "Modelli non salvati."))?;
        write_replace_synced(&self.templates_path(), &json)
            .map_err(|_| CommandError::new(ErrorCode::IoError, "Non è stato possibile salvare i modelli."))?;
        Ok(t)
    }
}
