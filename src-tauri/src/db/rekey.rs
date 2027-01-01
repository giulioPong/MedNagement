//! Stato della nuova chiave principale: chiavi di prima ancora necessarie e documenti da ricifrare
//! (MIGRATION_V17, vedi `commands::key_rotation`).

use super::*;
use crate::crypto::KeyRing;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RekeyJob {
    pub total_files: u64,
    pub total_bytes: u64,
    /// Ancora da fare, esclusi quelli con un problema.
    pub left_files: u64,
    pub left_bytes: u64,
    /// Rimasti com'erano: mancano, sono rovinati o non si leggono.
    pub problems: u64,
    pub paused: bool,
    pub finished: bool,
}

fn unhex<const N: usize>(s: &str) -> Result<[u8; N]> {
    let bad = || DbError::InvalidState("chiavi precedenti non leggibili");
    if s.len() != N * 2 || !s.is_ascii() {
        return Err(bad());
    }
    let mut out = [0u8; N];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).map_err(|_| bad())?;
    }
    Ok(out)
}

/// `None` se la chiave principale non è mai cambiata.
pub(super) fn read_ring(c: &Connection) -> Result<Option<KeyRing>> {
    let mut st = c.prepare("SELECT kind, value FROM key_ring ORDER BY id")?;
    let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, Zeroizing::new(r.get::<_, String>(1)?))))?;
    let (mut audit, mut archive_id, mut old_files) = (None, None, Vec::new());
    for row in rows {
        let (kind, value) = row?;
        match kind.as_str() {
            "audit" => audit = Some(Zeroizing::new(unhex(&value)?)),
            "archive_id" => archive_id = Some(unhex(&value)?),
            _ => old_files.push(Zeroizing::new(unhex(&value)?)),
        }
    }
    match (audit, archive_id) {
        (Some(audit), Some(archive_id)) => Ok(Some(KeyRing { audit, archive_id, old_files })),
        (None, None) if old_files.is_empty() => Ok(None),
        _ => Err(DbError::InvalidState("chiavi precedenti incomplete")),
    }
}

impl Db {
    /// `keys` completate con quelle di prima dell'ultimo cambio della chiave principale.
    pub fn complete_keys(&self, mut keys: Keys) -> Result<Keys> {
        if let Some(ring) = read_ring(&self.conn)? {
            keys.adopt(ring);
        }
        Ok(keys)
    }

    /// Solo sulla copia del database già cifrata con la chiave nuova: ci mette le chiavi di prima,
    /// l'elenco dei documenti da ricifrare e la riga del registro.
    pub fn begin_rekey(&self, ring: &KeyRing, files: &[(String, u64)]) -> Result<()> {
        self.tx(|c| {
            c.execute("DELETE FROM key_ring", [])?;
            let mut add = c.prepare("INSERT INTO key_ring (kind, value) VALUES (?1, ?2)")?;
            add.execute(params!["audit", *Zeroizing::new(hex(&ring.audit[..]))])?;
            add.execute(params!["archive_id", hex(&ring.archive_id)])?;
            for k in &ring.old_files {
                add.execute(params!["files", *Zeroizing::new(hex(&k[..]))])?;
            }
            c.execute("DELETE FROM rekey_pending", [])?;
            let mut add = c.prepare("INSERT INTO rekey_pending (name, bytes) VALUES (?1, ?2)")?;
            for (name, bytes) in files {
                add.execute(params![name, *bytes as i64])?;
            }
            let bytes: u64 = files.iter().map(|f| f.1).sum();
            c.execute(
                "INSERT OR REPLACE INTO rekey_job (id, total_files, total_bytes) VALUES (1, ?1, ?2)",
                params![files.len() as i64, bytes as i64],
            )?;
            self.audit_append(c, "CHANGE_PASSWORD", None, Some(&format!("new_master_key=1;files={}", files.len())))
        })
    }

    pub fn rekey_job(&self) -> Result<Option<RekeyJob>> {
        let n = |v: i64| u64::try_from(v).unwrap_or(0);
        Ok(self
            .conn
            .query_row(
                "SELECT total_files, total_bytes, paused, finished_at IS NOT NULL,
                        (SELECT COUNT(*) FROM rekey_pending WHERE problem IS NULL),
                        (SELECT COALESCE(SUM(bytes), 0) FROM rekey_pending WHERE problem IS NULL),
                        (SELECT COUNT(*) FROM rekey_pending WHERE problem IS NOT NULL)
                 FROM rekey_job WHERE id = 1",
                [],
                |r| {
                    Ok(RekeyJob {
                        total_files: n(r.get(0)?),
                        total_bytes: n(r.get(1)?),
                        paused: r.get(2)?,
                        finished: r.get(3)?,
                        left_files: n(r.get(4)?),
                        left_bytes: n(r.get(5)?),
                        problems: n(r.get(6)?),
                    })
                },
            )
            .optional()?)
    }

    /// Documenti ancora da ricifrare, dal più piccolo: così i conteggi si muovono subito.
    pub fn rekey_todo(&self) -> Result<Vec<(String, u64)>> {
        let mut st = self.conn.prepare("SELECT name, bytes FROM rekey_pending WHERE problem IS NULL ORDER BY bytes, name")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)?.max(0) as u64)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Documenti a posto (o non più nell'archivio) dall'ultima chiamata.
    pub fn rekey_done(&self, names: &[String]) -> Result<()> {
        self.tx(|c| {
            let mut del = c.prepare("DELETE FROM rekey_pending WHERE name = ?1")?;
            for n in names {
                del.execute(params![n])?;
            }
            Ok(())
        })
    }

    pub fn rekey_problem(&self, name: &str, problem: &str) -> Result<()> {
        self.tx(|c| {
            c.execute("UPDATE rekey_pending SET problem = ?2 WHERE name = ?1", params![name, problem])?;
            Ok(())
        })
    }

    /// Trovato alla fine ancora con la chiave vecchia (per esempio passato in quarantena nel frattempo).
    pub fn rekey_add(&self, files: &[(String, u64)]) -> Result<()> {
        self.tx(|c| {
            for (name, bytes) in files {
                let added = c.execute("INSERT OR IGNORE INTO rekey_pending (name, bytes) VALUES (?1, ?2)", params![name, *bytes as i64])?;
                c.execute(
                    "UPDATE rekey_job SET total_files = total_files + ?1, total_bytes = total_bytes + ?1 * ?2 WHERE id = 1",
                    params![added as i64, *bytes as i64],
                )?;
            }
            Ok(())
        })
    }

    pub fn rekey_known(&self, name: &str) -> Result<bool> {
        Ok(self.conn.query_row("SELECT EXISTS (SELECT 1 FROM rekey_pending WHERE name = ?1)", params![name], |r| r.get(0))?)
    }

    pub fn rekey_pause(&self, paused: bool) -> Result<()> {
        self.tx(|c| {
            c.execute("UPDATE rekey_job SET paused = ?1 WHERE id = 1 AND finished_at IS NULL", params![paused])?;
            Ok(())
        })
    }

    pub fn rekey_finish(&self) -> Result<()> {
        self.tx(|c| {
            let changed = c.execute("UPDATE rekey_job SET finished_at = ?1, paused = 0 WHERE id = 1 AND finished_at IS NULL", params![now(c)?])?;
            if changed == 0 {
                return Ok(());
            }
            let (files, problems): (i64, i64) = c.query_row(
                "SELECT total_files, (SELECT COUNT(*) FROM rekey_pending) FROM rekey_job WHERE id = 1", [], |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            self.audit_append(c, "CHANGE_PASSWORD", None, Some(&format!("files_rekeyed={};problems={problems}", files - problems)))
        })
    }

    /// Il file del database è integro, pagina per pagina e nella struttura.
    pub fn check_integrity(&self) -> Result<()> {
        let pages: Vec<String> = self.conn.prepare("PRAGMA cipher_integrity_check")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let structure: String = self.conn.query_row("PRAGMA integrity_check(1)", [], |r| r.get(0))?;
        if pages.is_empty() && structure == "ok" { Ok(()) } else { Err(DbError::InvalidState("la copia del database non è integra")) }
    }
}
