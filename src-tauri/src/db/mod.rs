//! Database cifrato (SQLCipher): schema, migrazioni, ricerca FTS5, cestino,
//! audit log a catena HMAC, backup cifrato.
//!
//! Cargo.toml:
//! ```toml
//! rusqlite = { version = "0.32", features = ["bundled-sqlcipher-vendored-openssl", "backup"] }
//! uuid     = { version = "1", features = ["v4"] }
//! hmac     = "0.12"
//! ```
//! La chiave del DB arriva da `crypto::Keys` (derivata dalla master key): il
//! salt Argon2 e i parametri stanno in `vault.meta`, non qui.
//!
//! NOTA: finché l'app non è in produzione, MIGRATION_V1 si può modificare
//! (cancella il .db di sviluppo e riparti). Dal primo dato reale in poi ogni
//! cambio schema = nuova voce in MIGRATIONS. Per non dimenticarlo, imposta
//! `FROZEN_V1_SHA256` (il test `migration_v1_congelata` stampa l'hash corrente).

use crate::crypto::{hex, Keys};
use hmac::{Hmac, Mac};
use rusqlite::{
    params, params_from_iter, types::Value, Connection, OpenFlags, OptionalExtension, Transaction,
    TransactionBehavior,
};
use sha2::Sha256;
use std::{io, path::Path, time::Duration};
use zeroize::Zeroizing;

mod error;
mod schema;
mod audit;
mod patients;
mod documents;
mod settings;
mod rekey;
mod notes;
mod appointments;
mod anamnesis;
mod dental;
mod stats;
mod filters;

pub use error::*;
pub use schema::*;
pub use audit::*;
pub use dental::{PrivacyRecord, ToothState, TOOTH_CONDITIONS};
pub use anamnesis::{MAX_ANAMNESIS_FIELD_CHARS, MAX_CLINICAL_NOTES_CHARS};
pub use stats::MonthCount;
pub use appointments::{Appointment, AppointmentFields, APPOINTMENT_STATUSES, MAX_APPOINTMENT_LABEL_CHARS};
pub use filters::PatientFilters;
pub use notes::{MAX_NOTE_CHARS, MAX_NOTE_DOCUMENTS, MAX_REASON_CHARS};
pub use settings::SETTING_AUDIT_FULL_CHECK_AT;
#[cfg(test)]
pub use settings::{SETTING_TRASH_PURGE_PASSWORD, SETTING_TRASH_RETENTION_DAYS};

pub use patients::{PatientMatch, GUARDIAN_ROLES};

// ───────── Utilità ─────────

pub fn new_uuid() -> String { uuid::Uuid::new_v4().to_string() }

/// Trim + maiuscolo + niente spazi interni; stringa vuota → None.
pub fn normalize_fiscal_code(raw: Option<&str>) -> Option<String> {
    raw.map(|s| s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_uppercase())
        .filter(|s| !s.is_empty())
}

fn now(conn: &Connection) -> Result<String> {
    Ok(conn.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |r| r.get(0))?)
}

/// Versione (`updated_at`) da scrivere dopo `current`: l'ora di adesso, ma sempre successiva.
/// Due salvataggi nello stesso millisecondo, o l'orologio portato indietro, non devono dare la
/// stessa versione a dati diversi.
fn next_version(conn: &Connection, current: Option<&str>) -> Result<String> {
    let ts = now(conn)?;
    match current {
        Some(v) if ts.as_str() <= v => Ok(conn
            .query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ', ?1, '+0.002 seconds')", params![v], |r| r.get::<_, Option<String>>(0))?
            .unwrap_or(ts)),
        _ => Ok(ts),
    }
}

/// Data reale, >= 1900-01-01 e non futura (ora locale).
fn check_birth_date(conn: &Connection, birth: &str) -> Result<()> {
    let ok: bool = conn.query_row(
        "SELECT date(?1, '+0 days') IS NOT NULL AND date(?1, '+0 days') = ?1
                AND ?1 >= '1900-01-01' AND ?1 <= date('now','localtime')",
        params![birth],
        |r| r.get(0),
    )?;
    if ok { Ok(()) } else { Err(DbError::InvalidInput("data di nascita non valida")) }
}

fn active_patient_by_cf(conn: &Connection, cf: &str, except_id: Option<&str>) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT id FROM patients WHERE fiscal_code = ?1 AND deleted_at IS NULL AND id IS NOT ?2",
            params![cf, except_id],
            |r| r.get(0),
        )
        .optional()?)
}

// ───────── Connessione ─────────

fn apply_key(conn: &Connection, keys: &Keys) -> Result<()> {
    let k = keys.sqlcipher_key_pragma_value();
    conn.pragma_update(None, "key", k.as_str())?;
    // Senza SQLCipher `PRAGMA key` non fa nulla e il DB resterebbe in chiaro.
    let v: Option<String> = conn.query_row("PRAGMA cipher_version", [], |r| r.get(0)).optional()?;
    if v.is_none_or(|s| s.is_empty()) {
        return Err(DbError::SqlcipherMissing);
    }
    conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0))
        .map_err(|_| DbError::WrongKeyOrNotDatabase)?;
    Ok(())
}

#[derive(Debug, PartialEq)]
pub struct PatientHit {
    pub id: String,
    pub first_name: String,
    pub last_name: String,
    pub birth_date: String,
}

/// Dati anagrafici di una scheda, per la creazione e la modifica. I recapiti `None` (o
/// vuoti) non ci sono. Le note cliniche stanno nell'anamnesi (V7).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PatientFields<'a> {
    pub first_name: &'a str,
    pub last_name: &'a str,
    pub birth_date: &'a str,
    pub fiscal_code: Option<&'a str>,
    pub phone: Option<&'a str>,
    pub email: Option<&'a str>,
    pub address: Option<&'a str>,
    /// `"M"` o `"F"` (V9).
    pub sex: Option<&'a str>,
    /// Comune (o stato estero) di nascita come lo si legge, es. "Roma (RM)" (V9).
    pub birth_place: Option<&'a str>,
    /// Codice catastale del luogo di nascita, es. `H501` (V9).
    pub birth_place_code: Option<&'a str>,
    /// Genitore, tutore o amministratore di sostegno (V11). In modifica `None` lo toglie.
    pub guardian: Option<GuardianFields<'a>>,
}

/// Genitore o tutore come arriva dal modulo (vedi `normalize_guardian`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GuardianFields<'a> {
    /// `genitore`, `tutore` o `amministratore`.
    pub role: &'a str,
    pub name: &'a str,
    pub fiscal_code: Option<&'a str>,
    pub phone: Option<&'a str>,
    pub email: Option<&'a str>,
}

/// Genitore, tutore legale o amministratore di sostegno della scheda (V11).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Guardian {
    pub role: String,
    pub name: String,
    pub fiscal_code: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
}

impl<'a> PatientFields<'a> {
    /// I soli dati obbligatori (più il codice fiscale): il resto vuoto.
    pub fn new(first_name: &'a str, last_name: &'a str, birth_date: &'a str, fiscal_code: Option<&'a str>) -> Self {
        Self { first_name, last_name, birth_date, fiscal_code, ..Default::default() }
    }
}

/// Ordinamento dell'elenco dei pazienti.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatientSort {
    /// Schede create più di recente prima.
    Created,
    /// Schede aperte (VIEW_PATIENT) più di recente prima; mai aperte in fondo.
    LastOpened,
    /// Cognome e nome, A-Z.
    Name,
    /// Più giovani prima.
    Youngest,
    /// Più anziani prima.
    Oldest,
}

/// Riga dell'elenco dei pazienti.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatientListItem {
    pub id: String,
    pub first_name: String,
    pub last_name: String,
    pub birth_date: String,
    pub created_at: String,
    /// Ultima apertura della scheda (dal registro degli accessi), se mai aperta.
    pub last_opened: Option<String>,
    /// Documenti fuori dal cestino.
    pub documents: u32,
    pub summary: ClinicalSummary,
}

/// Colpo d'occhio sul caso clinico, per l'elenco e l'intestazione della scheda. Tutto
/// ricavato dai dati che ci sono già: nessun campo da tenere aggiornato a mano.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClinicalSummary {
    /// Allergie dell'anamnesi (accorciate), se indicate.
    pub allergies: Option<String>,
    /// Denti con lavoro da fare: carie o da estrarre.
    pub to_treat: Vec<u8>,
    /// Ultima visita: data e motivo.
    pub last_visit: Option<(String, String)>,
    /// Richiamo indicato nell'ultima visita.
    pub next_visit: Option<String>,
    /// Primo appuntamento fissato da oggi in poi: giorno e minuti dalla mezzanotte.
    pub next_appointment: Option<(String, u16)>,
    /// Annotazioni del diario clinico (visite, telefonate, controlli) in tutto.
    pub visits: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentRecord {
    pub id: String,
    pub patient_id: String,
    pub original_filename: String,
    pub mime_type: String,
    pub category_tag: String,
    /// Dimensione del file in chiaro.
    pub size_bytes: u64,
    pub sha256: String,
    pub created_at: String,
    pub deleted_at: Option<String>,
    /// Denti a cui si riferisce (V8), in ordine.
    pub teeth: Vec<u8>,
    /// Orientamento nel visualizzatore (V15): 0, 90, 180 o 270 gradi in senso orario.
    pub rotation: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatientRecord {
    pub id: String,
    pub first_name: String,
    pub last_name: String,
    pub birth_date: String,
    pub fiscal_code: Option<String>,
    pub created_at: String,
    pub deleted_at: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    /// Indirizzo su una riga (via, CAP, città), facoltativo (V5).
    pub address: Option<String>,
    /// Sesso, luogo e codice catastale del luogo di nascita, facoltativi (V9).
    pub sex: Option<String>,
    pub birth_place: Option<String>,
    pub birth_place_code: Option<String>,
    /// Genitore o tutore, se indicato (V11).
    pub guardian: Option<Guardian>,
    /// Versione di questi dati (V14): va ridata a `update_patient_from`.
    pub updated_at: Option<String>,
}

/// Nota veloce di una scheda.
/// Annotazione del diario clinico: una visita (o una telefonata, un controllo).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatientNote {
    pub id: String,
    pub patient_id: String,
    /// Giorno della visita, `YYYY-MM-DD`.
    pub visit_date: String,
    /// Motivo / prestazione, anche vuoto.
    pub reason: String,
    pub body: String,
    /// Richiamo: quando rivedere il paziente, se indicato.
    pub next_visit_date: Option<String>,
    /// Denti trattati o controllati (V8), in ordine.
    pub teeth: Vec<u8>,
    /// Documenti collegati, fuori dal cestino.
    pub document_ids: Vec<String>,
    pub created_at: String,
    /// Ultima modifica, se modificata.
    pub updated_at: Option<String>,
}

/// Contenuto di un'annotazione da salvare. Testo o motivo: almeno uno dei due.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoteFields<'a> {
    pub visit_date: &'a str,
    pub reason: &'a str,
    pub body: &'a str,
    pub next_visit_date: Option<&'a str>,
    pub document_ids: &'a [String],
    pub teeth: &'a [u8],
}

/// Anamnesi del paziente (vuota se mai compilata).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Anamnesis {
    pub allergies: String,
    pub conditions: String,
    pub medications: String,
    pub clinical_notes: String,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AnamnesisFields<'a> {
    pub allergies: &'a str,
    pub conditions: &'a str,
    pub medications: &'a str,
    pub clinical_notes: &'a str,
}

/// Richiamo in scadenza (pagina iniziale).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recall {
    pub patient_id: String,
    pub first_name: String,
    pub last_name: String,
    pub birth_date: String,
    pub next_visit_date: String,
    /// Motivo della visita in cui è stato fissato.
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashedPatient {
    pub id: String,
    pub first_name: String,
    pub last_name: String,
    pub birth_date: String,
    pub fiscal_code: Option<String>,
    pub deleted_at: String,
    /// Documenti collegati al paziente (tornano con lui al ripristino se erano stati cestinati insieme).
    pub documents: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trash {
    pub patients: Vec<TrashedPatient>,
    /// Documenti cestinati singolarmente (non insieme a un paziente).
    pub documents: Vec<TrashedDocument>,
}

/// Documento nel cestino con il nome del suo paziente (da solo il nome file non basta).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashedDocument {
    pub doc: DocumentRecord,
    pub patient_first_name: String,
    pub patient_last_name: String,
}

const DOC_COLS: &str =
    "id, patient_id, original_filename, mime_type, category_tag, size_bytes, sha256, created_at, deleted_at, teeth, rotation";

fn doc_from_row(r: &rusqlite::Row) -> rusqlite::Result<DocumentRecord> {
    let size: i64 = r.get(5)?;
    Ok(DocumentRecord {
        id: r.get(0)?, patient_id: r.get(1)?, original_filename: r.get(2)?, mime_type: r.get(3)?,
        category_tag: r.get(4)?, size_bytes: size as u64, sha256: r.get(6)?, created_at: r.get(7)?,
        deleted_at: r.get(8)?, teeth: dental::teeth_from_text(&r.get::<_, String>(9)?), rotation: r.get(10)?,
    })
}

/// Caratteri di controllo e segni invisibili di formato (direzione del testo, spazi a
/// larghezza zero, BOM): non hanno posto in un nome.
fn invisible_or_control(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
}

/// Normalizza e valida nome, cognome e codice fiscale.
fn clean_patient_fields(first: &str, last: &str, fiscal_code: Option<&str>) -> Result<(String, String, Option<String>)> {
    let (first, last) = (first.trim(), last.trim());
    if first.is_empty() || last.is_empty() {
        return Err(DbError::InvalidInput("nome e cognome obbligatori"));
    }
    // a capo, NUL, sequenze ESC e segni che invertono il verso del testo finirebbero tali e
    // quali nei nomi dei file e nella scheda esportata
    if first.chars().chain(last.chars()).any(invisible_or_control) {
        return Err(DbError::InvalidInput("nome o cognome con caratteri non ammessi"));
    }
    let cf = normalize_fiscal_code(fiscal_code);
    if let Some(cf) = &cf
        && (cf.len() != 16 || !cf.chars().all(|c| c.is_ascii_alphanumeric()))
    {
        return Err(DbError::InvalidInput("codice fiscale non valido"));
    }
    Ok((first.to_string(), last.to_string(), cf))
}

pub struct NewDocument<'a> {
    pub id: &'a str,
    pub patient_id: &'a str,
    pub original_filename: &'a str,
    pub mime_type: &'a str,
    pub category_tag: &'a str,
    pub size_bytes: u64,
    pub sha256: [u8; 32],
}

/// Cosa eliminare definitivamente dal cestino: gli elementi scelti dall'utente (id di
/// documenti e di pazienti) o quelli scaduti dello svuotamento automatico, se attivato.
/// Si eliminano solo se ancora nel cestino.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PurgeScope {
    pub documents: Vec<String>,
    pub patients: Vec<String>,
    /// Svuotamento automatico (registro `auto=1`) invece che scelta dell'utente (`manual=1`).
    pub auto: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct PurgeReport {
    pub documents: u32,
    pub patients: u32,
    /// File che non si sono riusciti a mettere da parte: la riga resta e verrà ritentata.
    pub failed_files: u32,
    /// Riga già decisa (eliminata o tenuta) ma file rimasto in `purging/`: lo sistema
    /// `recover_purging` alla prossima esecuzione.
    pub deferred_files: u32,
    /// Elementi ripristinati mentre il purge era in corso: lasciati com'erano.
    pub skipped: u32,
    /// Interrotto perché l'archivio è stato bloccato.
    pub interrupted: bool,
}

/// Database aperto, con chiave audit e operatore corrente.
/// Non è `Sync`: mettilo in un `Mutex<Db>` nello stato di Tauri.
pub struct Db {
    conn: Connection,
    audit_key: Zeroizing<[u8; 32]>,
    actor: String,
    /// Aggiunto ai dettagli di ogni riga del registro scritta da questa connessione (vedi
    /// `mark_audit`).
    audit_mark: Option<&'static str>,
}

impl Db {
    /// Apre un database ESISTENTE. Non lo crea mai: con un percorso sbagliato (o un
    /// file vuoto) SQLite ne creerebbe uno nuovo e vuoto, e i documenti registrati
    /// sembrerebbero spariti mentre i `.enc` restano sul disco senza record.
    pub fn open(path: &Path, keys: &Keys, actor: &str) -> Result<Db> {
        match std::fs::metadata(path) {
            Ok(m) if m.is_file() && m.len() > 0 => {}
            Ok(_) => return Err(DbError::DatabaseMissing),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(DbError::DatabaseMissing),
            Err(e) => return Err(e.into()),
        }
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        Self::setup(conn, keys, actor, true, Some(path))
    }

    /// Crea un database NUOVO (errore se il file esiste). Da usare solo al primo avvio,
    /// insieme alla creazione di `vault.meta`; il chiamante deve rifiutarsi di farlo se
    /// la cartella dei documenti contiene già file `.enc`.
    pub fn create(path: &Path, keys: &Keys, actor: &str) -> Result<Db> {
        if path.exists() {
            return Err(DbError::AlreadyExists);
        }
        let result = Connection::open(path).map_err(DbError::from).and_then(|c| Self::setup(c, keys, actor, true, None));
        if result.is_err() {
            for suffix in ["", "-wal", "-shm"] {
                let mut name = path.as_os_str().to_owned();
                name.push(suffix);
                let _ = std::fs::remove_file(std::path::PathBuf::from(name));
            }
        }
        result
    }

    #[cfg(test)]
    pub fn open_in_memory(keys: &Keys, actor: &str) -> Result<Db> {
        Self::setup(Connection::open_in_memory()?, keys, actor, false, None)
    }

    fn setup(mut conn: Connection, keys: &Keys, actor: &str, wal: bool, path: Option<&Path>) -> Result<Db> {
        apply_key(&conn, keys)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        if wal {
            conn.pragma_update_and_check(None, "journal_mode", "WAL", |_| Ok(()))?;
            // FULL, non NORMAL: con WAL+NORMAL un blackout può perdere transazioni già
            // confermate. Qui le scritture sono poche (un paio al minuto): il costo di un
            // fsync per commit è irrilevante, e così "confermato" significa "su disco".
            conn.pragma_update(None, "synchronous", "FULL")?;
        }
        conn.pragma_update(None, "foreign_keys", "ON")?;
        // Le pagine liberate (righe eliminate definitivamente, diritto all'oblio) si azzerano
        // invece di restare nel file: cifrate, ma leggibili da chiunque abbia la chiave. Le
        // scritture sono poche, il costo è trascurabile.
        conn.pragma_update(None, "secure_delete", "ON")?;
        if let Some(path) = path {
            backup_before_migration(&conn, path, keys)?;
        }
        migrate(&mut conn)?;
        // dopo un cambio della chiave principale il registro continua con la sua chiave di sempre
        let audit_key = rekey::read_ring(&conn)?.map_or_else(|| Zeroizing::new(*keys.audit_key()), |r| r.audit);
        Ok(Db { conn, audit_key, actor: actor.to_string(), audit_mark: None })
    }

    #[cfg(test)]
    pub fn set_actor(&mut self, actor: &str) { self.actor = actor.to_string(); }
    #[cfg(test)]
    pub fn conn(&self) -> &Connection { &self.conn }

    /// Esegue `f` in una transazione IMMEDIATE: o tutto o niente, audit incluso.
    fn tx<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let out = f(&self.conn)?; // su Err la transazione viene annullata alla drop
        tx.commit()?;
        Ok(out)
    }

    /// Esegue `f` in una transazione DEFERRED di sola lettura: con WAL tutte le letture vedono
    /// lo stesso stato del database (quello della prima), anche se un'altra connessione scrive
    /// nel frattempo. Dentro `f` niente scritture: la loro transazione IMMEDIATE fallirebbe.
    pub fn read_consistent<T>(&self, f: impl FnOnce(&Db) -> Result<T>) -> Result<T> {
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Deferred)?;
        let out = f(self)?;
        tx.commit()?;
        Ok(out)
    }

    /// Riporta nel database le pagine del WAL e lo svuota, così le pagine azzerate da
    /// `secure_delete` non sopravvivono come copie vecchie nel file `-wal`. Se un'altra
    /// connessione sta leggendo il checkpoint resta parziale: lo completerà la chiusura.
    pub fn checkpoint_truncate(&self) -> Result<()> {
        self.conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        Ok(())
    }

    /// Adesso, nello stesso formato dei timestamp salvati (`YYYY-MM-DDTHH:MM:SS.sssZ`).
    pub fn now_utc(&self) -> Result<String> {
        now(&self.conn)
    }

    // ───── backup ─────

    /// Copia consistente e CIFRATA con la stessa chiave (API di backup di SQLite,
    /// niente `VACUUM INTO`). `dest` non deve esistere. Non richiede di fermare l'app.
    pub fn backup_to(&self, dest: &Path, keys: &Keys) -> Result<()> {
        if dest.exists() {
            return Err(DbError::InvalidInput("la destinazione del backup esiste già"));
        }
        let result = (|| -> Result<()> {
            let mut dst = Connection::open(dest)?;
            apply_key(&dst, keys)?;
            let b = rusqlite::backup::Backup::new(&self.conn, &mut dst)?;
            b.run_to_completion(64, Duration::from_millis(5), None)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(dest);
        }
        result
    }
}

/// `gestionale.db` → `gestionale.db.pre-v1`: copia del database com'era allo schema `version`.
pub fn pre_migration_path(path: &Path, version: usize) -> std::path::PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".pre-v{version}"));
    std::path::PathBuf::from(name)
}

/// Prima di aggiornare lo schema si mette da parte una copia cifrata del database così
/// com'è. Una versione nuova dell'app con un problema si può sostituire con la vecchia, ma
/// la vecchia non apre un database già migrato (lo rifiuta apposta): apre invece la copia.
/// Se la copia di quella versione esiste già la si tiene: è la più vicina all'originale.
/// Se non si riesce a farla, la migrazione non parte.
fn backup_before_migration(conn: &Connection, path: &Path, keys: &Keys) -> Result<()> {
    let current: usize = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if current == 0 || current >= MIGRATIONS.len() {
        return Ok(()); // database appena creato o già aggiornato
    }
    let dest = pre_migration_path(path, current);
    if dest.exists() {
        return Ok(());
    }
    let mut tmp = dest.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    let _ = std::fs::remove_file(&tmp);
    let result = (|| -> Result<()> {
        {
            let mut dst = Connection::open(&tmp)?;
            apply_key(&dst, keys)?; // stessa chiave: la copia è cifrata come l'originale
            let b = rusqlite::backup::Backup::new(conn, &mut dst)?;
            b.run_to_completion(64, Duration::from_millis(5), None)?;
        }
        // su Windows FlushFileBuffers richiede un handle aperto in scrittura
        std::fs::OpenOptions::new().write(true).open(&tmp)?.sync_all()?;
        std::fs::rename(&tmp, &dest)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod upgrade_tests;
