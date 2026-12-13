//! Statistiche dell'archivio per la pagina "Statistiche": solo conteggi anonimi, quindi
//! niente voce nel registro degli accessi e nessun dato dei pazienti in uscita.

use super::*;

/// Mesi delle serie mensili: quello in corso e gli 11 precedenti.
pub const STATS_MONTHS: u32 = 12;

/// Un mese di una serie (`YYYY-MM`, ora locale) con il suo conteggio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthCount {
    pub month: String,
    pub count: u32,
}

/// Conteggi dell'archivio, letti tutti nella stessa transazione.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stats {
    pub active_patients: u32,
    pub trashed_patients: u32,
    pub active_documents: u32,
    pub trashed_documents: u32,
    /// Byte (in chiaro) dei documenti attivi.
    pub archive_bytes: u64,
    /// Byte (in chiaro) dei documenti nel cestino.
    pub trash_bytes: u64,
    /// Richiami da fare, con la regola di `list_recalls`.
    pub pending_recalls: u32,
    /// Schede nuove per mese (fuori dal cestino), dal mese più vecchio.
    pub new_patients_by_month: Vec<MonthCount>,
    /// Visite per mese: annotazioni con un motivo (le altre sono telefonate e appunti) di
    /// pazienti fuori dal cestino, per data della visita. Dal mese più vecchio.
    pub visits_by_month: Vec<MonthCount>,
}

/// Serie mensile: `counts` è una query con colonne `mo` (`YYYY-MM`) e `n` (conteggio); i mesi senza righe
/// valgono zero, quelli fuori dalla finestra si ignorano.
fn by_month(c: &Connection, counts: &str) -> Result<Vec<MonthCount>> {
    let sql = format!(
        "WITH RECURSIVE m(k, month) AS (
             SELECT {last}, strftime('%Y-%m', date('now','localtime','start of month','-{last} months'))
             UNION ALL
             SELECT k - 1, strftime('%Y-%m', date('now','localtime','start of month','-' || (k - 1) || ' months'))
             FROM m WHERE k > 0
         )
         SELECT m.month, COALESCE(c.n, 0) FROM m LEFT JOIN ({counts}) AS c ON c.mo = m.month
         ORDER BY m.month",
        last = STATS_MONTHS - 1
    );
    let mut st = c.prepare(&sql)?;
    let rows = st.query_map([], |r| Ok(MonthCount { month: r.get(0)?, count: r.get(1)? }))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

impl Db {
    /// Tutte le statistiche in una lettura. Non scrive nulla, audit compreso.
    pub fn stats(&self) -> Result<Stats> {
        // transazione di sola lettura: i numeri vengono dalla stessa fotografia del DB
        let tx = self.conn.unchecked_transaction()?;
        let (active_patients, trashed_patients): (u32, u32) = tx.query_row(
            "SELECT COUNT(*) FILTER (WHERE deleted_at IS NULL), COUNT(*) FILTER (WHERE deleted_at IS NOT NULL) FROM patients",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let (active_documents, trashed_documents, archive_bytes, trash_bytes): (u32, u32, i64, i64) = tx.query_row(
            "SELECT COUNT(*) FILTER (WHERE deleted_at IS NULL), COUNT(*) FILTER (WHERE deleted_at IS NOT NULL),
                    COALESCE(SUM(size_bytes) FILTER (WHERE deleted_at IS NULL), 0),
                    COALESCE(SUM(size_bytes) FILTER (WHERE deleted_at IS NOT NULL), 0)
             FROM documents",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
        let pending_recalls = Self::count_pending_recalls(&tx)?;
        let new_patients_by_month = by_month(
            &tx,
            "SELECT strftime('%Y-%m', created_at, 'localtime') AS mo, COUNT(*) AS n FROM patients
             WHERE deleted_at IS NULL GROUP BY mo",
        )?;
        let visits_by_month = by_month(
            &tx,
            "SELECT substr(n.visit_date, 1, 7) AS mo, COUNT(*) AS n FROM patient_notes n JOIN patients p ON p.id = n.patient_id
             WHERE p.deleted_at IS NULL AND TRIM(n.reason) <> '' GROUP BY mo",
        )?;
        tx.finish()?;
        Ok(Stats {
            active_patients,
            trashed_patients,
            active_documents,
            trashed_documents,
            // size_bytes ha il vincolo >= 0
            archive_bytes: archive_bytes.max(0) as u64,
            trash_bytes: trash_bytes.max(0) as u64,
            pending_recalls,
            new_patients_by_month,
            visits_by_month,
        })
    }
}
