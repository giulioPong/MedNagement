//! Struttura della cartella dati, lock di istanza e comando `--backup-db` per lo scheduler.
//!
//! # Perché il backup non presidiato non usa la chiave
//! La chiave nasce dalla password e uno scheduler notturno non può averla; salvarla da
//! qualche parte per lui indebolirebbe tutto il resto. Ma non serve: `gestionale.db` è già
//! cifrato da SQLCipher, quindi basta copiarlo quando nessuno ci scrive. Serve solo
//! sapere se l'app è aperta, e lo dice il lock di istanza:
//! - app CHIUSA (lock libero): si tiene il lock (l'app non può partire nel frattempo) e si
//!   copiano il DB cifrato e `vault/audit.checkpoint`. Alla chiusura l'app ha già fatto
//!   checkpoint del WAL e scritto il checkpoint dell'audit, quindi la coppia è coerente;
//!   se invece il DB ha ancora un `-wal` (blackout o crash), si copia lo snapshot dell'app
//!   qui sotto, con un avviso, invece di fallire fino alla prossima apertura dell'app;
//! - app APERTA (lock occupato): si copia l'ultimo snapshot che l'app scrive da sola in
//!   `backup-staging/` (alla chiusura della sessione e ogni 30 minuti). Si legge prima il
//!   checkpoint e poi il DB: il DB può solo essere più recente, mai più vecchio.
//!
//! In `<staging>` finiscono sempre `gestionale.db` e `audit.checkpoint`, scritti via file
//! temporaneo + rename, prima il DB e poi il checkpoint.
//!
//! # Backup completo (`--backup <cartella>`, configurato dalle Impostazioni)
//! `backup_full` usa la stessa copia coerente del DB e in più porta nella cartella scelta
//! (di solito un disco esterno) tutto il resto, senza strumenti esterni:
//! `<cartella>/MedNagement-backup/` con `gestionale.db`, `vault/` (chiavi avvolte e documenti
//! `.enc`, che non cambiano mai: si copiano solo i nuovi) e `storico/AAAA-MM-GG/` con le
//! ultime copie giornaliere del database. Ha la stessa struttura della cartella dei dati: si
//! ripristina con "Ripristina da copia" (`commands/restore.rs`). Tutto resta cifrato.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// Deve coincidere con `identifier` in `tauri.conf.json` (verificato da un test): Tauri usa
/// questo nome per la cartella dati dell'app.
pub const APP_IDENTIFIER: &str = "com.p0ng.mednagement";
pub const LEGACY_APP_IDENTIFIER: &str = "com.p0ng.dental-clinic-dms";

pub const VAULT_DIR: &str = "vault";
pub const DB_FILE: &str = "gestionale.db";
pub const STAGING_DIR: &str = "backup-staging";
/// Testi dei moduli da stampare, se personalizzati (vedi `commands::dental`).
pub const TEMPLATES_FILE: &str = "modelli.json";
pub const LOCK_FILE: &str = "app.lock";
/// Presente mentre `--backup-db` tiene il lock: dice all'app che vale la pena aspettare.
pub const BACKUP_MARKER: &str = "backup.running";
pub const CHECKPOINT_FILE: &str = "audit.checkpoint";
const LOG_FILE: &str = "backup-db.log";
/// Cartella creata dentro quella scelta per il backup completo.
pub const BACKUP_FOLDER: &str = "MedNagement-backup";
/// Copie giornaliere del database dentro il backup completo.
pub const HISTORY_DIR: &str = "storico";
/// Quante copie giornaliere del database tenere.
pub const HISTORY_KEEP: usize = 7;
/// Dentro la cartella del giorno: i documenti tolti dall'archivio quel giorno (eliminati
/// definitivamente o messi in quarantena). Spariscono con la cartella dopo `HISTORY_KEEP` giorni.
pub const REMOVED_DIR: &str = "eliminati";
/// Nel backup completo, fuori da `storico/` (quindi senza rotazione): le copie precedenti dei
/// documenti che risultano cambiati nell'archivio, in `sostituiti/<AAAA-MM-GG>/`. Un `.enc`
/// non cambia mai: se cambia, quella vecchia è con ogni probabilità la copia buona.
pub const REPLACED_DIR: &str = "sostituiti";
/// Per quanti giorni l'esito del backup continua a segnalare i documenti cambiati: con una sola
/// notte, chi non guarda le Impostazioni quel giorno non lo saprebbe mai.
const REPLACED_WARNING_DAYS: u64 = 30;
/// Nel backup completo: documenti già spariti dall'archivio ma visti per la prima volta con
/// l'app aperta, da togliere al giro successivo se mancano ancora (vedi `backup_full`).
const PENDING_REMOVAL_FILE: &str = "da-togliere.txt";
/// Cartella della quarantena dentro `vault/` (`.enc` senza riga nel database).
pub const QUARANTINE_DIR: &str = "quarantine";
/// In `vault/`: identificativo dell'archivio (vedi `Keys::archive_id`), scritto dall'app a ogni
/// sblocco. Il backup non presidiato non ha la chiave e lo legge da qui.
pub const ARCHIVE_ID_FILE: &str = "archive.id";
/// In `vault/`: documenti ricifrati dal programma dopo un cambio della chiave principale, una riga
/// `<nome> <intestazione in esadecimale>` ciascuno (vedi `storage::rekey`). Nel backup, lo stesso elenco
/// dice quali sono già stati copiati nella versione nuova.
pub const REKEY_LIST: &str = "ricifrati.txt";
/// Nella cartella dei dati: database e chiavi nuovi pronti a prendere il posto di quelli in uso. Lo
/// scambio è in corso finché c'è `KEY_SWITCH_READY` (vedi `commands::key_rotation`).
pub const KEY_SWITCH_DIR: &str = "chiave-in-corso";
pub const KEY_SWITCH_READY: &str = "pronto";
const BACKUP_README: &str = "LEGGIMI.txt";
const BACKUP_README_TEXT: &str = "MedNagement - backup dell'archivio\r\n\
\r\n\
Questa cartella e' la copia di sicurezza dell'archivio dei pazienti, aggiornata ogni\r\n\
notte. Schede e documenti sono CIFRATI: senza la password dell'archivio (o la chiave\r\n\
di recupero) nessuno puo' leggerli. In chiaro ci sono solo i testi dei moduli da\r\n\
stampare (modelli.json), che non contengono dati dei pazienti.\r\n\
\r\n\
Per rimetterla in uso: apri MedNagement, scegli \"Ripristina da una copia\" nella\r\n\
schermata della password e indica questa cartella. In storico\\ ci sono le copie del\r\n\
database degli ultimi giorni (e i documenti eliminati in quei giorni), se servisse\r\n\
tornare indietro.\r\n\
\r\n\
Non modificare e non spostare i file qui dentro.\r\n";
/// Esito dell'ultimo `--backup-db`, nella cartella DATI (non nello staging, che può essere
/// ovunque): l'app lo legge per mostrare lo stato del backup senza configurazione.
pub const LAST_BACKUP_FILE: &str = "backup-last.json";

/// Contenuto di `backup-last.json`.
#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct LastBackup {
    /// Millisecondi dal 1970 (UTC).
    pub at_ms: u64,
    /// Backup eseguito.
    pub ok: bool,
    /// Backup eseguito ma da controllare: documenti risultati cambiati nell'archivio, le cui
    /// copie precedenti sono in `sostituiti/`. Assente nei file scritti dalle versioni prima.
    #[serde(default)]
    pub warning: bool,
    /// Riga di esito, senza percorsi.
    pub message: String,
}

impl LastBackup {
    pub fn read(data_dir: &Path) -> Option<LastBackup> {
        serde_json::from_slice(&fs::read(data_dir.join(LAST_BACKUP_FILE)).ok()?).ok()
    }
}

pub(crate) fn record_last_backup(data_dir: &Path, ok: bool, warning: bool, message: &str) {
    let at_ms = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    let last = LastBackup { at_ms, ok, warning, message: message.to_string() };
    if let Ok(json) = serde_json::to_vec(&last) {
        // best effort: il backup vero è già fatto (o fallito) e registrato nel log
        let _ = write_atomic(&data_dir.join(LAST_BACKUP_FILE), &json);
    }
}

/// Codici di uscita di `--backup-db`, per lo scheduler.
pub mod exit {
    pub const OK: i32 = 0;
    /// Argomenti non validi.
    pub const USAGE: i32 = 2;
    /// Backup non eseguito: il motivo è in `<staging>/backup-db.log`.
    pub const FAILED: i32 = 1;
}

// ───────── Lock di istanza ─────────

/// Lock esclusivo su `<dati>/app.lock`, tenuto per tutta la vita del processo. Garantisce
/// una sola istanza dell'app e dice al backup se il DB può essere scritto. Il sistema
/// operativo lo rilascia anche se il processo termina in modo anomalo.
pub struct InstanceLock {
    _file: File,
}

impl InstanceLock {
    /// `Ok(None)` se un altro processo lo tiene.
    pub fn try_acquire(data_dir: &Path) -> std::io::Result<Option<InstanceLock>> {
        fs::create_dir_all(data_dir)?;
        let file = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(data_dir.join(LOCK_FILE))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(InstanceLock { _file: file })),
            Err(fs::TryLockError::WouldBlock) => Ok(None),
            Err(fs::TryLockError::Error(e)) => Err(e),
        }
    }

    /// Per l'avvio dell'app. Se il lock è del backup (c'è `backup.running`) aspetta fino a
    /// `wait`, che di solito dura pochi istanti; se è di un'altra istanza dell'app non ha senso
    /// aspettare e restituisce subito `None`.
    pub fn acquire_for_app(data_dir: &Path, wait: Duration) -> std::io::Result<Option<InstanceLock>> {
        if let Some(l) = Self::try_acquire(data_dir)? {
            return Ok(Some(l));
        }
        if !data_dir.join(BACKUP_MARKER).exists() {
            return Ok(None);
        }
        Self::acquire_waiting(data_dir, wait)
    }

    /// Riprova fino a `wait` (il backup tiene il lock per pochi istanti).
    pub fn acquire_waiting(data_dir: &Path, wait: Duration) -> std::io::Result<Option<InstanceLock>> {
        let deadline = Instant::now() + wait;
        loop {
            if let Some(l) = Self::try_acquire(data_dir)? {
                return Ok(Some(l));
            }
            if Instant::now() >= deadline {
                return Ok(None);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

// ───────── Cartella dati ─────────

/// Cartella dati come la calcola Tauri (`app_data_dir`), senza avviare Tauri.
pub fn default_data_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library").join("Application Support"));
    #[cfg(all(unix, not(target_os = "macos")))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share")));
    base.map(|b| migrate_legacy_data_dir(&b))
}

/// C'è un archivio da aprire: senza `vault.meta` non c'è nulla da sbloccare.
fn has_archive(dir: &Path) -> bool {
    dir.join(VAULT_DIR).join("vault.meta").is_file()
}

/// Cartella dati dopo la rinomina dell'app. Sposta la vecchia cartella su quella nuova; se
/// non ci riesce (su Windows basta un file aperto dalla vecchia versione, da un antivirus o
/// da OneDrive) continua a usare la VECCHIA e riprova al prossimo avvio. Usare la nuova,
/// vuota, mostrerebbe "Crea l'archivio" mentre i dati veri sono altrove.
pub(crate) fn migrate_legacy_data_dir(base: &Path) -> PathBuf {
    let legacy = base.join(LEGACY_APP_IDENTIFIER);
    let current = base.join(APP_IDENTIFIER);
    if !legacy.is_dir() {
        return current;
    }
    if current.exists() {
        // la nuova c'è già: la si usa, a meno che sia rimasta vuota (es. creata da un avvio
        // dopo una rinomina fallita) mentre l'archivio vero è ancora in quella vecchia
        if !has_archive(&current) && has_archive(&legacy) {
            tracing::warn!("cartella dati nuova senza archivio: uso quella col nome precedente");
            return legacy;
        }
        return current;
    }
    match fs::rename(&legacy, &current) {
        Ok(()) => current,
        Err(e) => {
            tracing::warn!(kind = ?e.kind(), "rinomina della cartella dati non riuscita: uso quella col nome precedente, riprovo al prossimo avvio");
            legacy
        }
    }
}

// ───────── Backup ─────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupSource {
    /// App chiusa: copiati DB e checkpoint attuali.
    LiveDatabase,
    /// App aperta: copiato l'ultimo snapshot scritto dall'app.
    AppSnapshot,
    /// App chiusa male (blackout, crash): il database ha un `-wal` non ancora riportato, che
    /// senza la chiave non si può applicare né, per prudenza, copiare nel backup. Copiato
    /// l'ultimo snapshot dell'app; l'esito è un avviso finché l'app non viene riaperta.
    SnapshotAfterUncleanShutdown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupOutcome {
    pub source: BackupSource,
    pub bytes: u64,
    /// Età dello snapshot copiato (app aperta o chiusa male).
    pub snapshot_age: Option<Duration>,
}

impl BackupOutcome {
    /// Copia fatta, ma più vecchia del database: va riaperta l'app (vedi
    /// `BackupSource::SnapshotAfterUncleanShutdown`).
    pub fn needs_attention(&self) -> bool {
        self.source == BackupSource::SnapshotAfterUncleanShutdown
    }

    /// Da dove viene la copia, per la riga di esito.
    fn describe(&self) -> String {
        let minutes = |what: &str| match self.snapshot_age {
            Some(a) => format!("{what} di {} minuti fa", a.as_secs() / 60),
            None => what.to_string(),
        };
        match self.source {
            BackupSource::LiveDatabase => "app chiusa, database attuale".to_string(),
            BackupSource::AppSnapshot => format!("app aperta, {}", minutes("snapshot")),
            BackupSource::SnapshotAfterUncleanShutdown => format!(
                "ATTENZIONE: l'app non è stata chiusa correttamente (spegnimento o blocco del computer); \
                 copiata l'ultima copia salvata dall'app, {}. Apri e chiudi MedNagement perché il \
                 prossimo backup comprenda anche le ultime modifiche",
                minutes("copia")
            ),
        }
    }
}

/// `backup.running`, rimosso alla drop (anche in caso di errore).
struct BackupMarker(PathBuf);

impl BackupMarker {
    fn create(data_dir: &Path) -> Self {
        let p = data_dir.join(BACKUP_MARKER);
        let _ = File::create(&p); // senza segnale l'app non aspetta: nessun danno, solo meno comoda
        BackupMarker(p)
    }
}

impl Drop for BackupMarker {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn copy_atomic(src: &Path, dest: &Path) -> Result<u64, String> {
    let tmp = dest.with_extension("tmp");
    let _ = fs::remove_file(&tmp);
    let n = fs::copy(src, &tmp).map_err(|e| format!("copia di {} non riuscita: {e}", src.file_name().unwrap_or_default().to_string_lossy()))?;
    // su Windows FlushFileBuffers richiede un handle aperto in scrittura
    OpenOptions::new()
        .write(true)
        .open(&tmp)
        .and_then(|f| f.sync_all())
        .map_err(|e| format!("sincronizzazione non riuscita: {e}"))?;
    fs::rename(&tmp, dest).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("impossibile sostituire {}: {e}", dest.file_name().unwrap_or_default().to_string_lossy())
    })?;
    Ok(n)
}

fn write_atomic(dest: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = dest.with_extension("tmp");
    let r = (|| -> std::io::Result<()> {
        let mut f = File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        fs::rename(&tmp, dest)
    })();
    r.map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("impossibile scrivere {}: {e}", dest.file_name().unwrap_or_default().to_string_lossy())
    })
}

/// Un WAL non vuoto con l'app chiusa vuol dire una chiusura non pulita: il file del DB da
/// solo non contiene le ultime modifiche. Non si copia una coppia DB+WAL (un WAL rimasto
/// nello staging rovinerebbe il ripristino di uno snapshot successivo).
/// Il database ha un `-wal` non vuoto: l'app non si è chiusa correttamente.
fn has_pending_wal(db: &Path) -> bool {
    let mut wal = db.as_os_str().to_owned();
    wal.push("-wal");
    fs::metadata(PathBuf::from(wal)).is_ok_and(|m| m.len() > 0)
}

/// Ultimo snapshot scritto dall'app in `backup-staging/`: percorso del DB, checkpoint (letto
/// per primo: il DB può solo essere più recente) ed età.
fn app_snapshot(data_dir: &Path) -> Option<(PathBuf, Vec<u8>, Option<Duration>)> {
    let app_staging = data_dir.join(STAGING_DIR);
    let snap = app_staging.join(DB_FILE);
    let cp = fs::read(app_staging.join(CHECKPOINT_FILE)).ok()?;
    let age = fs::metadata(&snap).ok()?.modified().ok().and_then(|t| SystemTime::now().duration_since(t).ok());
    Some((snap, cp, age))
}

/// Mette in `staging` una coppia coerente `gestionale.db` + `audit.checkpoint`.
pub fn backup_db(data_dir: &Path, staging: &Path) -> Result<BackupOutcome, String> {
    let db = data_dir.join(DB_FILE);
    if !db.exists() {
        return Err(format!("database {DB_FILE} non trovato nella cartella dati"));
    }
    fs::create_dir_all(staging).map_err(|e| format!("cartella di staging non accessibile: {e}"))?;
    if let (Ok(s), Ok(d)) = (fs::canonicalize(staging), fs::canonicalize(data_dir))
        && (s == d || s.starts_with(d.join(VAULT_DIR)))
    {
        return Err("la cartella di staging non può essere la cartella dati né stare dentro vault/".into());
    }

    let lock = InstanceLock::try_acquire(data_dir).map_err(|e| format!("lock di istanza non accessibile: {e}"))?;
    let mut marker: Option<BackupMarker> = None;
    let (source, db_src, cp_bytes, snapshot_age) = match &lock {
        // app chiusa, e non può partire finché teniamo il lock
        Some(_) => {
            marker = Some(BackupMarker::create(data_dir));
            if has_pending_wal(&db) {
                // Chiusa male: il `-wal` senza chiave non si applica, e nel backup non va (il
                // ripristino non prende mai un `-wal`, vedi `.cargo/audit.toml`). Il solo file
                // del database potrebbe mancare di transazioni confermate: si prende l'ultimo
                // snapshot dell'app, che è coerente, invece di saltare il backup fino a quando
                // qualcuno riapre l'app.
                let (snap, cp, age) = app_snapshot(data_dir).ok_or_else(|| {
                    "il database non è stato chiuso correttamente (WAL presente) e non c'è una copia \
                     dell'app da usare: apri e chiudi l'app, poi ripeti il backup"
                        .to_string()
                })?;
                (BackupSource::SnapshotAfterUncleanShutdown, snap, cp, age)
            } else {
                let cp = fs::read(data_dir.join(VAULT_DIR).join(CHECKPOINT_FILE))
                    .map_err(|e| format!("checkpoint dell'audit non leggibile: {e}"))?;
                (BackupSource::LiveDatabase, db, cp, None)
            }
        }
        // app aperta: si usa il suo snapshot (prima il checkpoint, poi il DB)
        None => {
            let (snap, cp, age) = app_snapshot(data_dir).ok_or_else(|| {
                "app aperta e nessuno snapshot ancora disponibile: verrà scritto al prossimo blocco o entro 30 minuti".to_string()
            })?;
            (BackupSource::AppSnapshot, snap, cp, age)
        }
    };

    let same_place = fs::canonicalize(staging).ok() == fs::canonicalize(db_src.parent().unwrap_or(Path::new(""))).ok();
    let bytes = if same_place {
        // lo staging richiesto è quello dell'app: lo snapshot è già lì
        fs::metadata(&db_src).map(|m| m.len()).unwrap_or(0)
    } else {
        let n = copy_atomic(&db_src, &staging.join(DB_FILE))?;
        write_atomic(&staging.join(CHECKPOINT_FILE), &cp_bytes)?;
        n
    };
    drop(marker); // prima il segnale, poi il lock
    drop(lock);
    Ok(BackupOutcome { source, bytes, snapshot_age })
}

/// Identificativo dell'archivio in `vault`, se c'è ed è ben formato.
pub fn read_archive_id(vault: &Path) -> Option<String> {
    let s = fs::read_to_string(vault.join(ARCHIVE_ID_FILE)).ok()?;
    let s = s.trim();
    (s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())).then(|| s.to_ascii_lowercase())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FullBackupOutcome {
    pub db: BackupOutcome,
    /// Documenti copiati questa volta (i nuovi).
    pub new_files: u32,
    /// Documenti presenti nel backup.
    pub total_files: u32,
    /// Documenti non più nell'archivio, spostati questa volta in `storico/<giorno>/eliminati`.
    pub removed_files: u32,
    /// Documenti già nel backup ma cambiati nell'archivio (un `.enc` non cambia mai: disco
    /// guasto, file troncato, ransomware). La copia precedente è stata conservata in
    /// `sostituiti/<giorno>/`, che non ruota mai.
    pub replaced_files: u32,
    /// Documenti con una copia in `sostituiti/` degli ultimi `REPLACED_WARNING_DAYS` giorni, oggi
    /// compreso: l'avviso resta anche se il backup della notte dopo non trova altri cambi.
    pub recently_replaced: u32,
    /// File in `vault/quarantine/` presenti nel backup.
    pub quarantine_files: u32,
    /// Documenti spariti dall'archivio con l'app aperta: restano nel backup fino al giro dopo.
    pub pending_files: u32,
    /// Documenti copiati di nuovo perché ricifrati dal programma con la nuova chiave principale.
    pub rekeyed_files: u32,
    /// Byte copiati questa volta (database compreso).
    pub copied_bytes: u64,
}

impl FullBackupOutcome {
    /// Backup fatto, ma da controllare: qualcosa ha alterato documenti dell'archivio (vedi
    /// `replaced_files`). Nelle Impostazioni è un avviso, non un errore.
    pub fn needs_attention(&self) -> bool {
        self.replaced_files > 0 || self.recently_replaced > 0 || self.db.needs_attention()
    }

    /// Riga di esito per il registro del backup e per le Impostazioni, senza percorsi.
    pub fn summary(&self, ms: u128) -> String {
        if self.replaced_files > 0 {
            return format!(
                "ATTENZIONE: {} documenti risultano cambiati nell'archivio, cosa che non dovrebbe mai succedere \
                 (disco danneggiato o file alterati). Le copie precedenti sono conservate nel backup, nella \
                 cartella {REPLACED_DIR}. Backup completato: {} documenti, {} byte copiati in {ms} ms",
                self.replaced_files, self.total_files, self.copied_bytes
            );
        }
        let removed = if self.removed_files > 0 { format!(", {} tolti", self.removed_files) } else { String::new() };
        let rekeyed = if self.rekeyed_files > 0 { format!(", {} ricifrati", self.rekeyed_files) } else { String::new() };
        let line = format!(
            "backup completo: {} documenti ({} nuovi{removed}{rekeyed}), {} byte copiati in {ms} ms",
            self.total_files, self.new_files, self.copied_bytes
        );
        if self.recently_replaced > 0 {
            let db = if self.db.needs_attention() { format!(". {}", self.db.describe()) } else { String::new() };
            return format!(
                "ATTENZIONE: negli ultimi {REPLACED_WARNING_DAYS} giorni {} documenti sono risultati cambiati nell'archivio, \
                 cosa che non dovrebbe mai succedere (disco danneggiato o file alterati). Le copie precedenti sono \
                 conservate nel backup, nella cartella {REPLACED_DIR}. Fatto il {line}{db}",
                self.recently_replaced
            );
        }
        if self.db.needs_attention() {
            return format!("{}. Fatto il {line}", self.db.describe());
        }
        format!("OK {line} ({})", self.db.describe())
    }
}

/// Backup completo in `<dest_root>/MedNagement-backup` (vedi il commento del modulo).
pub fn backup_full(data_dir: &Path, dest_root: &Path) -> Result<FullBackupOutcome, String> {
    if !dest_root.is_dir() {
        return Err("cartella del backup non trovata: il disco del backup è collegato?".into());
    }
    if let (Ok(r), Ok(d)) = (fs::canonicalize(dest_root), fs::canonicalize(data_dir))
        && r.starts_with(&d)
    {
        return Err("la cartella del backup non può stare dentro la cartella dei dati".into());
    }
    let dest = dest_root.join(BACKUP_FOLDER);
    let vault_src = data_dir.join(VAULT_DIR);
    let vault_dst = dest.join(VAULT_DIR);
    // Mai sovrascrivere la copia di un ALTRO archivio: succederebbe con un archivio creato da
    // capo (dopo un guasto o una reinstallazione) proprio quando quella copia serve. Le chiavi
    // del vecchio archivio andrebbero perse e il suo storico diventerebbe illeggibile.
    if let (Some(src), Some(dst)) = (read_archive_id(&vault_src), read_archive_id(&vault_dst))
        && src != dst
    {
        return Err("la cartella del backup contiene la copia di un ALTRO archivio, che non è stata toccata: \
                    per rimetterla in uso scegli \"Ripristina da una copia\" nella schermata della password, \
                    altrimenti scegli un'altra cartella per il backup"
            .into());
    }
    fs::create_dir_all(&vault_dst).map_err(|e| format!("cartella del backup non scrivibile: {e}"))?;

    // 1. e 2. database, checkpoint, chiavi avvolte e identificativo. Un cambio della chiave principale
    // sostituisce database e chiavi insieme: se capita mentre si copia, si ricomincia, perché un
    // database con le chiavi di prima non si aprirebbe.
    let mut copied = None;
    for _ in 0..3 {
        wait_key_switch(data_dir, KEY_SWITCH_WAIT)?;
        let before = fs::read(vault_src.join("vault.meta")).ok();
        let c = copy_db_and_keys(data_dir, &dest)?;
        if !key_switch_pending(data_dir) && fs::read(vault_src.join("vault.meta")).ok() == before {
            copied = Some(c);
            break;
        }
    }
    let (db, mut copied_bytes) = copied.ok_or("le chiavi dell'archivio stanno cambiando: ripeti il backup tra poco")?;

    // 2b. testi dei moduli da stampare, se sono stati personalizzati (in chiaro: non contengono
    // dati dei pazienti). Tornati a quelli di serie, la copia vecchia si toglie.
    let templates = data_dir.join(TEMPLATES_FILE);
    if templates.is_file() {
        copied_bytes += copy_atomic(&templates, &dest.join(TEMPLATES_FILE))?;
    } else {
        let _ = fs::remove_file(dest.join(TEMPLATES_FILE));
    }

    let today = &humantime_utc(SystemTime::now())[..10];
    let day = dest.join(HISTORY_DIR).join(today);

    // 3. documenti: un .enc non cambia mai (il nome è l'id), quindi si copiano solo i nuovi.
    // Uno già nel backup ma diverso nell'archivio non si sovrascrive alla cieca: la copia del
    // backup è con ogni probabilità quella buona e va conservata (vedi `sync_enc`).
    let replaced = dest.join(REPLACED_DIR).join(today);
    let (mut new_files, mut total_files, mut removed_files, mut replaced_files) = (0u32, 0u32, 0u32, 0u32);
    let mut present = std::collections::HashSet::new();
    let mut rekeyed = RekeyedFiles::load(&vault_src, &vault_dst);
    for (name, src) in enc_files(&vault_src)? {
        present.insert(name.clone());
        total_files += 1;
        copied_bytes += rekeyed.sync(&name.to_string_lossy(), &src, &vault_dst.join(&name))?;
        let s = sync_enc(&src, &vault_dst.join(&name), &replaced)?;
        copied_bytes += s.bytes;
        new_files += u32::from(s.copied && !s.replaced);
        replaced_files += u32::from(s.replaced);
    }

    // 3b. quarantena: `.enc` senza riga nel database, a volte gli unici originali (dopo il
    // ripristino di un database più vecchio). Si copiano con le stesse regole e non si tolgono
    // mai dal backup: niente rotazione, a differenza di `eliminati`.
    let quarantine_src = vault_src.join(QUARANTINE_DIR);
    let quarantine_dst = vault_dst.join(QUARANTINE_DIR);
    let mut quarantine_files = 0u32;
    if quarantine_src.is_dir() {
        let files = enc_files(&quarantine_src)?;
        if !files.is_empty() {
            fs::create_dir_all(&quarantine_dst).map_err(|e| format!("cartella del backup non scrivibile: {e}"))?;
        }
        for (name, src) in files {
            copied_bytes += rekeyed.sync(&format!("{QUARANTINE_DIR}/{}", name.to_string_lossy()), &src, &quarantine_dst.join(&name))?;
            let s = sync_enc(&src, &quarantine_dst.join(&name), &replaced.join(QUARANTINE_DIR))?;
            copied_bytes += s.bytes;
            replaced_files += u32::from(s.replaced);
        }
    }
    let rekeyed_files = rekeyed.finish(&vault_dst)?;
    let recently_replaced = recently_replaced(&dest.join(REPLACED_DIR), SystemTime::now());
    if let Ok(rd) = fs::read_dir(&quarantine_dst) {
        for e in rd.flatten() {
            let n = e.file_name();
            if n.to_str().is_some_and(|n| n.ends_with(".tmp")) {
                let _ = fs::remove_file(e.path());
            } else if n.to_str().is_some_and(|n| n.ends_with(".enc")) {
                quarantine_files += 1;
            }
        }
    }
    // documenti non più nell'archivio (eliminati definitivamente, in quarantena): non restano
    // nel backup per sempre, vanno nello storico di oggi e spariscono con lui. Intanto un
    // database dello storico che li cita li ritrova lì. Via anche i resti di copie interrotte.
    //
    // Con l'app aperta il database del backup è il suo snapshot, che può essere di poco più
    // vecchio dell'elenco dei file appena letto: un documento eliminato definitivamente nel
    // frattempo è ancora citato dal database. Allora si toglie solo se mancava già al backup
    // precedente (elenco in `PENDING_REMOVAL_FILE`): un giro di ritardo, mai un database del
    // backup che cita un file non più nel backup, e niente accumulo se l'app è sempre aperta.
    let deferring = db.source == BackupSource::AppSnapshot;
    let pending_path = dest.join(PENDING_REMOVAL_FILE);
    let pending_before: std::collections::HashSet<String> = if deferring {
        fs::read_to_string(&pending_path).unwrap_or_default().lines().map(str::to_string).collect()
    } else {
        Default::default()
    };
    let mut pending_now: Vec<String> = Vec::new();
    if let Ok(rd) = fs::read_dir(&vault_dst) {
        for e in rd.flatten() {
            let name = e.file_name();
            let Some(n) = name.to_str() else { continue };
            if !e.file_type().is_ok_and(|t| t.is_file()) {
                continue;
            }
            if n.ends_with(".tmp") {
                let _ = fs::remove_file(e.path());
            } else if n.ends_with(".enc") && !present.contains(&name) {
                if deferring && !pending_before.contains(n) {
                    pending_now.push(n.to_string());
                    continue;
                }
                let removed = day.join(REMOVED_DIR);
                fs::create_dir_all(&removed).map_err(|e| format!("storico del backup non scrivibile: {e}"))?;
                if fs::rename(e.path(), removed.join(&name)).is_ok() {
                    removed_files += 1;
                }
            }
        }
    }
    let pending_files = pending_now.len() as u32;
    if pending_now.is_empty() {
        let _ = fs::remove_file(&pending_path);
    } else {
        pending_now.sort();
        write_atomic(&pending_path, (pending_now.join("\n") + "\n").as_bytes())?;
    }

    // 4. storico: la copia del database di oggi, tenendo le ultime HISTORY_KEEP
    fs::create_dir_all(&day).map_err(|e| format!("storico del backup non scrivibile: {e}"))?;
    copy_atomic(&dest.join(DB_FILE), &day.join(DB_FILE))?;
    copy_atomic(&dest.join(CHECKPOINT_FILE), &day.join(CHECKPOINT_FILE))?;
    prune_history(&dest.join(HISTORY_DIR));

    let _ = write_atomic(&dest.join(BACKUP_README), BACKUP_README_TEXT.as_bytes());
    Ok(FullBackupOutcome { db, new_files, total_files, removed_files, replaced_files, recently_replaced, quarantine_files, pending_files, rekeyed_files, copied_bytes })
}

const KEY_SWITCH_WAIT: Duration = Duration::from_secs(15);

fn key_switch_pending(data_dir: &Path) -> bool {
    data_dir.join(KEY_SWITCH_DIR).join(KEY_SWITCH_READY).exists()
}

/// Lo scambio dura un attimo; se non finisce è stato interrotto da un blackout, e lo completa l'app.
fn wait_key_switch(data_dir: &Path, wait: Duration) -> Result<(), String> {
    let deadline = Instant::now() + wait;
    while key_switch_pending(data_dir) {
        if Instant::now() >= deadline {
            return Err("il cambio della chiave dell'archivio è rimasto a metà: apri MedNagement, poi ripeti il backup".into());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Ok(())
}

/// Passi 1 e 2 di `backup_full`, con i byte copiati.
fn copy_db_and_keys(data_dir: &Path, dest: &Path) -> Result<(BackupOutcome, u64), String> {
    let (vault_src, vault_dst) = (data_dir.join(VAULT_DIR), dest.join(VAULT_DIR));
    // database e checkpoint, coerenti tra loro (come --backup-db)
    let db = backup_db(data_dir, dest)?;
    let mut bytes = db.bytes;
    // il checkpoint sta anche dove l'app lo cerca dopo un ripristino
    copy_atomic(&dest.join(CHECKPOINT_FILE), &vault_dst.join(CHECKPOINT_FILE))?;
    // chiavi avvolte (cambiano con la password o la chiave di recupero) e identificativo
    for name in ["vault.meta", "vault.recovery", ARCHIVE_ID_FILE] {
        let src = vault_src.join(name);
        if src.is_file() {
            bytes += copy_atomic(&src, &vault_dst.join(name))?;
        }
    }
    Ok((db, bytes))
}

/// Documenti che il programma ha ricifrato (`REKEY_LIST`): stessa lunghezza, contenuto cifrato nuovo.
/// Sono l'unico caso in cui la copia nel backup si sostituisce senza metterla da parte: resterebbe
/// leggibile con la chiave che si è voluto cambiare.
struct RekeyedFiles {
    listed: std::collections::HashMap<String, std::collections::HashSet<String>>,
    /// Già copiati da un backup precedente: righe e, da sole, i nomi.
    copied: std::collections::HashSet<String>,
    copied_names: std::collections::HashSet<String>,
    now: Vec<String>,
    files: u32,
}

impl RekeyedFiles {
    fn load(vault_src: &Path, vault_dst: &Path) -> Self {
        let mut listed: std::collections::HashMap<String, std::collections::HashSet<String>> = Default::default();
        for l in fs::read_to_string(vault_src.join(REKEY_LIST)).unwrap_or_default().lines() {
            if let Some((name, header)) = l.rsplit_once(' ') {
                listed.entry(name.to_string()).or_default().insert(header.to_string());
            }
        }
        let copied: std::collections::HashSet<String> =
            fs::read_to_string(vault_dst.join(REKEY_LIST)).unwrap_or_default().lines().map(str::to_string).collect();
        let copied_names = copied.iter().filter_map(|l| Some(l.rsplit_once(' ')?.0.to_string())).collect();
        RekeyedFiles { listed, copied, copied_names, now: Vec::new(), files: 0 }
    }

    /// Byte copiati, se la copia nel backup era ancora quella con la chiave di prima.
    fn sync(&mut self, name: &str, src: &Path, dst: &Path) -> Result<u64, String> {
        let same_len = || fs::metadata(src).ok().map(|m| m.len()) == fs::metadata(dst).ok().map(|m| m.len());
        let Some(headers) = self.listed.get(name) else {
            // qui no, ma nel backup sì: l'archivio è tornato a una copia di prima del cambio di chiave,
            // e il suo database non aprirebbe i documenti ricifrati che ci sono nel backup
            if self.copied_names.contains(name) && same_len() && header_hex(src) != header_hex(dst) {
                self.files += 1;
                return copy_atomic(src, dst);
            }
            return Ok(0);
        };
        if let Some(line) = headers.iter().map(|h| format!("{name} {h}")).find(|l| self.copied.contains(l)) {
            self.now.push(line);
            return Ok(0);
        }
        // non nell'elenco: alterato dopo, o non ancora sostituito. Lo giudica `sync_enc`
        let Some(header) = header_hex(src).filter(|h| headers.contains(h)) else { return Ok(0) };
        let same_len = same_len();
        let mut bytes = 0;
        if same_len && header_hex(dst).as_ref() != Some(&header) {
            bytes = copy_atomic(src, dst)?;
            self.files += 1;
        }
        if same_len || !dst.exists() {
            self.now.push(format!("{name} {header}"));
        }
        Ok(bytes)
    }

    fn finish(mut self, vault_dst: &Path) -> Result<u32, String> {
        if self.now.is_empty() {
            let _ = fs::remove_file(vault_dst.join(REKEY_LIST));
        } else {
            self.now.sort();
            write_atomic(&vault_dst.join(REKEY_LIST), (self.now.join("\n") + "\n").as_bytes())?;
        }
        Ok(self.files)
    }
}

fn header_hex(path: &Path) -> Option<String> {
    let mut h = [0u8; crate::crypto::FH_LEN];
    std::io::Read::read_exact(&mut File::open(path).ok()?, &mut h).ok()?;
    Some(crate::crypto::hex(&h))
}

/// File `.enc` (file normali, non cartelle) direttamente in `dir`: nome e percorso.
fn enc_files(dir: &Path) -> Result<Vec<(std::ffi::OsString, PathBuf)>, String> {
    let rd = fs::read_dir(dir).map_err(|e| format!("cartella dei documenti non leggibile: {e}"))?;
    let mut out = Vec::new();
    for e in rd {
        let e = e.map_err(|e| format!("cartella dei documenti non leggibile: {e}"))?;
        let name = e.file_name();
        if name.to_str().is_some_and(|n| n.ends_with(".enc")) && e.file_type().is_ok_and(|t| t.is_file()) {
            out.push((name, e.path()));
        }
    }
    Ok(out)
}

struct EncSync {
    copied: bool,
    /// Nel backup c'era già una versione diversa, messa da parte prima di copiare.
    replaced: bool,
    bytes: u64,
}

/// Porta `src` in `dst` senza mai perdere una copia già nel backup. Un `.enc` non cambia mai
/// (il nome è l'id del documento): stessa lunghezza → niente da fare (confrontare il contenuto
/// vorrebbe dire rileggere ogni notte tutti i documenti dal disco esterno); lunghezza diversa →
/// la copia del backup va in `replaced_dir` (con un suffisso se il nome c'è già) e poi si copia
/// la nuova, così il backup resta lo specchio dell'archivio ma la versione buona non si perde.
fn sync_enc(src: &Path, dst: &Path, replaced_dir: &Path) -> Result<EncSync, String> {
    let src_len = fs::metadata(src).map_err(|e| format!("documento non leggibile: {e}"))?.len();
    let dst_len = match fs::metadata(dst) {
        Ok(m) => Some(m.len()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("copia nel backup non leggibile: {e}")),
    };
    if dst_len == Some(src_len) {
        return Ok(EncSync { copied: false, replaced: false, bytes: 0 });
    }
    let replaced = dst_len.is_some();
    if replaced {
        fs::create_dir_all(replaced_dir).map_err(|e| format!("cartella {REPLACED_DIR} del backup non scrivibile: {e}"))?;
        let name = dst.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let mut target = replaced_dir.join(&name);
        let mut n = 2;
        while target.exists() {
            target = replaced_dir.join(format!("{name}.{n}"));
            n += 1;
        }
        // stesso volume: rename atomico. Se non riesce non si tocca nulla e il backup si ferma.
        fs::rename(dst, &target).map_err(|e| format!("copia precedente di un documento non conservata: {e}"))?;
    }
    let bytes = copy_atomic(src, dst)?;
    Ok(EncSync { copied: true, replaced, bytes })
}

/// Documenti diversi (non copie: lo stesso può essere cambiato più volte) messi da parte in
/// `sostituiti/<giorno>/`, quarantena compresa, negli ultimi `REPLACED_WARNING_DAYS` giorni.
fn recently_replaced(replaced: &Path, now: SystemTime) -> u32 {
    let since = now.checked_sub(Duration::from_secs(REPLACED_WARNING_DAYS * 86_400)).unwrap_or(SystemTime::UNIX_EPOCH);
    let since = &humantime_utc(since)[..10];
    let mut docs = std::collections::HashSet::new();
    for day in fs::read_dir(replaced).into_iter().flatten().flatten() {
        if !day.file_name().to_str().is_some_and(|n| is_day_name(n) && n >= since) {
            continue;
        }
        for dir in [day.path(), day.path().join(QUARANTINE_DIR)] {
            for e in fs::read_dir(dir).into_iter().flatten().flatten() {
                // `<id>.enc`, o `<id>.enc.2` se cambiato più volte lo stesso giorno
                if let Some((id, _)) = e.file_name().to_str().and_then(|n| n.split_once(".enc")) {
                    docs.insert(id.to_string());
                }
            }
        }
    }
    docs.len() as u32
}

/// Tiene solo le ultime `HISTORY_KEEP` cartelle giornaliere (nomi `AAAA-MM-GG`).
fn prune_history(history: &Path) {
    let Ok(rd) = fs::read_dir(history) else { return };
    let mut days: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.file_name().and_then(|n| n.to_str()).is_some_and(is_day_name))
        .collect();
    days.sort();
    while days.len() > HISTORY_KEEP {
        let old = days.remove(0);
        let _ = fs::remove_dir_all(old);
    }
}

fn is_day_name(n: &str) -> bool {
    n.len() == 10 && n.chars().enumerate().all(|(i, c)| if i == 4 || i == 7 { c == '-' } else { c.is_ascii_digit() })
}

fn log_line(staging: &Path, line: &str) {
    let ts = humantime_utc(SystemTime::now());
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(staging.join(LOG_FILE)) {
        let _ = writeln!(f, "{ts} {line}");
    }
    // in release l'eseguibile non ha console: il log è l'unica traccia per lo scheduler
    eprintln!("{line}");
}

/// `AAAA-MM-GG_HH-MM-SS` (UTC) per nomi di file e cartelle.
pub(crate) fn utc_stamp(secs: u64) -> String {
    humantime_utc(SystemTime::UNIX_EPOCH + Duration::from_secs(secs)).trim_end_matches('Z').replace('T', "_").replace(':', "-")
}

/// `YYYY-MM-DDTHH:MM:SSZ` senza dipendenze esterne.
fn humantime_utc(t: SystemTime) -> String {
    let secs = t.duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // algoritmo di Howard Hinnant (civil_from_days)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// Riconosce `--backup <cartella>` (backup completo, quello dell'attività pianificata) e
/// `--backup-db <staging>` (solo database), entrambi con `[--data-dir <cartella>]`. `None`:
/// nessun comando, si avvia l'app. `Some(codice)`: comando eseguito, il processo deve
/// terminare con quel codice.
pub fn cli_main(args: &[String]) -> Option<i32> {
    if let Some(pos) = args.iter().position(|a| a == "--backup") {
        return Some(cli_backup_full(args, pos));
    }
    let pos = args.iter().position(|a| a == "--backup-db")?;
    let usage = "uso: mednagement --backup-db <cartella_staging> [--data-dir <cartella_dati>]";
    let Some(staging) = args.get(pos + 1).filter(|s| !s.starts_with("--")) else {
        eprintln!("{usage}");
        return Some(exit::USAGE);
    };
    let staging = PathBuf::from(staging);
    let data_dir = match args.iter().position(|a| a == "--data-dir") {
        Some(i) => match args.get(i + 1) {
            Some(d) => PathBuf::from(d),
            None => {
                eprintln!("{usage}");
                return Some(exit::USAGE);
            }
        },
        None => match default_data_dir() {
            Some(d) => d,
            None => {
                eprintln!("cartella dati non determinabile: usa --data-dir");
                return Some(exit::USAGE);
            }
        },
    };
    if fs::create_dir_all(&staging).is_err() {
        eprintln!("cartella di staging non accessibile");
        return Some(exit::FAILED);
    }
    let started = std::time::Instant::now();
    let result = backup_db(&data_dir, &staging);
    let ms = started.elapsed().as_millis();
    match result {
        Ok(o) => {
            let line = if o.needs_attention() {
                format!("{}. Copiati {} byte in {ms} ms", o.describe(), o.bytes)
            } else {
                format!("OK {} byte ({}) in {ms} ms", o.bytes, o.describe())
            };
            log_line(&staging, &line);
            record_last_backup(&data_dir, true, o.needs_attention(), &line);
            Some(exit::OK)
        }
        Err(e) => {
            let line = format!("ERRORE {e} (dopo {ms} ms)");
            log_line(&staging, &line);
            record_last_backup(&data_dir, false, false, &line);
            Some(exit::FAILED)
        }
    }
}

/// `--data-dir` se indicata, altrimenti quella di serie dell'app.
fn cli_data_dir(args: &[String], usage: &str) -> Result<PathBuf, i32> {
    match args.iter().position(|a| a == "--data-dir") {
        Some(i) => args.get(i + 1).map(PathBuf::from).ok_or_else(|| {
            eprintln!("{usage}");
            exit::USAGE
        }),
        None => default_data_dir().ok_or_else(|| {
            eprintln!("cartella dati non determinabile: usa --data-dir");
            exit::USAGE
        }),
    }
}

fn cli_backup_full(args: &[String], pos: usize) -> i32 {
    let usage = "uso: mednagement --backup <cartella_del_backup> [--data-dir <cartella_dati>]";
    let Some(dest) = args.get(pos + 1).filter(|s| !s.starts_with("--")) else {
        eprintln!("{usage}");
        return exit::USAGE;
    };
    let data_dir = match cli_data_dir(args, usage) {
        Ok(d) => d,
        Err(code) => return code,
    };
    let dest = PathBuf::from(dest);
    let started = Instant::now();
    let result = backup_full(&data_dir, &dest);
    let ms = started.elapsed().as_millis();
    let (ok, warning, line) = match &result {
        // con documenti cambiati il backup è fatto (codice OK) ma l'esito è un avviso
        Ok(o) => (true, o.needs_attention(), o.summary(ms)),
        Err(e) => (false, false, format!("ERRORE {e} (dopo {ms} ms)")),
    };
    // il registro sta nel backup se il disco c'è; l'esito sempre nella cartella dei dati
    let log_dir = dest.join(BACKUP_FOLDER);
    if log_dir.is_dir() {
        log_line(&log_dir, &line);
    } else {
        eprintln!("{line}");
    }
    record_last_backup(&data_dir, ok, warning, &line);
    if ok { exit::OK } else { exit::FAILED }
}

#[cfg(test)]
mod tests;
