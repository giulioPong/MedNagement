//! Odontogramma (V8) e informativa privacy firmata.
//!
//! Denti in numerazione FDI: 11–18, 21–28, 31–38, 41–48 (permanenti) e 51–55, 61–65,
//! 71–75, 81–85 (decidui). Ogni dente può avere più condizioni insieme (per esempio
//! devitalizzato e con corona); un dente senza condizioni è sano. Visite e documenti possono
//! indicare i denti a cui si riferiscono (`teeth`, salvato come "36,37").
//!
//! Nel registro: UPDATE_PATIENT con `teeth=1` (odontogramma) o `privacy=1`, UPDATE_DOCUMENT
//! con `teeth=1`. Mai il contenuto.

use super::*;

/// Condizioni ammesse (stesse del CHECK della V8), nell'ordine della legenda.
pub const TOOTH_CONDITIONS: [&str; 8] =
    ["carie", "otturazione", "devitalizzato", "corona", "ponte", "impianto", "da_estrarre", "mancante"];

/// Numero FDI valido (permanente o deciduo).
pub fn is_tooth(n: u8) -> bool {
    let (q, t) = (n / 10, n % 10);
    match q {
        1..=4 => (1..=8).contains(&t),
        5..=8 => (1..=5).contains(&t),
        _ => false,
    }
}

/// Denti validati, senza doppioni, in ordine: `[37, 36, 36]` → `"36,37"`.
pub fn teeth_to_text(teeth: &[u8]) -> Result<String> {
    let mut v: Vec<u8> = teeth.to_vec();
    if v.iter().any(|t| !is_tooth(*t)) {
        return Err(DbError::InvalidInput("numero di dente non valido (numerazione FDI, es. 36)"));
    }
    v.sort_unstable();
    v.dedup();
    Ok(v.iter().map(|t| t.to_string()).collect::<Vec<_>>().join(","))
}

/// `"36,37"` → `[36, 37]` (valori non validi ignorati).
pub fn teeth_from_text(s: &str) -> Vec<u8> {
    s.split(',').filter_map(|t| t.trim().parse::<u8>().ok()).filter(|t| is_tooth(*t)).collect()
}

/// Un dente dell'odontogramma con le sue condizioni.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToothState {
    pub tooth: u8,
    pub conditions: Vec<String>,
}

/// Informativa privacy: data della firma e documento firmato (se caricato).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrivacyRecord {
    pub signed_on: Option<String>,
    pub document_id: Option<String>,
}

fn active_patient(c: &Connection, patient_id: &str) -> Result<()> {
    let st: Option<Option<String>> =
        c.query_row("SELECT deleted_at FROM patients WHERE id = ?1", params![patient_id], |r| r.get(0)).optional()?;
    match st {
        None => Err(DbError::NotFound),
        Some(Some(_)) => Err(DbError::PatientInTrash),
        Some(None) => Ok(()),
    }
}

impl Db {
    /// Denti con almeno una condizione, in ordine di numero.
    pub fn dental_chart(&self, patient_id: &str) -> Result<Vec<ToothState>> {
        let mut st = self.conn.prepare(
            "SELECT tooth, condition FROM tooth_conditions WHERE patient_id = ?1 ORDER BY tooth, condition",
        )?;
        let rows = st.query_map(params![patient_id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        let mut out: Vec<ToothState> = Vec::new();
        for row in rows {
            let (tooth, cond) = row?;
            let tooth = tooth as u8;
            match out.last_mut() {
                Some(t) if t.tooth == tooth => t.conditions.push(cond),
                _ => out.push(ToothState { tooth, conditions: vec![cond] }),
            }
        }
        for t in &mut out {
            t.conditions.sort_by_key(|c| TOOTH_CONDITIONS.iter().position(|k| k == c));
        }
        Ok(out)
    }

    /// Sostituisce le condizioni di un dente (vuoto = sano). Se non cambia nulla non scrive.
    pub fn set_tooth(&self, patient_id: &str, tooth: u8, conditions: &[&str]) -> Result<Vec<String>> {
        if !is_tooth(tooth) {
            return Err(DbError::InvalidInput("numero di dente non valido (numerazione FDI, es. 36)"));
        }
        let mut wanted: Vec<&str> = Vec::new();
        for c in conditions {
            if !TOOTH_CONDITIONS.contains(c) {
                return Err(DbError::InvalidInput("condizione del dente sconosciuta"));
            }
            if !wanted.contains(c) {
                wanted.push(c);
            }
        }
        wanted.sort_by_key(|c| TOOTH_CONDITIONS.iter().position(|k| k == c));
        self.tx(|c| {
            active_patient(c, patient_id)?;
            let current: Vec<String> = {
                let mut st = c.prepare("SELECT condition FROM tooth_conditions WHERE patient_id = ?1 AND tooth = ?2")?;
                let rows = st.query_map(params![patient_id, tooth], |r| r.get::<_, String>(0))?;
                let mut v = rows.collect::<rusqlite::Result<Vec<_>>>()?;
                v.sort_by_key(|x| TOOTH_CONDITIONS.iter().position(|k| k == x));
                v
            };
            if current.iter().map(String::as_str).eq(wanted.iter().copied()) {
                return Ok(current);
            }
            c.execute("DELETE FROM tooth_conditions WHERE patient_id = ?1 AND tooth = ?2", params![patient_id, tooth])?;
            for cond in &wanted {
                c.execute(
                    "INSERT INTO tooth_conditions (patient_id, tooth, condition) VALUES (?1, ?2, ?3)",
                    params![patient_id, tooth, cond],
                )?;
            }
            self.audit_append(c, "UPDATE_PATIENT", Some(patient_id), Some("teeth=1"))?;
            Ok(wanted.iter().map(|s| s.to_string()).collect())
        })
    }

    /// Denti a cui si riferisce un documento attivo (vuoto = nessuno).
    pub fn set_document_teeth(&self, doc_id: &str, teeth: &[u8]) -> Result<Vec<u8>> {
        let text = teeth_to_text(teeth)?;
        self.tx(|c| {
            let row: Option<(String, Option<String>)> = c
                .query_row("SELECT teeth, deleted_at FROM documents WHERE id = ?1", params![doc_id], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()?;
            let (current, deleted) = row.ok_or(DbError::NotFound)?;
            if deleted.is_some() {
                return Err(DbError::InvalidState("il documento è nel cestino"));
            }
            if current != text {
                c.execute("UPDATE documents SET teeth = ?1 WHERE id = ?2", params![text, doc_id])?;
                self.audit_append(c, "UPDATE_DOCUMENT", Some(doc_id), Some("teeth=1"))?;
            }
            Ok(teeth_from_text(&text))
        })
    }

    /// Orientamento con cui mostrare un'immagine: 0, 90, 180 o 270 gradi in senso orario.
    pub fn set_document_rotation(&self, doc_id: &str, rotation: u16) -> Result<()> {
        if !matches!(rotation, 0 | 90 | 180 | 270) {
            return Err(DbError::InvalidInput("orientamento non valido"));
        }
        self.tx(|c| {
            let row: Option<(u16, Option<String>)> = c
                .query_row("SELECT rotation, deleted_at FROM documents WHERE id = ?1", params![doc_id], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()?;
            let (current, deleted) = row.ok_or(DbError::NotFound)?;
            if deleted.is_some() {
                return Err(DbError::InvalidState("il documento è nel cestino"));
            }
            if current != rotation {
                c.execute("UPDATE documents SET rotation = ?1 WHERE id = ?2", params![rotation, doc_id])?;
                self.audit_append(c, "UPDATE_DOCUMENT", Some(doc_id), Some("rotation=1"))?;
            }
            Ok(())
        })
    }

    pub fn privacy(&self, patient_id: &str) -> Result<PrivacyRecord> {
        self.conn
            .query_row(
                "SELECT privacy_signed_on, privacy_document_id FROM patients WHERE id = ?1",
                params![patient_id],
                |r| Ok(PrivacyRecord { signed_on: r.get(0)?, document_id: r.get(1)? }),
            )
            .optional()?
            .ok_or(DbError::NotFound)
    }

    /// Registra (o toglie, con `None`) la firma dell'informativa. La data non può essere nel
    /// futuro; il documento, se indicato, deve essere un documento attivo dello stesso paziente.
    pub fn set_privacy(&self, patient_id: &str, signed_on: Option<&str>, document_id: Option<&str>) -> Result<PrivacyRecord> {
        let signed_on = signed_on.map(str::trim).filter(|s| !s.is_empty());
        let document_id = document_id.map(str::trim).filter(|s| !s.is_empty());
        if document_id.is_some() && signed_on.is_none() {
            return Err(DbError::InvalidInput("indica la data della firma"));
        }
        self.tx(|c| {
            active_patient(c, patient_id)?;
            if let Some(d) = signed_on {
                let ok: bool = c.query_row(
                    "SELECT date(?1, '+0 days') IS NOT NULL AND date(?1, '+0 days') = ?1
                            AND ?1 >= '1990-01-01' AND ?1 <= date('now','localtime','+1 day')",
                    params![d],
                    |r| r.get(0),
                )?;
                if !ok {
                    return Err(DbError::InvalidInput("data della firma non valida"));
                }
            }
            if let Some(doc) = document_id {
                let ok: bool = c.query_row(
                    "SELECT EXISTS (SELECT 1 FROM documents WHERE id = ?1 AND patient_id = ?2 AND deleted_at IS NULL)",
                    params![doc, patient_id],
                    |r| r.get(0),
                )?;
                if !ok {
                    return Err(DbError::InvalidInput("documento dell'informativa non valido per questa scheda"));
                }
            }
            c.execute(
                "UPDATE patients SET privacy_signed_on = ?1, privacy_document_id = ?2 WHERE id = ?3",
                params![signed_on, document_id, patient_id],
            )?;
            self.audit_append(c, "UPDATE_PATIENT", Some(patient_id), Some("privacy=1"))?;
            Ok(PrivacyRecord { signed_on: signed_on.map(String::from), document_id: document_id.map(String::from) })
        })
    }
}
