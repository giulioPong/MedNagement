//! Diario clinico della scheda (V4, visite dalla V7): annotazioni con data della visita,
//! motivo, testo, richiamo facoltativo e documenti collegati. Ogni modifica è nel registro
//! degli accessi come UPDATE_PATIENT sul paziente, con `note_added=1`, `note_updated=1` o
//! `note_deleted=1`: lo schema V1 dell'audit ha un elenco fisso di azioni, e il testo non ci
//! finisce mai.

use super::*;
use std::collections::HashMap;

/// Lunghezza massima del testo di un'annotazione (caratteri).
pub const MAX_NOTE_CHARS: usize = 5000;
/// Lunghezza massima del motivo / prestazione (caratteri).
pub const MAX_REASON_CHARS: usize = 200;
/// Documenti collegabili a una sola annotazione.
pub const MAX_NOTE_DOCUMENTS: usize = 50;
/// Richiami mostrati nella pagina iniziale: scaduti da non più di tanti giorni...
pub const RECALL_PAST_DAYS: u32 = 90;
/// ...o in arrivo entro tanti giorni.
pub const RECALL_AHEAD_DAYS: u32 = 30;

const NOTE_COLS: &str = "id, patient_id, visit_date, reason, body, next_visit_date, created_at, updated_at, teeth";

struct Clean<'a> {
    visit_date: &'a str,
    reason: &'a str,
    body: &'a str,
    next: Option<&'a str>,
    teeth: String,
}

fn clean<'a>(f: &NoteFields<'a>) -> Result<Clean<'a>> {
    let (reason, body) = (f.reason.trim(), f.body.trim());
    if reason.is_empty() && body.is_empty() {
        return Err(DbError::InvalidInput("l'annotazione è vuota"));
    }
    if body.chars().count() > MAX_NOTE_CHARS {
        return Err(DbError::InvalidInput("annotazione troppo lunga"));
    }
    if reason.chars().count() > MAX_REASON_CHARS {
        return Err(DbError::InvalidInput("motivo troppo lungo"));
    }
    if f.document_ids.len() > MAX_NOTE_DOCUMENTS {
        return Err(DbError::InvalidInput("troppi documenti collegati"));
    }
    let next = f.next_visit_date.map(str::trim).filter(|s| !s.is_empty());
    Ok(Clean { visit_date: f.visit_date.trim(), reason, body, next, teeth: super::dental::teeth_to_text(f.teeth)? })
}

/// Visita: data reale, dal 1900, non oltre domani (fuso orario). Richiamo: data reale dopo la visita.
fn check_dates(c: &Connection, visit: &str, next: Option<&str>) -> Result<()> {
    let ok: bool = c.query_row(
        "SELECT date(?1, '+0 days') IS NOT NULL AND date(?1, '+0 days') = ?1
                AND ?1 >= '1900-01-01' AND ?1 <= date('now','localtime','+1 day')",
        params![visit],
        |r| r.get(0),
    )?;
    if !ok {
        return Err(DbError::InvalidInput("data della visita non valida"));
    }
    if let Some(next) = next {
        let ok: bool = c.query_row(
            "SELECT date(?1, '+0 days') IS NOT NULL AND date(?1, '+0 days') = ?1 AND ?1 > ?2",
            params![next, visit],
            |r| r.get(0),
        )?;
        if !ok {
            return Err(DbError::InvalidInput("data del richiamo non valida: deve essere dopo la visita"));
        }
    }
    Ok(())
}

fn note_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<PatientNote> {
    Ok(PatientNote {
        id: r.get(0)?,
        patient_id: r.get(1)?,
        visit_date: r.get(2)?,
        reason: r.get(3)?,
        body: r.get(4)?,
        next_visit_date: r.get(5)?,
        created_at: r.get(6)?,
        updated_at: r.get(7)?,
        teeth: super::dental::teeth_from_text(&r.get::<_, String>(8)?),
        document_ids: Vec::new(),
    })
}

/// Documenti collegati (fuori dal cestino) delle annotazioni di un paziente, per annotazione.
fn links_of_patient(c: &Connection, patient_id: &str) -> Result<HashMap<String, Vec<String>>> {
    let mut st = c.prepare(
        "SELECT nd.note_id, nd.document_id FROM note_documents nd JOIN documents d ON d.id = nd.document_id
         WHERE d.patient_id = ?1 AND d.deleted_at IS NULL ORDER BY d.created_at, d.id",
    )?;
    let rows = st.query_map(params![patient_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    for row in rows {
        let (note, doc) = row?;
        map.entry(note).or_default().push(doc);
    }
    Ok(map)
}

fn load_note(c: &Connection, note_id: &str) -> Result<PatientNote> {
    let mut n = c.query_row(&format!("SELECT {NOTE_COLS} FROM patient_notes WHERE id = ?1"), params![note_id], note_from_row)?;
    n.document_ids = links_of_patient(c, &n.patient_id)?.remove(&n.id).unwrap_or_default();
    Ok(n)
}

/// Sostituisce i collegamenti ai documenti attivi. Quelli a documenti nel cestino restano: se
/// il documento torna, torna anche il collegamento.
fn set_links(c: &Connection, note_id: &str, patient_id: &str, ids: &[String]) -> Result<()> {
    c.execute(
        "DELETE FROM note_documents WHERE note_id = ?1
         AND document_id IN (SELECT id FROM documents WHERE deleted_at IS NULL)",
        params![note_id],
    )?;
    for id in ids {
        let ok: bool = c.query_row(
            "SELECT EXISTS (SELECT 1 FROM documents WHERE id = ?1 AND patient_id = ?2 AND deleted_at IS NULL)",
            params![id, patient_id],
            |r| r.get(0),
        )?;
        if !ok {
            return Err(DbError::InvalidInput("documento collegato non valido per questa scheda"));
        }
        c.execute("INSERT OR IGNORE INTO note_documents (note_id, document_id) VALUES (?1, ?2)", params![note_id, id])?;
    }
    Ok(())
}

/// Il richiamo dell'annotazione `n` vale ancora: dopo non ce n'è uno più recente, né una visita
/// (o un appuntamento completato) a partire da 30 giorni prima della data, e il paziente non ha
/// già un appuntamento fissato da oggi in poi. Se quell'appuntamento viene annullato, il paziente
/// manca o il giorno passa senza esito, il richiamo torna da solo. Una regola sola per pagina iniziale, statistiche,
/// riassunto clinico e filtri.
pub(super) const RECALL_STILL_DUE: &str = "n.next_visit_date IS NOT NULL
    AND NOT EXISTS (SELECT 1 FROM patient_notes l WHERE l.patient_id = n.patient_id AND l.id <> n.id
                    AND (l.visit_date > n.visit_date OR (l.visit_date = n.visit_date AND l.created_at > n.created_at))
                    AND (l.next_visit_date IS NOT NULL OR l.visit_date >= date(n.next_visit_date, '-30 days')))
    AND NOT EXISTS (SELECT 1 FROM appointments a WHERE a.patient_id = n.patient_id
                    AND ((a.status = 'fissato' AND a.day >= date('now','localtime'))
                         OR (a.status = 'completato' AND a.day > n.visit_date
                             AND a.day >= date(n.next_visit_date, '-30 days'))))";

/// `FROM ... WHERE` dei richiami da fare (alias `n` annotazione, `p` paziente): la regola
/// è una sola per l'elenco della pagina iniziale e per il conteggio delle statistiche.
fn pending_recalls_from() -> String {
    format!(
        "FROM patient_notes n JOIN patients p ON p.id = n.patient_id
         WHERE p.deleted_at IS NULL AND {RECALL_STILL_DUE}
           AND n.next_visit_date >= date('now','localtime','-{RECALL_PAST_DAYS} days')
           AND n.next_visit_date <= date('now','localtime','+{RECALL_AHEAD_DAYS} days')"
    )
}

impl Db {
    /// Annotazioni di un paziente, dalla visita più recente.
    pub fn list_notes(&self, patient_id: &str) -> Result<Vec<PatientNote>> {
        let mut st = self.conn.prepare(&format!(
            "SELECT {NOTE_COLS} FROM patient_notes WHERE patient_id = ?1 ORDER BY visit_date DESC, created_at DESC, id"
        ))?;
        let mut notes = st.query_map(params![patient_id], note_from_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        let mut links = links_of_patient(&self.conn, patient_id)?;
        for n in &mut notes {
            n.document_ids = links.remove(&n.id).unwrap_or_default();
        }
        Ok(notes)
    }

    /// Nuova annotazione su un paziente attivo. Restituisce l'annotazione salvata.
    pub fn add_note(&self, patient_id: &str, f: &NoteFields) -> Result<PatientNote> {
        let f2 = clean(f)?;
        self.tx(|c| {
            let st: Option<Option<String>> = c
                .query_row("SELECT deleted_at FROM patients WHERE id = ?1", params![patient_id], |r| r.get(0))
                .optional()?;
            match st {
                None => return Err(DbError::NotFound),
                Some(Some(_)) => return Err(DbError::PatientInTrash),
                Some(None) => {}
            }
            check_dates(c, f2.visit_date, f2.next)?;
            let id = new_uuid();
            c.execute(
                "INSERT INTO patient_notes (id, patient_id, visit_date, reason, body, next_visit_date, teeth)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![id, patient_id, f2.visit_date, f2.reason, f2.body, f2.next, f2.teeth],
            )?;
            set_links(c, &id, patient_id, f.document_ids)?;
            self.audit_append(c, "UPDATE_PATIENT", Some(patient_id), Some("note_added=1"))?;
            load_note(c, &id)
        })
    }

    /// Cambia un'annotazione (paziente attivo), collegamenti compresi.
    pub fn update_note(&self, note_id: &str, f: &NoteFields) -> Result<PatientNote> {
        let f2 = clean(f)?;
        self.tx(|c| {
            let patient_id = Self::note_patient_active(c, note_id)?;
            check_dates(c, f2.visit_date, f2.next)?;
            c.execute(
                "UPDATE patient_notes SET visit_date = ?1, reason = ?2, body = ?3, next_visit_date = ?4, teeth = ?6,
                        updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now')
                 WHERE id = ?5",
                params![f2.visit_date, f2.reason, f2.body, f2.next, note_id, f2.teeth],
            )?;
            set_links(c, note_id, &patient_id, f.document_ids)?;
            self.audit_append(c, "UPDATE_PATIENT", Some(&patient_id), Some("note_updated=1"))?;
            load_note(c, note_id)
        })
    }

    /// Elimina un'annotazione (paziente attivo); i collegamenti spariscono con lei.
    pub fn delete_note(&self, note_id: &str) -> Result<()> {
        self.tx(|c| {
            let patient_id = Self::note_patient_active(c, note_id)?;
            c.execute("DELETE FROM patient_notes WHERE id = ?1", params![note_id])?;
            self.audit_append(c, "UPDATE_PATIENT", Some(&patient_id), Some("note_deleted=1"))
        })
    }

    /// Richiami da fare: per ogni paziente attivo, il richiamo dell'annotazione più recente
    /// che ne ha uno, se scade tra `RECALL_PAST_DAYS` giorni fa e `RECALL_AHEAD_DAYS` giorni
    /// da oggi. Non vale più se dopo è stata registrata una visita a partire da 30 giorni
    /// prima della data del richiamo (il paziente è tornato). Dal più vicino.
    pub fn list_recalls(&self) -> Result<Vec<Recall>> {
        let sql = format!(
            "SELECT p.id, p.first_name, p.last_name, p.birth_date, n.next_visit_date, n.reason
             {}
             ORDER BY n.next_visit_date, p.last_name, p.first_name
             LIMIT 200",
            pending_recalls_from()
        );
        let mut st = self.conn.prepare(&sql)?;
        let rows = st.query_map([], |r| {
            Ok(Recall {
                patient_id: r.get(0)?,
                first_name: r.get(1)?,
                last_name: r.get(2)?,
                birth_date: r.get(3)?,
                next_visit_date: r.get(4)?,
                reason: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Quanti sono i richiami da fare (stessa regola di `list_recalls`, senza limite).
    pub(super) fn count_pending_recalls(c: &Connection) -> Result<u32> {
        Ok(c.query_row(&format!("SELECT COUNT(*) {}", pending_recalls_from()), [], |r| r.get(0))?)
    }

    /// Paziente dell'annotazione, purché esista e non sia nel cestino.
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
