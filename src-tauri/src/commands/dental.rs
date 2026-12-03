//! Comandi di odontogramma, denti dei documenti, informativa privacy e modelli dei moduli
//! da stampare (consenso informato, informativa privacy).

use super::*;
use serde::Deserialize;

/// Testi dei moduli in `modelli.json` nella cartella dei dati: non contengono dati dei
/// pazienti (quelli si inseriscono al momento della stampa). Assente = modelli di serie.
pub const TEMPLATES_FILE: &str = "modelli.json";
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

impl AppCore {
    pub fn set_tooth(&self, patient_id: &str, tooth: u8, conditions: &[String]) -> Res<Vec<String>> {
        let c: Vec<&str> = conditions.iter().map(String::as_str).collect();
        self.with_db(|db| db.set_tooth(patient_id, tooth, &c))
    }

    pub fn set_document_teeth(&self, doc_id: &str, teeth: &[u8]) -> Res<Vec<u8>> {
        self.with_db(|db| db.set_document_teeth(doc_id, teeth))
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
