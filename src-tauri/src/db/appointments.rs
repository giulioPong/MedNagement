//! Agenda (V13): appuntamenti dei pazienti o senza scheda ("Mario, tel…", "Fornitore").
//!
//! Le modifiche agli appuntamenti di un paziente sono nel registro come UPDATE_PATIENT, con
//! `appointment_added=1`, `appointment_updated=1` o `appointment_deleted=1`, come il diario.
//! Quelli senza scheda non hanno un paziente a cui riferirle, quindi non ci vanno.
//!
//! Le sovrapposizioni sono permesse (le urgenze si incastrano): le segnala l'interfaccia.

use super::*;

/// Stati di un appuntamento, nell'ordine mostrato nell'interfaccia.
pub const APPOINTMENT_STATUSES: [&str; 4] = ["fissato", "completato", "annullato", "assente"];
/// Nome di un appuntamento senza scheda (caratteri).
pub const MAX_APPOINTMENT_LABEL_CHARS: usize = 200;
const MAX_REASON: usize = super::notes::MAX_REASON_CHARS;
const MIN_DURATION: u16 = 5;
const MAX_DURATION: u16 = 720;
const DAY_MINUTES: u16 = 24 * 60;

/// Appuntamento con i dati del paziente che servono in agenda.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Appointment {
    pub id: String,
    /// `None`: senza scheda, il nome è in `name`.
    pub patient_id: Option<String>,
    /// "Cognome Nome" del paziente, o il testo scritto a mano.
    pub name: String,
    pub birth_date: Option<String>,
    /// Telefono del paziente o, se manca, del genitore o tutore.
    pub phone: Option<String>,
    pub allergies: Option<String>,
    /// `YYYY-MM-DD`
    pub day: String,
    /// Minuti dalla mezzanotte.
    pub start_min: u16,
    pub duration_min: u16,
    pub reason: String,
    pub status: String,
}

/// Cosa si salva: o il paziente o il testo, mai tutti e due.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AppointmentFields<'a> {
    pub patient_id: Option<&'a str>,
    pub label: &'a str,
    pub day: &'a str,
    pub start_min: u16,
    pub duration_min: u16,
    pub reason: &'a str,
}

const SELECT: &str = "SELECT a.id, a.patient_id, coalesce(p.last_name || ' ' || p.first_name, a.label), p.birth_date,
        coalesce(nullif(trim(p.phone), ''), nullif(trim(p.guardian_phone), '')), nullif(trim(m.allergies), ''),
        a.day, a.start_min, a.duration_min, a.reason, a.status
 FROM appointments a
 LEFT JOIN patients p ON p.id = a.patient_id
 LEFT JOIN patient_anamnesis m ON m.patient_id = a.patient_id";

fn from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Appointment> {
    Ok(Appointment {
        id: r.get(0)?,
        patient_id: r.get(1)?,
        name: r.get(2)?,
        birth_date: r.get(3)?,
        phone: r.get(4)?,
        allergies: r.get(5)?,
        day: r.get(6)?,
        start_min: r.get(7)?,
        duration_min: r.get(8)?,
        reason: r.get(9)?,
        status: r.get(10)?,
    })
}

struct Clean<'a> {
    label: &'a str,
    day: &'a str,
    reason: &'a str,
}

fn check_day(c: &Connection, day: &str) -> Result<()> {
    let ok: bool = c.query_row(
        "SELECT coalesce(date(?1, '+0 days') = ?1 AND ?1 >= '1900-01-01', 0)",
        params![day],
        |r| r.get(0),
    )?;
    if ok { Ok(()) } else { Err(DbError::InvalidInput("data dell'appuntamento non valida")) }
}

fn clean<'a>(c: &Connection, f: &AppointmentFields<'a>) -> Result<Clean<'a>> {
    let (label, day, reason) = (f.label.trim(), f.day.trim(), f.reason.trim());
    if f.patient_id.is_some() != label.is_empty() {
        return Err(DbError::InvalidInput("indica il paziente oppure un nome"));
    }
    if label.chars().count() > MAX_APPOINTMENT_LABEL_CHARS {
        return Err(DbError::InvalidInput("nome troppo lungo"));
    }
    if reason.chars().count() > MAX_REASON {
        return Err(DbError::InvalidInput("motivo troppo lungo"));
    }
    if !(MIN_DURATION..=MAX_DURATION).contains(&f.duration_min) {
        return Err(DbError::InvalidInput("durata dell'appuntamento non valida"));
    }
    if f.start_min >= DAY_MINUTES || f.start_min + f.duration_min > DAY_MINUTES {
        return Err(DbError::InvalidInput("l'appuntamento deve finire entro la mezzanotte"));
    }
    check_day(c, day)?;
    Ok(Clean { label, day, reason })
}

/// Completato o Assente solo se il giorno è arrivato: un appuntamento di domani non può ancora
/// essere né l'uno né l'altro.
fn check_status(c: &Connection, status: &str, day: &str) -> Result<()> {
    if !APPOINTMENT_STATUSES.contains(&status) {
        return Err(DbError::InvalidInput("stato dell'appuntamento non valido"));
    }
    if matches!(status, "completato" | "assente") {
        let future: bool = c.query_row("SELECT ?1 > date('now','localtime')", params![day], |r| r.get(0))?;
        if future {
            return Err(DbError::InvalidInput("l'appuntamento è in un giorno futuro: non può essere già completato o assente"));
        }
    }
    Ok(())
}

fn require_active(c: &Connection, patient_id: &str) -> Result<()> {
    let st: Option<Option<String>> =
        c.query_row("SELECT deleted_at FROM patients WHERE id = ?1", params![patient_id], |r| r.get(0)).optional()?;
    match st {
        None => Err(DbError::NotFound),
        Some(Some(_)) => Err(DbError::PatientInTrash),
        Some(None) => Ok(()),
    }
}

fn load(c: &Connection, id: &str) -> Result<Appointment> {
    c.query_row(&format!("{SELECT} WHERE a.id = ?1"), params![id], from_row).optional()?.ok_or(DbError::NotFound)
}

/// Come `load`, per chi sta per modificarlo: il paziente, se c'è, non dev'essere nel cestino.
fn load_editable(c: &Connection, id: &str) -> Result<Appointment> {
    let a = load(c, id)?;
    if let Some(p) = &a.patient_id {
        require_active(c, p)?;
    }
    Ok(a)
}

impl Db {
    /// Appuntamenti di un giorno, in ordine di orario. Quelli di pazienti nel cestino non ci
    /// sono, e tornano con la scheda.
    pub fn list_appointments(&self, day: &str) -> Result<Vec<Appointment>> {
        check_day(&self.conn, day)?;
        let mut st = self.conn.prepare_cached(&format!(
            "{SELECT} WHERE a.day = ?1 AND p.deleted_at IS NULL ORDER BY a.start_min, a.created_at, a.id"
        ))?;
        Ok(st.query_map(params![day], from_row)?.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Tutti gli appuntamenti di un paziente, dal più recente: per l'esportazione della scheda.
    pub fn patient_appointments(&self, patient_id: &str) -> Result<Vec<Appointment>> {
        let mut st = self
            .conn
            .prepare(&format!("{SELECT} WHERE a.patient_id = ?1 ORDER BY a.day DESC, a.start_min DESC, a.created_at DESC"))?;
        Ok(st.query_map(params![patient_id], from_row)?.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn add_appointment(&self, f: &AppointmentFields) -> Result<Appointment> {
        self.tx(|c| {
            let f2 = clean(c, f)?;
            if let Some(p) = f.patient_id {
                require_active(c, p)?;
            }
            let id = new_uuid();
            c.execute(
                "INSERT INTO appointments (id, patient_id, label, day, start_min, duration_min, reason)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![id, f.patient_id, f2.label, f2.day, f.start_min, f.duration_min, f2.reason],
            )?;
            if let Some(p) = f.patient_id {
                self.audit_append(c, "UPDATE_PATIENT", Some(p), Some("appointment_added=1"))?;
            }
            load(c, &id)
        })
    }

    /// Cambia tutto tranne lo stato. Può anche passare da senza scheda a un paziente (la scheda
    /// è stata creata dopo) o da un paziente all'altro: il registro lo dice su entrambi.
    pub fn update_appointment(&self, id: &str, f: &AppointmentFields) -> Result<Appointment> {
        self.tx(|c| {
            let before = load_editable(c, id)?;
            let f2 = clean(c, f)?;
            if let Some(p) = f.patient_id {
                require_active(c, p)?;
            }
            check_status(c, &before.status, f2.day)?;
            c.execute(
                "UPDATE appointments SET patient_id = ?2, label = ?3, day = ?4, start_min = ?5, duration_min = ?6, reason = ?7
                 WHERE id = ?1",
                params![id, f.patient_id, f2.label, f2.day, f.start_min, f.duration_min, f2.reason],
            )?;
            let old = before.patient_id.as_deref();
            for p in [old.filter(|p| Some(*p) != f.patient_id), f.patient_id].into_iter().flatten() {
                self.audit_append(c, "UPDATE_PATIENT", Some(p), Some("appointment_updated=1"))?;
            }
            load(c, id)
        })
    }

    pub fn set_appointment_status(&self, id: &str, status: &str) -> Result<Appointment> {
        self.tx(|c| {
            let a = load_editable(c, id)?;
            check_status(c, status, &a.day)?;
            if a.status == status {
                return Ok(a);
            }
            c.execute("UPDATE appointments SET status = ?2 WHERE id = ?1", params![id, status])?;
            if let Some(p) = &a.patient_id {
                self.audit_append(c, "UPDATE_PATIENT", Some(p), Some("appointment_updated=1"))?;
            }
            load(c, id)
        })
    }

    /// Eliminazione vera, senza cestino: nomi e telefoni scritti a mano sono dati personali.
    /// `secure_delete` azzera le pagine, il checkpoint toglie le copie vecchie dal WAL.
    pub fn delete_appointment(&self, id: &str) -> Result<()> {
        self.tx(|c| {
            let a = load_editable(c, id)?;
            c.execute("DELETE FROM appointments WHERE id = ?1", params![id])?;
            match &a.patient_id {
                Some(p) => self.audit_append(c, "UPDATE_PATIENT", Some(p), Some("appointment_deleted=1")),
                None => Ok(()),
            }
        })?;
        let _ = self.checkpoint_truncate(); // se non riesce ora lo completa la chiusura
        Ok(())
    }
}
