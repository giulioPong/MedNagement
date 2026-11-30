//! Note veloci della scheda (MIGRATION_V4). Ogni modifica è nel registro degli accessi come
//! UPDATE_PATIENT sul paziente, con `note_added=1`, `note_updated=1` o `note_deleted=1`: lo
//! schema V1 dell'audit ha un elenco fisso di azioni, e il testo della nota non ci finisce mai.

use super::*;

/// Lunghezza massima di una nota (caratteri).
pub const MAX_NOTE_CHARS: usize = 5000;

fn clean_body(body: &str) -> Result<&str> {
    let body = body.trim();
    if body.is_empty() {
        return Err(DbError::InvalidInput("l'annotazione è vuota"));
    }
    if body.chars().count() > MAX_NOTE_CHARS {
        return Err(DbError::InvalidInput("annotazione troppo lunga"));
    }
    Ok(body)
}

fn note_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<PatientNote> {
    Ok(PatientNote { id: r.get(0)?, patient_id: r.get(1)?, body: r.get(2)?, created_at: r.get(3)?, updated_at: r.get(4)? })
}

impl Db {
    /// Note di un paziente, dalla più recente.
    pub fn list_notes(&self, patient_id: &str) -> Result<Vec<PatientNote>> {
        let mut st = self.conn.prepare(
            "SELECT id, patient_id, body, created_at, updated_at FROM patient_notes
             WHERE patient_id = ?1 ORDER BY created_at DESC, id",
        )?;
        let rows = st.query_map(params![patient_id], note_from_row)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Nuova nota su un paziente attivo. Restituisce la nota salvata.
    pub fn add_note(&self, patient_id: &str, body: &str) -> Result<PatientNote> {
        let body = clean_body(body)?;
        self.tx(|c| {
            let st: Option<Option<String>> = c
                .query_row("SELECT deleted_at FROM patients WHERE id = ?1", params![patient_id], |r| r.get(0))
                .optional()?;
            match st {
                None => return Err(DbError::NotFound),
                Some(Some(_)) => return Err(DbError::PatientInTrash),
                Some(None) => {}
            }
            let id = new_uuid();
            c.execute("INSERT INTO patient_notes (id, patient_id, body) VALUES (?1, ?2, ?3)", params![id, patient_id, body])?;
            self.audit_append(c, "UPDATE_PATIENT", Some(patient_id), Some("note_added=1"))?;
            let note = c.query_row(
                "SELECT id, patient_id, body, created_at, updated_at FROM patient_notes WHERE id = ?1",
                params![id],
                note_from_row,
            )?;
            Ok(note)
        })
    }

    /// Cambia il testo di una nota (paziente attivo).
    pub fn update_note(&self, note_id: &str, body: &str) -> Result<PatientNote> {
        let body = clean_body(body)?;
        self.tx(|c| {
            let patient_id = Self::note_patient_active(c, note_id)?;
            c.execute(
                "UPDATE patient_notes SET body = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?2",
                params![body, note_id],
            )?;
            self.audit_append(c, "UPDATE_PATIENT", Some(&patient_id), Some("note_updated=1"))?;
            Ok(c.query_row(
                "SELECT id, patient_id, body, created_at, updated_at FROM patient_notes WHERE id = ?1",
                params![note_id],
                note_from_row,
            )?)
        })
    }

    /// Elimina una nota (paziente attivo).
    pub fn delete_note(&self, note_id: &str) -> Result<()> {
        self.tx(|c| {
            let patient_id = Self::note_patient_active(c, note_id)?;
            c.execute("DELETE FROM patient_notes WHERE id = ?1", params![note_id])?;
            self.audit_append(c, "UPDATE_PATIENT", Some(&patient_id), Some("note_deleted=1"))
        })
    }

    /// Paziente della nota, purché esista e non sia nel cestino.
    fn note_patient_active(c: &Connection, note_id: &str) -> Result<String> {
        let row: Option<(String, Option<String>)> = c
            .query_row(
                "SELECT n.patient_id, p.deleted_at FROM patient_notes n JOIN patients p ON p.id = n.patient_id WHERE n.id = ?1",
                params![note_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        match row {
            None => Err(DbError::NotFound),
            Some((_, Some(_))) => Err(DbError::PatientInTrash),
            Some((pid, None)) => Ok(pid),
        }
    }
}
