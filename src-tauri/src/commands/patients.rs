//! Comandi sui pazienti: ricerca, schede, cestino. Usano la connessione di sessione.

use super::*;

impl AppCore {
    pub fn search_patients(&self, query: &str, limit: u32) -> Res<Vec<PatientHitDto>> {
        let q: String = query.chars().take(MAX_QUERY_CHARS).collect();
        let limit = limit.clamp(1, MAX_SEARCH_RESULTS);
        let hits = self.with_db(|db| db.search_patients(&q, limit))?;
        Ok(hits
            .into_iter()
            .map(|h| PatientHitDto { id: h.id, first_name: h.first_name, last_name: h.last_name, birth_date: h.birth_date })
            .collect())
    }

    /// Elenco dei pazienti per la pagina iniziale. `sort`: `created`, `lastOpened`, `name`,
    /// `youngest`, `oldest`.
    pub fn list_patients(&self, sort: &str, limit: u32, offset: u32) -> Res<PatientListDto> {
        let sort = match sort {
            "created" => crate::db::PatientSort::Created,
            "lastOpened" => crate::db::PatientSort::LastOpened,
            "name" => crate::db::PatientSort::Name,
            "youngest" => crate::db::PatientSort::Youngest,
            "oldest" => crate::db::PatientSort::Oldest,
            _ => return Err(CommandError::invalid("Ordinamento non valido.")),
        };
        let limit = limit.clamp(1, MAX_LIST_PAGE);
        let (items, total) = self.with_db(|db| db.list_patients(sort, limit, offset))?;
        Ok(PatientListDto {
            total,
            items: items
                .into_iter()
                .map(|p| PatientListItemDto {
                    id: p.id,
                    first_name: p.first_name,
                    last_name: p.last_name,
                    birth_date: p.birth_date,
                    created_at: p.created_at,
                    last_opened: p.last_opened,
                    documents: p.documents,
                })
                .collect(),
        })
    }

    // ───── note veloci ─────

    pub fn list_notes(&self, patient_id: &str) -> Res<Vec<PatientNoteDto>> {
        Ok(self.with_db(|db| db.list_notes(patient_id))?.into_iter().map(Into::into).collect())
    }

    pub fn add_note(&self, patient_id: &str, body: &str) -> Res<PatientNoteDto> {
        check_len(body, crate::db::MAX_NOTE_CHARS)?;
        Ok(self.with_db(|db| db.add_note(patient_id, body))?.into())
    }

    pub fn update_note(&self, note_id: &str, body: &str) -> Res<PatientNoteDto> {
        check_len(body, crate::db::MAX_NOTE_CHARS)?;
        Ok(self.with_db(|db| db.update_note(note_id, body))?.into())
    }

    pub fn delete_note(&self, note_id: &str) -> Res<()> {
        self.with_db(|db| db.delete_note(note_id))
    }

    pub(super) fn check_patient_fields(first: &str, last: &str, fiscal_code: Option<&str>, notes: &str) -> Res<()> {
        check_len(first, MAX_NAME_CHARS)?;
        check_len(last, MAX_NAME_CHARS)?;
        check_len(notes, MAX_NOTES_CHARS)?;
        if let Some(cf) = fiscal_code {
            check_len(cf, 32)?;
        }
        Ok(())
    }

    #[cfg(test)]
    pub fn create_patient(&self, first: &str, last: &str, birth: &str, fiscal_code: Option<&str>) -> Res<String> {
        self.create_patient_with_contacts(first, last, birth, fiscal_code, None, None)
    }

    pub fn create_patient_with_contacts(
        &self, first: &str, last: &str, birth: &str, fiscal_code: Option<&str>, phone: Option<&str>, email: Option<&str>,
    ) -> Res<String> {
        Self::check_patient_fields(first, last, fiscal_code, "")?;
        self.with_db(|db| db.create_patient_with_contacts(first, last, birth, fiscal_code, phone, email))
    }

    /// Aggiorna dati e recapiti (un recapito vuoto viene cancellato).
    #[allow(clippy::too_many_arguments)]
    pub fn update_patient(
        &self, id: &str, first: &str, last: &str, birth: &str, fiscal_code: Option<&str>, notes: &str,
        phone: Option<&str>, email: Option<&str>,
    ) -> Res<()> {
        Self::check_patient_fields(first, last, fiscal_code, notes)?;
        self.with_db(|db| db.update_patient_with_contacts(id, first, last, birth, fiscal_code, notes, phone, email))
    }

    /// Apertura esplicita della scheda: registra VIEW_PATIENT (al massimo una volta ogni
    /// `view_audit_interval` per paziente e sessione), e se l'audit non si scrive non
    /// restituisce i dati.
    pub fn get_patient(&self, id: &str) -> Res<PatientDto> {
        let _keys = self.auth()?;
        let mut g = self.lock_session();
        let s = g.as_mut().ok_or_else(CommandError::locked)?;
        let p = s.db.get_patient(id)?;
        let now = Instant::now();
        let recent = s.views.get(&p.id).is_some_and(|t| now.duration_since(*t) < self.view_audit_interval);
        if !recent {
            s.db.log_audit("VIEW_PATIENT", Some(&p.id), None)?;
            s.views.insert(p.id.clone(), now);
        }
        Ok(PatientDto {
            id: p.id, first_name: p.first_name, last_name: p.last_name, birth_date: p.birth_date,
            fiscal_code: p.fiscal_code, notes: p.notes, created_at: p.created_at, in_trash: p.deleted_at.is_some(),
            phone: p.phone, email: p.email,
        })
    }

    pub fn delete_patient(&self, id: &str) -> Res<()> {
        self.with_db(|db| db.soft_delete_patient(id))
    }
    pub fn restore_patient(&self, id: &str) -> Res<()> {
        self.with_db(|db| db.restore_patient(id))
    }
    /// Ripristino togliendo alla scheda un codice fiscale ora usato da un'altra scheda attiva.
    pub fn restore_patient_without_fiscal_code(&self, id: &str) -> Res<()> {
        self.with_db(|db| db.restore_patient_without_fiscal_code(id))
    }
}
