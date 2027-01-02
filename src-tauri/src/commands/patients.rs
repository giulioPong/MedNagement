//! Comandi sui pazienti: ricerca, schede, cestino. Usano la connessione di sessione.

use super::*;
use crate::db::{AppointmentFields, PatientFilters};

impl AppCore {
    pub fn search_patients(&self, query: &str, limit: u32) -> Res<Vec<PatientHitDto>> {
        let q: String = query.chars().take(MAX_QUERY_CHARS).collect();
        let limit = limit.clamp(1, MAX_SEARCH_RESULTS);
        self.list_db("search", |db| {
            db.search_patients(&q, limit)?
                .into_iter()
                .map(|h| {
                    let summary = db.clinical_summary(&h.id)?.into();
                    Ok(PatientHitDto { id: h.id, first_name: h.first_name, last_name: h.last_name, birth_date: h.birth_date, summary })
                })
                .collect()
        }, |hits: &Vec<PatientHitDto>| hits.is_empty())
    }

    /// Tutti i pazienti, senza ricerca né filtri (comodo nei test).
    #[cfg(test)]
    pub fn list_patients(&self, sort: &str, limit: u32, offset: u32) -> Res<PatientListDto> {
        self.filter_patients("", &PatientFilters::default(), sort, limit, offset)
    }

    /// Elenco della pagina dei pazienti, con la ricerca (vuota = tutti) e i filtri. `sort`:
    /// `created`, `lastOpened`, `name`, `youngest`, `oldest`.
    pub fn filter_patients(&self, query: &str, filters: &PatientFilters, sort: &str, limit: u32, offset: u32) -> Res<PatientListDto> {
        let query: String = query.chars().take(MAX_QUERY_CHARS).collect();
        let sort = match sort {
            "created" => crate::db::PatientSort::Created,
            "lastOpened" => crate::db::PatientSort::LastOpened,
            "name" => crate::db::PatientSort::Name,
            "youngest" => crate::db::PatientSort::Youngest,
            "oldest" => crate::db::PatientSort::Oldest,
            _ => return Err(CommandError::invalid("Ordinamento non valido.")),
        };
        let limit = limit.clamp(1, MAX_LIST_PAGE);
        let (items, total) = self.list_db("patients", |db| db.filter_patients(&query, filters, sort, limit, offset), |(items, _)| items.is_empty())?;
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
                    summary: p.summary.into(),
                })
                .collect(),
        })
    }

    // ───── diario clinico e visite ─────

    pub fn list_notes(&self, patient_id: &str) -> Res<Vec<PatientNoteDto>> {
        Ok(self.with_db(|db| db.list_notes(patient_id))?.into_iter().map(Into::into).collect())
    }

    pub(super) fn check_note(f: &NoteFields) -> Res<()> {
        check_len(f.body, crate::db::MAX_NOTE_CHARS)?;
        check_len(f.reason, crate::db::MAX_REASON_CHARS)?;
        if f.document_ids.len() > crate::db::MAX_NOTE_DOCUMENTS {
            return Err(CommandError::invalid("Troppi documenti collegati a una sola visita."));
        }
        Ok(())
    }

    pub fn add_note(&self, patient_id: &str, f: &NoteFields) -> Res<PatientNoteDto> {
        Self::check_note(f)?;
        Ok(self.with_db(|db| db.add_note(patient_id, f))?.into())
    }

    pub fn update_note(&self, note_id: &str, f: &NoteFields) -> Res<PatientNoteDto> {
        Self::check_note(f)?;
        Ok(self.with_db(|db| db.update_note(note_id, f))?.into())
    }

    /// Richiami in scadenza per la pagina iniziale.
    pub fn list_recalls(&self) -> Res<Vec<RecallDto>> {
        Ok(self
            .list_db("recalls", |db| db.list_recalls(), |r| r.is_empty())?
            .into_iter()
            .map(|r| RecallDto {
                patient_id: r.patient_id,
                first_name: r.first_name,
                last_name: r.last_name,
                birth_date: r.birth_date,
                next_visit_date: r.next_visit_date,
                reason: r.reason,
            })
            .collect())
    }

    // ───── agenda ─────

    pub fn list_appointments(&self, day: &str) -> Res<Vec<AppointmentDto>> {
        Ok(self.list_db("agenda", |db| db.list_appointments(day), |a| a.is_empty())?.into_iter().map(Into::into).collect())
    }

    pub(super) fn check_appointment(f: &AppointmentFields) -> Res<()> {
        check_len(f.label, crate::db::MAX_APPOINTMENT_LABEL_CHARS)?;
        check_len(f.reason, crate::db::MAX_REASON_CHARS)
    }

    pub fn add_appointment(&self, f: &AppointmentFields) -> Res<AppointmentDto> {
        Self::check_appointment(f)?;
        Ok(self.with_db(|db| db.add_appointment(f))?.into())
    }

    pub fn update_appointment(&self, id: &str, f: &AppointmentFields) -> Res<AppointmentDto> {
        Self::check_appointment(f)?;
        Ok(self.with_db(|db| db.update_appointment(id, f))?.into())
    }

    pub fn set_appointment_status(&self, id: &str, status: &str) -> Res<AppointmentDto> {
        Ok(self.with_db(|db| db.set_appointment_status(id, status))?.into())
    }

    pub fn delete_appointment(&self, id: &str) -> Res<()> {
        self.with_db(|db| db.delete_appointment(id))
    }

    // ───── anamnesi ─────

    pub fn save_anamnesis(&self, patient_id: &str, base: Option<&str>, f: &AnamnesisFields) -> Res<AnamnesisDto> {
        for text in [f.allergies, f.conditions, f.medications] {
            check_len(text, crate::db::MAX_ANAMNESIS_FIELD_CHARS)?;
        }
        check_len(f.clinical_notes, crate::db::MAX_CLINICAL_NOTES_CHARS)?;
        let saved = self.with_db(|db| db.save_anamnesis_from(patient_id, base, f))?;
        self.phone_refresh(patient_id);
        Ok(saved.into())
    }

    pub fn delete_note(&self, note_id: &str) -> Res<()> {
        self.with_db(|db| db.delete_note(note_id))
    }

    pub(super) fn check_patient_fields(f: &PatientFields) -> Res<()> {
        check_len(f.first_name, MAX_NAME_CHARS)?;
        check_len(f.last_name, MAX_NAME_CHARS)?;
        if let Some(cf) = f.fiscal_code {
            check_len(cf, 32)?;
        }
        Ok(())
    }

    pub fn create_patient(&self, f: &PatientFields) -> Res<String> {
        Self::check_patient_fields(f)?;
        self.with_db(|db| db.create_patient(f))
    }

    /// Aggiorna dati e recapiti (un recapito vuoto viene cancellato). `base`: la
    /// `data_version` letta con la scheda.
    pub fn update_patient(&self, id: &str, base: Option<&str>, f: &PatientFields) -> Res<()> {
        Self::check_patient_fields(f)?;
        self.with_db(|db| db.update_patient_from(id, base, f))?;
        self.phone_refresh(id);
        Ok(())
    }

    /// Apertura esplicita della scheda: registra VIEW_PATIENT (al massimo una volta ogni
    /// `view_audit_interval` per paziente e sessione), e se l'audit non si scrive non
    /// restituisce i dati.
    pub fn get_patient(&self, id: &str) -> Res<PatientDto> {
        let _keys = self.auth()?;
        let mut g = self.lock_session();
        let s = g.as_mut().ok_or_else(CommandError::locked)?;
        let p = s.db.get_patient(id)?;
        let anamnesis = s.db.get_anamnesis(&p.id)?;
        let chart = s.db.dental_chart(&p.id)?;
        let privacy = s.db.privacy(&p.id)?;
        let updated_at = s.db.patient_last_change(&p.id)?;
        let summary = s.db.clinical_summary(&p.id)?.into();
        let now = Instant::now();
        let recent = s.views.get(&p.id).is_some_and(|t| now.duration_since(*t) < self.view_audit_interval);
        if !recent {
            s.db.log_audit("VIEW_PATIENT", Some(&p.id), None)?;
            s.views.insert(p.id.clone(), now);
        }
        // l'ordinamento "Aperte di recente" non deve fermare l'apertura se fallisce
        if let Err(e) = s.db.touch_patient_opened(&p.id) {
            tracing::warn!(code = ?CommandError::from(e).code, "ultima apertura non salvata");
        }
        Ok(PatientDto {
            id: p.id, first_name: p.first_name, last_name: p.last_name, birth_date: p.birth_date,
            fiscal_code: p.fiscal_code, created_at: p.created_at, updated_at, data_version: p.updated_at, in_trash: p.deleted_at.is_some(),
            phone: p.phone, email: p.email, address: p.address, sex: p.sex, birth_place: p.birth_place,
            birth_place_code: p.birth_place_code, anamnesis: anamnesis.into(),
            chart: chart.into_iter().map(Into::into).collect(), privacy: privacy.into(),
            summary,
            guardian: p.guardian.map(Into::into),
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
