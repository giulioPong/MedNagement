//! Documenti: metadati, cestino, riassegnazione ed eliminazione definitiva.

use super::*;

/// Documento `d` eliminabile: nel cestino, da solo o insieme al suo paziente. Usata sia per
/// scegliere i documenti sia dentro la transazione di eliminazione: un ripristino arrivato
/// nel mezzo la rende falsa.
const DOC_IN_TRASH: &str = "(d.deleted_at IS NOT NULL
    OR EXISTS (SELECT 1 FROM patients pp WHERE pp.id = d.patient_id AND pp.deleted_at IS NOT NULL))";

/// Paziente `p` eliminabile: nel cestino e senza più documenti.
const PATIENT_IN_TRASH: &str = "(p.deleted_at IS NOT NULL
    AND NOT EXISTS (SELECT 1 FROM documents dd WHERE dd.patient_id = p.id))";

/// Elementi al massimo nel cestino (schede e documenti spostati singolarmente). Oltre, prima
/// si svuota: così "Svuota il cestino" resta sempre entro il limite di `purge_trash`.
pub const MAX_TRASH_ITEMS: i64 = 5000;

/// Il cestino può ricevere un elemento in più?
pub(super) fn check_trash_room(c: &Connection) -> Result<()> {
    let n: i64 = c.query_row(
        "SELECT (SELECT count(*) FROM patients WHERE deleted_at IS NOT NULL)
              + (SELECT count(*) FROM documents WHERE deleted_at IS NOT NULL AND trashed_with_patient = 0)",
        [],
        |r| r.get(0),
    )?;
    if n >= MAX_TRASH_ITEMS {
        return Err(DbError::TrashFull);
    }
    Ok(())
}

impl Db {
    /// Va chiamata DOPO che il file `<id>.enc` è stato scritto e sincronizzato su disco:
    /// il caso peggiore in un blackout è un `.enc` orfano, non una riga senza file.
    #[cfg(test)]
    pub fn add_document(&self, d: &NewDocument) -> Result<()> {
        self.add_document_with_details(d, None)
    }

    /// Come `add_document`, con `details` nell'audit (es. `from_quarantine=1`).
    pub fn add_document_with_details(&self, d: &NewDocument, details: Option<&str>) -> Result<()> {
        let name = d.original_filename.trim();
        if name.is_empty() || name.len() > 255 {
            return Err(DbError::InvalidInput("nome file non valido"));
        }
        if !CATEGORY_TAGS.contains(&d.category_tag) {
            return Err(DbError::InvalidInput("categoria non valida"));
        }
        let size = i64::try_from(d.size_bytes).map_err(|_| DbError::InvalidInput("dimensione non valida"))?;
        self.tx(|c| {
            let st: Option<Option<String>> = c
                .query_row("SELECT deleted_at FROM patients WHERE id = ?1", params![d.patient_id], |r| r.get(0))
                .optional()?;
            match st {
                None => return Err(DbError::NotFound),
                Some(Some(_)) => return Err(DbError::PatientInTrash),
                Some(None) => {}
            }
            c.execute(
                "INSERT INTO documents (id, patient_id, original_filename, mime_type, category_tag,
                                        encrypted_path, size_bytes, sha256)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?1 || '.enc', ?6, ?7)",
                params![d.id, d.patient_id, name, d.mime_type, d.category_tag, size, hex(&d.sha256)],
            )?;
            self.audit_append(c, "UPLOAD_FILE", Some(d.id), details)
        })
    }

    pub fn soft_delete_document(&self, id: &str) -> Result<()> {
        self.tx(|c| {
            let st: Option<Option<String>> = c
                .query_row("SELECT deleted_at FROM documents WHERE id = ?1", params![id], |r| r.get(0))
                .optional()?;
            match st {
                None => return Err(DbError::NotFound),
                Some(Some(_)) => return Err(DbError::InvalidState("documento già nel cestino")),
                Some(None) => {}
            }
            check_trash_room(c)?;
            c.execute("UPDATE documents SET deleted_at = ?1 WHERE id = ?2", params![now(c)?, id])?;
            self.audit_append(c, "DELETE_FILE", Some(id), None)
        })
    }

    /// Rifiutato se il paziente è nel cestino: va ripristinato prima il paziente.
    pub fn restore_document(&self, id: &str) -> Result<()> {
        self.tx(|c| {
            let row: Option<(Option<String>, Option<String>)> = c
                .query_row(
                    "SELECT d.deleted_at, p.deleted_at FROM documents d JOIN patients p ON p.id = d.patient_id
                     WHERE d.id = ?1",
                    params![id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let (doc_del, pat_del) = row.ok_or(DbError::NotFound)?;
            if doc_del.is_none() {
                return Err(DbError::InvalidState("il documento non è nel cestino"));
            }
            if pat_del.is_some() {
                return Err(DbError::PatientInTrash);
            }
            c.execute(
                "UPDATE documents SET deleted_at = NULL, trashed_with_patient = 0 WHERE id = ?1",
                params![id],
            )?;
            self.audit_append(c, "RESTORE_FILE", Some(id), None)
        })
    }

    /// Elimina definitivamente gli elementi di `scope` ancora nel cestino; un paziente si
    /// porta via tutti i suoi documenti, che sono nel cestino con lui. Per ogni documento,
    /// in tre passi:
    /// 1. `stage(nome)` mette da parte il file (riceve solo `<uuid>.enc`): `Ok(true)` se
    ///    spostato, `Ok(false)` se già assente, `Err` se non spostabile (la riga resta);
    /// 2. una transazione cancella la riga e registra PURGE_FILE (`manual=1`), ma SOLO se il
    ///    documento è ancora nel cestino: la condizione si ricontrolla dentro la transazione,
    ///    così un ripristino avvenuto nel frattempo vince sull'eliminazione;
    /// 3. `finish(nome, spostato, confermato)` cancella il file messo da parte se la riga è
    ///    stata eliminata, altrimenti lo rimette al suo posto; restituisce `false` se questa
    ///    pulizia non è riuscita (la completa `recover_purging` alla volta successiva).
    ///
    /// `proceed()` si controlla prima di ogni elemento: se è falso (archivio bloccato) ci si
    /// ferma. Così un errore del database non lascia mai una riga senza file. I pazienti si
    /// eliminano solo quando non hanno più documenti, con lo stesso ricontrollo.
    pub fn purge(
        &self,
        scope: &PurgeScope,
        mut proceed: impl FnMut() -> bool,
        mut stage: impl FnMut(&str) -> io::Result<bool>,
        mut finish: impl FnMut(&str, bool, bool) -> bool,
    ) -> Result<PurgeReport> {
        let details = Some(if scope.auto { "auto=1" } else { "manual=1" });
        let wanted_doc =
            |id: &str, patient: &str| scope.documents.iter().any(|d| d == id) || scope.patients.iter().any(|p| p == patient);
        let wanted_patient = |id: &str| scope.patients.iter().any(|p| p == id);
        let mut report = PurgeReport::default();

        let docs: Vec<(String, String)> = {
            let mut st = self
                .conn
                .prepare(&format!("SELECT d.id, d.encrypted_path, d.patient_id FROM documents d WHERE {DOC_IN_TRASH}"))?;
            let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
            let all = rows.collect::<rusqlite::Result<Vec<_>>>()?;
            all.into_iter().filter(|(id, _, p)| wanted_doc(id, p)).map(|(id, path, _)| (id, path)).collect()
        };
        for (id, path) in docs {
            if !proceed() {
                report.interrupted = true;
                return Ok(report);
            }
            let staged = match stage(&path) {
                Ok(s) => s,
                Err(_) => { report.failed_files += 1; continue; }
            };
            let r = self.tx(|c| {
                let n = c.execute(&format!("DELETE FROM documents AS d WHERE d.id = ?1 AND {DOC_IN_TRASH}"), params![id])?;
                if n == 0 {
                    return Ok(false); // ripristinato nel frattempo: non si tocca
                }
                self.audit_append(c, "PURGE_FILE", Some(&id), details)?;
                Ok(true)
            });
            let committed = matches!(r, Ok(true));
            if !finish(&path, staged, committed) {
                report.deferred_files += 1;
            }
            match r? {
                true => report.documents += 1,
                false => report.skipped += 1,
            }
        }

        let pats: Vec<String> = {
            let mut st = self.conn.prepare(&format!("SELECT id FROM patients p WHERE {PATIENT_IN_TRASH}"))?;
            let rows = st.query_map([], |r| r.get::<_, String>(0))?;
            let all = rows.collect::<rusqlite::Result<Vec<_>>>()?;
            all.into_iter().filter(|id| wanted_patient(id)).collect()
        };
        for id in pats {
            if !proceed() {
                report.interrupted = true;
                return Ok(report);
            }
            let done = self.tx(|c| {
                let n = c.execute(&format!("DELETE FROM patients AS p WHERE p.id = ?1 AND {PATIENT_IN_TRASH}"), params![id])?;
                if n == 0 {
                    return Ok(false);
                }
                self.audit_append(c, "PURGE_PATIENT", Some(&id), details)?;
                Ok(true)
            })?;
            match done {
                true => report.patients += 1,
                false => report.skipped += 1,
            }
        }
        if report.documents + report.patients > 0 {
            // le pagine azzerate da `secure_delete` non devono restare come copie vecchie nel
            // `-wal`; non riuscirci non annulla l'eliminazione (lo completa la chiusura)
            let _ = self.checkpoint_truncate();
        }
        Ok(report)
    }

    /// Elementi nel cestino da più di `days` giorni, per lo svuotamento automatico: le schede,
    /// che si portano via i loro documenti, e i documenti cestinati da soli.
    pub fn expired_trash(&self, days: u32) -> Result<PurgeScope> {
        let modifier = format!("-{days} days");
        let ids = |sql: &str| -> Result<Vec<String>> {
            let mut st = self.conn.prepare(sql)?;
            let rows = st.query_map(params![modifier], |r| r.get::<_, String>(0))?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        };
        Ok(PurgeScope {
            patients: ids("SELECT id FROM patients WHERE deleted_at IS NOT NULL
                           AND deleted_at < strftime('%Y-%m-%dT%H:%M:%fZ','now',?1)")?,
            documents: ids("SELECT id FROM documents WHERE deleted_at IS NOT NULL AND trashed_with_patient = 0
                            AND deleted_at < strftime('%Y-%m-%dT%H:%M:%fZ','now',?1)")?,
            auto: true,
        })
    }

    /// Contenuto del cestino, dal più recente.
    pub fn list_trash(&self) -> Result<Trash> {
        let mut st = self.conn.prepare(
            "SELECT p.id, p.first_name, p.last_name, p.birth_date, p.deleted_at,
                    (SELECT count(*) FROM documents d WHERE d.patient_id = p.id), p.fiscal_code
             FROM patients p WHERE p.deleted_at IS NOT NULL ORDER BY p.deleted_at DESC, p.id",
        )?;
        let patients = st
            .query_map([], |r| {
                let n: i64 = r.get(5)?;
                Ok(TrashedPatient {
                    id: r.get(0)?, first_name: r.get(1)?, last_name: r.get(2)?, birth_date: r.get(3)?,
                    fiscal_code: r.get(6)?, deleted_at: r.get(4)?, documents: n as u32,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let cols = DOC_COLS.split(", ").map(|c| format!("d.{c}")).collect::<Vec<_>>().join(", ");
        let mut st = self.conn.prepare(&format!(
            "SELECT {cols}, p.first_name, p.last_name FROM documents d JOIN patients p ON p.id = d.patient_id
             WHERE d.deleted_at IS NOT NULL AND d.trashed_with_patient = 0 ORDER BY d.deleted_at DESC, d.id"
        ))?;
        let documents = st
            .query_map([], |r| {
                Ok(TrashedDocument { doc: doc_from_row(r)?, patient_first_name: r.get(10)?, patient_last_name: r.get(11)? })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(Trash { patients, documents })
    }

    pub fn get_document(&self, id: &str) -> Result<DocumentRecord> {
        self.conn
            .query_row(&format!("SELECT {DOC_COLS} FROM documents WHERE id = ?1"), params![id], doc_from_row)
            .optional()?
            .ok_or(DbError::NotFound)
    }

    /// Documenti ATTIVI di un paziente, dal più recente; `tag` filtra per categoria.
    pub fn list_documents(&self, patient_id: &str, tag: Option<&str>) -> Result<Vec<DocumentRecord>> {
        let mut st = self.conn.prepare(&format!(
            "SELECT {DOC_COLS} FROM documents
             WHERE patient_id = ?1 AND deleted_at IS NULL AND (?2 IS NULL OR category_tag = ?2)
             ORDER BY created_at DESC, id"
        ))?;
        let rows = st.query_map(params![patient_id, tag], doc_from_row)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Tutti i documenti, cestinati compresi (controlli di coerenza con la cartella).
    pub fn all_documents(&self) -> Result<Vec<DocumentRecord>> {
        let mut st = self.conn.prepare(&format!("SELECT {DOC_COLS} FROM documents ORDER BY created_at, id"))?;
        let rows = st.query_map([], doc_from_row)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Sposta un documento attivo a un altro paziente attivo. Il file `.enc` non si
    /// tocca: `patient_id` non fa parte dell'AAD. In `details` solo gli id.
    pub fn reassign_document(&self, doc_id: &str, new_patient_id: &str) -> Result<()> {
        self.tx(|c| {
            let row: Option<(String, Option<String>)> = c
                .query_row("SELECT patient_id, deleted_at FROM documents WHERE id = ?1", params![doc_id], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })
                .optional()?;
            let (old, deleted) = row.ok_or(DbError::NotFound)?;
            if deleted.is_some() {
                return Err(DbError::InvalidState("il documento è nel cestino"));
            }
            if old == new_patient_id {
                return Err(DbError::InvalidState("il documento è già associato a questo paziente"));
            }
            let target: Option<Option<String>> = c
                .query_row("SELECT deleted_at FROM patients WHERE id = ?1", params![new_patient_id], |r| r.get(0))
                .optional()?;
            match target {
                None => return Err(DbError::NotFound),
                Some(Some(_)) => return Err(DbError::PatientInTrash),
                Some(None) => {}
            }
            // i collegamenti alle visite del vecchio paziente non valgono più
            c.execute("DELETE FROM note_documents WHERE document_id = ?1", params![doc_id])?;
            // se era l'informativa firmata del vecchio paziente, non lo è più (la data resta):
            // altrimenti la sua scheda aprirebbe un documento di un altro paziente
            c.execute(
                "UPDATE patients SET privacy_document_id = NULL WHERE privacy_document_id = ?1 AND id <> ?2",
                params![doc_id, new_patient_id],
            )?;
            c.execute("UPDATE documents SET patient_id = ?1 WHERE id = ?2", params![new_patient_id, doc_id])?;
            self.audit_append(c, "REASSIGN_DOCUMENT", Some(doc_id), Some(&format!("from={old};to={new_patient_id}")))
        })
    }

    /// Cambia la categoria di un documento attivo. Stessa categoria: niente da fare (e niente
    /// audit). Audit UPDATE_DOCUMENT con `from`/`to` come codice stabile della categoria
    /// (`category_code`).
    pub fn update_document_category(&self, doc_id: &str, category: &str) -> Result<()> {
        let to = category_code(category).ok_or(DbError::InvalidInput("categoria non valida"))?;
        self.tx(|c| {
            let row: Option<(String, Option<String>)> = c
                .query_row("SELECT category_tag, deleted_at FROM documents WHERE id = ?1", params![doc_id], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })
                .optional()?;
            let (current, deleted) = row.ok_or(DbError::NotFound)?;
            if deleted.is_some() {
                return Err(DbError::InvalidState("il documento è nel cestino"));
            }
            let from = category_code(&current).or(category_code("Altro")).unwrap_or_default();
            if from == to {
                return Ok(());
            }
            c.execute("UPDATE documents SET category_tag = ?1 WHERE id = ?2", params![category, doc_id])?;
            self.audit_append(c, "UPDATE_DOCUMENT", Some(doc_id), Some(&format!("from={from};to={to}")))
        })
    }

    /// Il paziente ha già un documento con questo contenuto (anche nel cestino: un file
    /// cestinato apposta non deve tornare con un nuovo import).
    pub fn has_document_with_hash(&self, patient_id: &str, sha256: &str) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM documents WHERE patient_id = ?1 AND sha256 = ?2)",
            params![patient_id, sha256],
            |r| r.get(0),
        )?)
    }
}
