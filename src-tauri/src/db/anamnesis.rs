//! Anamnesi del paziente (V7, 1:1 con `patients`): allergie, patologie rilevanti, terapie
//! in corso e note cliniche. Ogni modifica è nel registro come UPDATE_PATIENT con
//! `anamnesis=1` (lo schema V1 dell'audit ha un elenco fisso di azioni); il testo non ci va.

use super::*;

/// Allergie, patologie, terapie: caratteri al massimo per ciascun campo.
pub const MAX_ANAMNESIS_FIELD_CHARS: usize = 2000;
/// Note cliniche (erano le "Note" della scheda fino alla V6).
pub const MAX_CLINICAL_NOTES_CHARS: usize = 10_000;

fn check(text: &str, max: usize, what: &'static str) -> Result<()> {
    if text.chars().count() > max { Err(DbError::InvalidInput(what)) } else { Ok(()) }
}

impl Db {
    /// Anamnesi del paziente; vuota se non è mai stata compilata.
    pub fn get_anamnesis(&self, patient_id: &str) -> Result<Anamnesis> {
        Ok(self
            .conn
            .query_row(
                "SELECT allergies, conditions, medications, clinical_notes, updated_at
                 FROM patient_anamnesis WHERE patient_id = ?1",
                params![patient_id],
                |r| {
                    Ok(Anamnesis {
                        allergies: r.get(0)?,
                        conditions: r.get(1)?,
                        medications: r.get(2)?,
                        clinical_notes: r.get(3)?,
                        updated_at: r.get(4)?,
                    })
                },
            )
            .optional()?
            .unwrap_or_default())
    }

    /// Salva l'anamnesi di un paziente attivo. Se non cambia nulla non scrive niente (né
    /// registro né data di modifica). Restituisce quella salvata.
    /// `base` è l'`updated_at` letto da chi salva: se nel frattempo è cambiata, `StaleData`.
    pub fn save_anamnesis_from(&self, patient_id: &str, base: Option<&str>, f: &AnamnesisFields) -> Result<Anamnesis> {
        let (allergies, conditions, medications, notes) =
            (f.allergies.trim(), f.conditions.trim(), f.medications.trim(), f.clinical_notes.trim());
        check(allergies, MAX_ANAMNESIS_FIELD_CHARS, "testo delle allergie troppo lungo")?;
        check(conditions, MAX_ANAMNESIS_FIELD_CHARS, "testo delle patologie troppo lungo")?;
        check(medications, MAX_ANAMNESIS_FIELD_CHARS, "testo delle terapie troppo lungo")?;
        check(notes, MAX_CLINICAL_NOTES_CHARS, "note cliniche troppo lunghe")?;
        self.tx(|c| {
            let st: Option<Option<String>> = c
                .query_row("SELECT deleted_at FROM patients WHERE id = ?1", params![patient_id], |r| r.get(0))
                .optional()?;
            match st {
                None => return Err(DbError::NotFound),
                Some(Some(_)) => return Err(DbError::PatientInTrash),
                Some(None) => {}
            }
            let current = self.get_anamnesis(patient_id)?;
            if (current.allergies.as_str(), current.conditions.as_str(), current.medications.as_str(), current.clinical_notes.as_str())
                == (allergies, conditions, medications, notes)
            {
                return Ok(current);
            }
            if current.updated_at.as_deref() != base {
                return Err(DbError::StaleData);
            }
            let version = next_version(c, base)?;
            c.execute(
                "INSERT INTO patient_anamnesis (patient_id, allergies, conditions, medications, clinical_notes, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(patient_id) DO UPDATE SET allergies = excluded.allergies, conditions = excluded.conditions,
                     medications = excluded.medications, clinical_notes = excluded.clinical_notes,
                     updated_at = excluded.updated_at",
                params![patient_id, allergies, conditions, medications, notes, version],
            )?;
            self.audit_append(c, "UPDATE_PATIENT", Some(patient_id), Some("anamnesis=1"))?;
            self.get_anamnesis(patient_id)
        })
    }

    /// Salva sopra la versione attuale, qualunque sia: solo per preparare i dati nei test.
    #[cfg(test)]
    pub fn save_anamnesis(&self, patient_id: &str, f: &AnamnesisFields) -> Result<Anamnesis> {
        let base = self.get_anamnesis(patient_id)?.updated_at;
        self.save_anamnesis_from(patient_id, base.as_deref(), f)
    }
}
