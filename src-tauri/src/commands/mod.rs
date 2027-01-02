//! Livello applicativo tra l'interfaccia (Tauri/React) e i moduli `db`, `crypto`, `storage`.
//!
//! Tutta la logica sta qui ed è indipendente da Tauri, quindi si prova con `cargo test`.
//! `tauri_api.rs` contiene solo gli involucri `#[tauri::command]`.
//!
//!
//! # Sessione e blocco
//! - Finché l'archivio è bloccato NON esiste nessuna connessione al database.
//! - Dopo lo sblocco c'è una sola `Session` (connessione SQLCipher + copia delle chiavi,
//!   azzerate alla drop). `lock()`, il blocco per inattività e un comando che trova la
//!   sessione scaduta la eliminano: la connessione si chiude e la cache decifrata sparisce.
//! - Ogni comando autenticato passa da `auth()`: verifica la scadenza e rinvia il timer.
//! - Le operazioni veloci (ricerca, schede, cestino) usano la connessione di sessione sotto
//!   `Mutex`. Le operazioni pesanti (upload, viewer, export, manutenzione, snapshot) aprono
//!   una connessione propria (WAL consente più connessioni), così una scansione 3D da
//!   centinaia di MB non blocca la ricerca. L'audit resta una catena unica: ogni scrittura
//!   è una transazione IMMEDIATE.
//!
//! # Backup: il DB viene copiato dall'app, non dallo scheduler
//! Una copia cifrata del DB richiede la chiave, e la chiave nasce dalla password: uno
//! scheduler non presidiato (di notte) non può ottenerla. Quindi l'app, mentre è sbloccata,
//! scrive uno snapshot consistente e cifrato in `snapshot_dir` (alla chiusura della sessione
//! e periodicamente). Il backup interno dell'app (`backup::backup_full`, dall'attività
//! pianificata di Windows o da "Esegui adesso", vedi `backup_config`) copia quella cartella e
//! `vault/` (con `vault.meta`) nella cartella scelta in Impostazioni.
//! Limite: se l'app resta chiusa per giorni, lo snapshot è quello dell'ultima chiusura.
//!
//! Ripristino: `snapshot_dir/gestionale.db` → percorso del DB, `snapshot_dir/audit.checkpoint`
//! → `vault/audit.checkpoint`, e la cartella `vault/` (con `vault.meta` e i `.enc`) dal backup.
//! Il checkpoint va preso dalla cartella dello snapshot, non da `vault/`: quello di `vault/`
//! può essere più recente dello snapshot e farebbe sembrare il log troncato.

pub mod tauri_api;

use crate::crypto::{CryptoError, KdfParams, KeyStore, Keys};
use crate::db::{AuditCheckpoint, Db, DbError, DocumentRecord, AnamnesisFields, NoteFields, PatientFields, PurgeScope};
use crate::storage::{SealedRecovery, Storage, StorageError, UploadRequest};
use serde::Serialize;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

mod error;
mod dto;
mod util;
mod throttle;
mod patients;
mod documents;
mod audit;
mod import;
mod preferences;
mod system;
mod uninstall;
mod backup_config;
mod restore;
mod key_rotation;
mod dental;
mod trash_settings;
mod support;
mod phone;
pub(crate) mod ts_types;

pub use dto::*;
pub use error::*;
pub use preferences::*;
pub use system::*;
pub use uninstall::*;
pub use backup_config::*;
pub use restore::*;
pub use key_rotation::*;
pub use dental::*;
pub use trash_settings::*;
pub use support::*;
pub use phone::*;
use throttle::*;
use util::*;
use key_rotation::{PendingRotation, RekeyLive};
use system::free_space;

pub const ACTOR: &str = "admin";
pub const MAX_VIEWER_BYTES: usize = 50 * 1024 * 1024;
pub const MAX_SEARCH_RESULTS: u32 = 100;
pub const MAX_QUERY_CHARS: usize = 200;
/// Pazienti per pagina nell'elenco della pagina iniziale.
pub const MAX_LIST_PAGE: u32 = 200;
pub const MAX_UPLOAD_FILE_BYTES: u64 = 4 * 1024 * 1024 * 1024;
pub const MAX_FILES_PER_UPLOAD: usize = 5000;
/// Tetto complessivo di un singolo import (somma delle dimensioni).
pub const MAX_UPLOAD_BATCH_BYTES: u64 = 20 * 1024 * 1024 * 1024;
const MAX_DIR_DEPTH: usize = 10;
const MAX_NAME_CHARS: usize = 100;
const ORPHAN_MIN_AGE: Duration = Duration::from_secs(300);
const THROTTLE_FREE_ATTEMPTS: u32 = 5;
const THROTTLE_BASE_SECS: u64 = 30;
const THROTTLE_MAX_SECS: u64 = 300;
/// VIEW_PATIENT al massimo una volta in questo intervallo per paziente e sessione: riaprire
/// o ricaricare la stessa scheda non riempie il registro.
const VIEW_AUDIT_INTERVAL: Duration = Duration::from_secs(5 * 60);
/// Ogni quanto lo sblocco rifà il controllo completo della catena del registro; nel mezzo
/// controlla solo le righe nuove dopo il checkpoint (vedi `audit_verify`).
const AUDIT_FULL_CHECK_EVERY: Duration = Duration::from_secs(7 * 24 * 3600);

// ───────── Stato applicativo ─────────

struct Session {
    db: Db,
    keys: Keys,
    /// Ultimo VIEW_PATIENT registrato per paziente (si azzera al blocco).
    views: HashMap<String, Instant>,
    /// Elenchi già annotati con VIEW_LIST in questa sessione.
    lists: std::collections::HashSet<&'static str>,
}

/// Anticipo dell'avviso prima del blocco per inattività.
const IDLE_WARNING: Duration = Duration::from_secs(60);

pub struct AppCore {
    vault_dir: PathBuf,
    db_path: PathBuf,
    snapshot_dir: Option<PathBuf>,
    storage: Storage,
    keystore: KeyStore,
    session: Mutex<Option<Session>>,
    throttle: Mutex<Throttle>,
    /// Operazioni pesanti in corso (ognuna con chiavi e connessione proprie).
    ops: Mutex<usize>,
    ops_done: Condvar,
    /// Database e chiavi stanno cambiando (`confirm_key_rotation`): `begin_op` aspetta.
    switching: AtomicBool,
    /// Numero della sessione: cambia a ogni sblocco. Un'operazione pesante lo legge all'inizio
    /// e non consegna risultati se nel frattempo la sessione è stata chiusa (o sostituita).
    epoch: AtomicU64,
    /// Una sola manutenzione alla volta (quella automatica allo sblocco e `run_maintenance`).
    maintenance_lock: Mutex<()>,
    /// Una sola operazione alla volta tra quelle che verificano la password (o la chiave di
    /// recupero) o che scrivono `vault.meta` / `vault.recovery`: creazione, sblocco, recupero,
    /// cambio password, nuova chiave di recupero, conferme con password, verifica e ripristino
    /// di una copia. Così il limite ai tentativi non si aggira con richieste in parallelo (il
    /// controllo, Argon2 e il conteggio dell'errore diventano un passo unico), due sblocchi non
    /// si sostituiscono la sessione e i file delle chiavi non si scrivono in due alla volta.
    /// Il blocco (`lock`, inattività, Win+L) NON passa di qui: non deve mai aspettare.
    /// Ordine dei lock: questo prima di quello della sessione, mai il contrario.
    auth_serial: Mutex<()>,
    /// Chiave di recupero mostrata e non ancora confermata. Non esce dalla memoria e vale solo per
    /// la sua sessione: il blocco la scarta, e resta valida quella su disco.
    pending_recovery: Mutex<Option<PendingRecovery>>,
    /// Nuova chiave principale preparata e non ancora confermata, con le stesse regole.
    pending_rotation: Mutex<Option<PendingRotation>>,
    /// Ricifratura dei documenti: una alla volta, numero del giro (la pausa lo cambia) e avanzamento.
    rekey_lock: Mutex<()>,
    rekey_run: AtomicU64,
    rekey_live: Mutex<RekeyLive>,
    kdf: KdfParams,
    viewer_limit: usize,
    view_audit_interval: Duration,
    /// Esito dell'ultima verifica della catena dell'audit (sblocco o "Verifica ora").
    audit_check: Mutex<Option<AuditStatusDto>>,
    /// Blocco automatico in vigore (vedi `preferences`): minuti di inattività, `0` = mai.
    idle_minutes: AtomicU32,
    /// `with_saved_preferences`: archivio in uso, non una copia aperta per controllo.
    adopt_lock_preferences: bool,
    /// Copia aperta solo per controllarla: lo sblocco non va nel suo registro.
    probe: bool,
    /// Preferenza `lock_on_session_events`, letta dal watcher di Win+L e sospensione.
    lock_on_session: AtomicBool,
    /// "Collega telefono": il collegamento si chiude con la sessione (`close_session`).
    phone: crate::phone::PhoneBridge,
    /// Solo nei test: indirizzo su cui aprire il collegamento invece di quello della rete.
    phone_ip: Option<std::net::Ipv4Addr>,
}

struct PendingRecovery {
    sealed: SealedRecovery,
    /// Sessione (`AppCore::epoch`) in cui è stata mostrata.
    epoch: u64,
    /// Chiesta dalle Impostazioni, non alla creazione dell'archivio.
    renewal: bool,
}

struct OpGuard<'a>(&'a AppCore);

impl Drop for OpGuard<'_> {
    fn drop(&mut self) {
        let mut n = self.0.ops.lock().unwrap_or_else(|e| e.into_inner());
        *n -= 1;
        self.0.ops_done.notify_all();
    }
}

impl AppCore {
    pub fn new(vault_dir: &Path, db_path: &Path, idle_timeout: Duration) -> Res<AppCore> {
        let storage = Storage::open(vault_dir)?; // crea le cartelle e svuota vault/tmp
        Ok(AppCore {
            vault_dir: vault_dir.to_path_buf(),
            db_path: db_path.to_path_buf(),
            snapshot_dir: None,
            storage,
            keystore: KeyStore::new(idle_timeout),
            session: Mutex::new(None),
            throttle: Mutex::new(Throttle::load(vault_dir.join(THROTTLE_FILE))),
            ops: Mutex::new(0),
            ops_done: Condvar::new(),
            switching: AtomicBool::new(false),
            epoch: AtomicU64::new(0),
            maintenance_lock: Mutex::new(()),
            auth_serial: Mutex::new(()),
            pending_recovery: Mutex::new(None),
            pending_rotation: Mutex::new(None),
            rekey_lock: Mutex::new(()),
            rekey_run: AtomicU64::new(0),
            rekey_live: Mutex::new(RekeyLive::default()),
            kdf: KdfParams::DEFAULT,
            viewer_limit: MAX_VIEWER_BYTES,
            view_audit_interval: VIEW_AUDIT_INTERVAL,
            audit_check: Mutex::new(None),
            idle_minutes: AtomicU32::new(DEFAULT_IDLE_MINUTES),
            adopt_lock_preferences: false,
            probe: false,
            lock_on_session: AtomicBool::new(true),
            phone: crate::phone::PhoneBridge::default(),
            phone_ip: None,
        })
    }

    /// Cartella dove l'app scrive lo snapshot cifrato del DB (da includere nel backup).
    pub fn with_snapshot_dir(mut self, dir: &Path) -> Self {
        self.snapshot_dir = Some(dir.to_path_buf());
        self
    }
    #[cfg(test)]
    pub fn with_kdf_params(mut self, p: KdfParams) -> Self {
        self.kdf = p;
        self
    }
    #[cfg(test)]
    pub fn with_phone_ip(mut self, ip: std::net::Ipv4Addr) -> Self {
        self.phone_ip = Some(ip);
        self
    }
    #[cfg(test)]
    pub fn with_viewer_limit(mut self, bytes: usize) -> Self {
        self.viewer_limit = bytes;
        self
    }
    #[cfg(test)]
    pub fn with_view_audit_interval(mut self, d: Duration) -> Self {
        self.view_audit_interval = d;
        self
    }

    fn lock_session(&self) -> MutexGuard<'_, Option<Session>> {
        self.session.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn lock_throttle(&self) -> MutexGuard<'_, Throttle> {
        self.throttle.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// Vedi `auth_serial`. Da tenere per tutta l'operazione, prima del controllo dei tentativi.
    fn serialize_auth(&self) -> MutexGuard<'_, ()> {
        self.auth_serial.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn meta_path(&self) -> PathBuf {
        self.vault_dir.join("vault.meta")
    }
    fn checkpoint_path(&self) -> PathBuf {
        self.vault_dir.join(crate::backup::CHECKPOINT_FILE)
    }

    // ───── ciclo di vita ─────

    pub fn status(&self) -> Status {
        let unlocked = self.keystore.is_unlocked();
        if !unlocked {
            // scaduta: la connessione non deve restare aperta
            self.close_session_logged("status");
        }
        Status { initialized: self.meta_path().exists(), unlocked, has_recovery: self.storage.has_recovery() }
    }

    /// Primo avvio: crea `vault.meta` e il database. Se qualcosa fallisce, `vault.meta` viene
    /// rimosso (è sicuro: `create_vault` rifiuta se esistono già `.enc`). La chiave di recupero
    /// torna una volta sola, in `UnlockInfo::recovery_key`: va stampata o trascritta subito, e
    /// vale dopo `confirm_recovery_key`.
    pub fn setup_vault(&self, password: &str) -> Res<UnlockInfo> {
        let _serial = self.serialize_auth();
        if self.meta_path().exists() {
            return Err(CommandError::new(ErrorCode::AlreadyInitialized, "L'archivio è già stato creato."));
        }
        let keys = self.storage.create_vault_with_params(password, self.kdf)?;
        let undo = || {
            let _ = fs::remove_file(self.meta_path());
        };
        let (recovery, sealed) = match self.storage.prepare_recovery(password) {
            Ok(k) => k,
            Err(e) => {
                undo();
                return Err(e.into());
            }
        };
        let db = match Db::create(&self.db_path, &keys, ACTOR) {
            Ok(d) => d,
            Err(e) => {
                undo();
                return Err(e.into());
            }
        };
        // checkpoint subito: da qui in poi un checkpoint mancante è un'anomalia
        let cp = self.write_checkpoint(&db);
        self.start_session(keys, db);
        self.hold_recovery(sealed, self.epoch.load(Ordering::SeqCst), false);
        let mut info = match cp {
            Ok(()) => UnlockInfo::ok(),
            Err(e) => UnlockInfo::warn(e.message, None),
        };
        info.recovery_key = Some(recovery.formatted().to_string());
        Ok(info)
    }

    /// Password dimenticata: con la chiave di recupero imposta una nuova password e apre la
    /// sessione. Solo ad archivio bloccato; i tentativi errati contano come quelli della
    /// password. La master key non cambia: DB e documenti restano come sono.
    pub fn recover_vault(&self, recovery_key: &str, new_password: &str) -> Res<UnlockInfo> {
        let _serial = self.serialize_auth();
        if self.keystore.is_unlocked() {
            return Err(CommandError::new(ErrorCode::InvalidState, "L'archivio è già aperto: cambia la password dalle Impostazioni."));
        }
        self.close_session_logged("sessione scaduta"); // se il thread di fondo non è ancora passato
        self.lock_throttle().check()?;
        self.complete_key_switch()?;
        let key = crate::crypto::RecoveryKey::parse(recovery_key)?; // errori di battitura: non contano come tentativi
        // la password cambia solo dopo che il database si è aperto con le chiavi ritrovate
        let opened = self.storage.recover_checked(&key, new_password, self.kdf, |keys| {
            Db::open(&self.db_path, keys, ACTOR).map_err(StorageError::Db)
        });
        let (keys, db) = match opened {
            Ok(r) => r,
            Err(StorageError::Crypto(CryptoError::WrongPasswordOrCorrupted)) => {
                self.password_failed();
                return Err(CommandError::new(ErrorCode::WrongPassword, "Chiave di recupero errata."));
            }
            Err(e) => return Err(e.into()),
        };
        let keys = db.complete_keys(keys)?;
        self.lock_throttle().reset();
        let info = self.audit_info(&db);
        self.start_session(keys, db);
        self.log_unlock(Some("recovery=1"));
        if let Err(e) = self.with_db(|db| db.log_audit("CHANGE_PASSWORD", None, Some("recovery=1"))) {
            tracing::warn!(code = ?e.code, "audit del recupero non scritto");
        }
        Ok(info)
    }

    /// Nuova chiave di recupero (quella stampata è persa o compromessa), restituita una volta sola.
    /// Serve la password attuale. Non cambia ancora nulla: la precedente vale finché la nuova non
    /// si conferma con `confirm_recovery_key`.
    pub fn regenerate_recovery_key(&self, password: &str) -> Res<String> {
        self.auth()?;
        let _serial = self.serialize_auth();
        self.lock_throttle().check()?;
        let epoch = self.epoch.load(Ordering::SeqCst);
        let (key, sealed) = match self.storage.prepare_recovery(password) {
            Ok(k) => k,
            Err(StorageError::Crypto(CryptoError::WrongPasswordOrCorrupted)) => {
                self.password_failed();
                return Err(CommandError::new(ErrorCode::WrongPassword, "La password non è corretta."));
            }
            Err(e) => return Err(e.into()),
        };
        self.lock_throttle().reset();
        self.hold_recovery(sealed, epoch, true);
        self.auth()?; // bloccato nel frattempo: la chiave non si mostra
        Ok(key.formatted().to_string())
    }

    fn pending_recovery(&self) -> MutexGuard<'_, Option<PendingRecovery>> {
        self.pending_recovery.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn hold_recovery(&self, sealed: SealedRecovery, epoch: u64, renewal: bool) {
        *self.pending_recovery() = Some(PendingRecovery { sealed, epoch, renewal });
    }

    /// Chi ha davanti la chiave dice di averla al sicuro: da adesso vale lei e non più la
    /// precedente. Se la scrittura fallisce resta tutto com'era e si può riprovare.
    pub fn confirm_recovery_key(&self) -> Res<()> {
        let _op = self.begin_op(); // la chiusura dell'app aspetta la scrittura di vault.recovery
        self.auth()?;
        let _serial = self.serialize_auth();
        let mut pending = self.pending_recovery();
        let epoch = self.epoch.load(Ordering::SeqCst);
        let Some(p) = pending.as_ref().filter(|p| p.epoch == epoch) else {
            *pending = None;
            return Err(CommandError::new(ErrorCode::InvalidState, "Nessuna chiave di recupero da confermare: generane una nuova."));
        };
        self.storage.commit_recovery(&p.sealed)?;
        let renewal = p.renewal;
        *pending = None;
        drop(pending);
        // la chiave è già cambiata: un registro non scritto non deve farla credere non valida
        if renewal && let Err(e) = self.with_db(|db| db.log_audit("CHANGE_PASSWORD", None, Some("recovery_key_renewed=1"))) {
            tracing::warn!(code = ?e.code, "audit della nuova chiave di recupero non scritto");
        }
        Ok(())
    }

    pub fn unlock(&self, password: &str) -> Res<UnlockInfo> {
        // controllo e apertura in un passo solo: una seconda sessione aperta in parallelo
        // sostituirebbe la prima senza checkpoint né snapshot
        let _serial = self.serialize_auth();
        if self.keystore.is_unlocked() {
            return Err(CommandError::new(ErrorCode::InvalidState, "L'archivio è già aperto."));
        }
        self.close_session_logged("sessione scaduta"); // se il thread di fondo non è ancora passato
        self.lock_throttle().check()?;
        self.complete_key_switch()?;
        let keys = match self.storage.unlock(password) {
            Ok(k) => k,
            Err(StorageError::Crypto(CryptoError::WrongPasswordOrCorrupted)) => {
                self.password_failed();
                return Err(CryptoError::WrongPasswordOrCorrupted.into());
            }
            Err(e) => return Err(e.into()),
        };
        let db = Db::open(&self.db_path, &keys, ACTOR)?; // non crea mai il database
        let keys = db.complete_keys(keys)?;
        self.lock_throttle().reset();
        let info = self.audit_info(&db);
        self.start_session(keys, db);
        self.log_unlock(None);
        Ok(info)
    }

    /// Nel registro: prima gli errori rimasti in sospeso, poi lo sblocco. Se non si scrive
    /// l'archivio si apre lo stesso, e gli errori restano da annotare la volta dopo.
    fn log_unlock(&self, details: Option<&str>) {
        if self.probe {
            return;
        }
        let pending = self.lock_throttle().unlogged();
        if let Some((n, last)) = pending {
            match self.with_db(|db| db.log_failed_passwords(n, last)) {
                Ok(()) => self.lock_throttle().clear_unlogged(),
                Err(e) => tracing::warn!(code = ?e.code, "password errate non annotate nel registro"),
            }
        }
        if let Err(e) = self.with_db(|db| db.log_audit("UNLOCK", None, details)) {
            tracing::warn!(code = ?e.code, "sblocco non annotato nel registro");
        }
    }

    /// Password (o chiave di recupero) sbagliata: conta per l'attesa e va nel registro, subito se
    /// l'archivio è aperto, altrimenti al prossimo sblocco.
    fn password_failed(&self) {
        let logged = self.keystore.is_unlocked()
            && self.with_db(|db| db.log_audit("PASSWORD_FAILED", None, Some("attempts=1;unlocked=1"))).is_ok();
        self.lock_throttle().fail(logged);
    }

    /// Impostazione cambiata fuori dal database: si annota dopo, e se non riesce il cambio resta.
    fn log_setting(&self, details: &str) {
        if let Err(e) = self.with_db(|db| db.log_audit("UPDATE_SETTINGS", None, Some(details))) {
            tracing::warn!(code = ?e.code, "impostazione non annotata nel registro");
        }
    }

    fn start_session(&self, keys: Keys, db: Db) {
        self.write_archive_id(&keys);
        if self.adopt_lock_preferences {
            self.load_lock_preferences(&db);
        }
        *self.pending_recovery() = None; // di una sessione finita
        *self.pending_rotation() = None;
        self.epoch.fetch_add(1, Ordering::SeqCst);
        self.keystore.unlock(keys.clone());
        *self.lock_session() = Some(Session { db, keys, views: HashMap::new(), lists: Default::default() });
    }

    /// Blocco manuale. Azzera le chiavi, chiude la connessione, salva checkpoint e snapshot.
    /// Non aspetta le operazioni pesanti in corso: si fermano al prossimo controllo di
    /// `auth()` e rilasciano la loro copia delle chiavi quando terminano.
    /// `Ok(false)` se era già bloccato; `Err` se la sessione è stata chiusa ma il
    /// salvataggio di checkpoint o snapshot è fallito.
    pub fn lock(&self) -> Res<bool> {
        self.keystore.lock(); // prima le chiavi: i comandi in arrivo trovano `Locked`
        self.close_session()
    }

    /// Chiusura dell'app: blocca, poi aspetta (al massimo `wait`) che le operazioni pesanti
    /// terminino, così nessuna copia delle chiavi o connessione propria sopravvive al
    /// salvataggio finale. Lo snapshot viene scritto in ogni caso; l'errore segnala se
    /// qualcosa è rimasto in sospeso o se il salvataggio è fallito.
    pub fn shutdown(&self, wait: Duration) -> Res<()> {
        self.keystore.lock();
        let deadline = Instant::now() + wait;
        let mut pending = self.ops.lock().unwrap_or_else(|e| e.into_inner());
        while *pending > 0 {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            pending = self.ops_done.wait_timeout(pending, left).unwrap_or_else(|e| e.into_inner()).0;
        }
        let still_running = *pending;
        drop(pending);
        self.close_session()?;
        if still_running > 0 {
            return Err(CommandError::new(
                ErrorCode::Internal,
                "Chiusura con operazioni ancora in corso: lo snapshot potrebbe non includerle.",
            ));
        }
        Ok(())
    }

    /// Attività dell'utente che non passa da altri comandi (mouse, tastiera, una radiografia
    /// guardata a lungo): rinvia il blocco per inattività. Se la sessione è già scaduta
    /// restituisce `Locked`, come ogni altro comando. Il frontend la chiama al più una volta
    /// al minuto, solo quando rileva input: senza input il blocco scatta comunque.
    pub fn keep_alive(&self) -> Res<()> {
        self.auth().map(|_| ())
    }

    /// Da chiamare ogni pochi secondi da un thread. `Ok(true)` se ha appena bloccato;
    /// `Err` se ha bloccato ma il salvataggio di checkpoint o snapshot è fallito.
    pub fn expire_if_idle(&self) -> Res<bool> {
        if self.keystore.expire_if_idle() {
            self.close_session()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Secondi al blocco per inattività, solo quando ne mancano al massimo `IDLE_WARNING`: è
    /// l'avviso da mostrare. Guardare non rinvia il blocco.
    pub fn idle_warning(&self) -> Option<u64> {
        let left = self.keystore.idle_left()?;
        (left <= IDLE_WARNING).then_some(left.as_secs())
    }

    /// Elimina la sessione: la connessione e la copia delle chiavi vengono rilasciate in
    /// ogni caso, dopo aver tentato checkpoint dell'audit e snapshot. `Ok(false)` se non
    /// c'era nessuna sessione; il primo errore di salvataggio viene restituito.
    fn close_session(&self) -> Res<bool> {
        // anche senza sessione (già scaduta): il collegamento non sopravvive al blocco
        self.phone.stop(crate::phone::End::Locked);
        self.phone.forget_targets();
        // se è occupata, una conferma è già in corso e la toglie lei: il blocco non aspetta
        if let Ok(mut pending) = self.pending_recovery.try_lock() {
            *pending = None;
        }
        if let Ok(mut pending) = self.pending_rotation.try_lock() {
            *pending = None;
        }
        let Some(s) = self.lock_session().take() else {
            return Ok(false);
        };
        let checkpoint = self.write_checkpoint(&s.db);
        let snapshot = match &self.snapshot_dir {
            Some(dir) => write_snapshot(&s.db, &s.keys, dir),
            None => Ok(()),
        };
        drop(s);
        checkpoint?;
        snapshot?;
        Ok(true)
    }

    /// Per i percorsi che scoprono la scadenza dentro un altro comando: l'errore di quel
    /// comando è `Locked`, quindi quello di salvataggio può solo essere registrato.
    fn close_session_logged(&self, ctx: &str) {
        if let Err(e) = self.close_session() {
            tracing::warn!(ctx, code = ?e.code, "chiusura sessione: salvataggio non riuscito");
        }
    }

    /// Registra un'operazione pesante; il guard va preso PRIMA di `auth()`, così
    /// `shutdown()` (che azzera le chiavi e poi conta) non può perderla.
    fn begin_op(&self) -> OpGuard<'_> {
        let mut n = self.ops.lock().unwrap_or_else(|e| e.into_inner());
        while self.switching.load(Ordering::SeqCst) {
            n = self.ops_done.wait(n).unwrap_or_else(|e| e.into_inner());
        }
        *n += 1;
        drop(n);
        OpGuard(self)
    }

    fn auth(&self) -> Res<Keys> {
        match self.keystore.keys() {
            Ok(k) => Ok(k),
            Err(e) => {
                if matches!(e, CryptoError::Locked) {
                    self.close_session_logged("auth");
                }
                Err(e.into())
            }
        }
    }

    fn with_db<T>(&self, f: impl FnOnce(&Db) -> Result<T, DbError>) -> Res<T> {
        let _keys = self.auth()?;
        let g = self.lock_session();
        let s = g.as_ref().ok_or_else(CommandError::locked)?;
        Ok(f(&s.db)?)
    }

    /// Un elenco di più pazienti: VIEW_LIST la prima volta che mostra qualcosa in questa sessione. Come
    /// per la scheda, se la riga non si scrive l'elenco non si vede.
    fn list_db<T>(&self, list: &'static str, f: impl FnOnce(&Db) -> Result<T, DbError>, empty: impl FnOnce(&T) -> bool) -> Res<T> {
        let _keys = self.auth()?;
        let mut g = self.lock_session();
        let s = g.as_mut().ok_or_else(CommandError::locked)?;
        let out = f(&s.db)?;
        if !s.lists.contains(list) && !empty(&out) {
            s.db.log_audit("VIEW_LIST", None, Some(&format!("{list}=1")))?;
            s.lists.insert(list);
        }
        Ok(out)
    }

    /// Chiavi e numero di sessione per un'operazione pesante.
    fn op_session(&self) -> Res<(Keys, u64)> {
        let keys = self.auth()?;
        Ok((keys, self.epoch.load(Ordering::SeqCst)))
    }

    /// Vero finché è aperta la stessa sessione con cui l'operazione è partita. Non conta
    /// come attività: non rinvia il blocco per inattività.
    fn still_current(&self, epoch: u64) -> bool {
        self.keystore.is_unlocked() && self.epoch.load(Ordering::SeqCst) == epoch
    }

    /// Connessione propria per le operazioni lunghe.
    fn heavy_db(&self, keys: &Keys) -> Res<Db> {
        Ok(Db::open(&self.db_path, keys, ACTOR)?)
    }

    /// `vault/archive.id` per il backup non presidiato (vedi `backup::backup_full`), solo se
    /// manca o è diverso. Best effort: senza, il backup non può fare quel controllo ma funziona.
    fn write_archive_id(&self, keys: &Keys) {
        let id = keys.archive_id();
        if crate::backup::read_archive_id(&self.vault_dir).as_deref() == Some(id.as_str()) {
            return;
        }
        if write_replace_synced(&self.vault_dir.join(crate::backup::ARCHIVE_ID_FILE), id.as_bytes()).is_err() {
            tracing::warn!("identificativo dell'archivio non salvato");
        }
    }

    fn write_checkpoint(&self, db: &Db) -> Res<()> {
        let cp = db.audit_checkpoint()?;
        write_replace_synced(&self.checkpoint_path(), cp.to_line().as_bytes())
            .map_err(|_| CommandError::new(ErrorCode::IoError, "Impossibile salvare il checkpoint dell'audit."))
    }

    /// Verifica la catena dell'audit (rapida o completa, vedi `audit_verify`) e ricorda l'esito
    /// per le Impostazioni.
    fn audit_info(&self, db: &Db) -> UnlockInfo {
        self.audit_info_with(db, false)
    }

    fn audit_info_with(&self, db: &Db, force_full: bool) -> UnlockInfo {
        let (info, events, full) = self.audit_verify(db, force_full);
        self.remember_audit_check(db, &info, events, full);
        info
    }

    fn remember_audit_check(&self, db: &Db, info: &UnlockInfo, events: Option<u64>, full: bool) {
        let full_check_at_ms = db
            .get_setting(crate::db::SETTING_AUDIT_FULL_CHECK_AT)
            .ok()
            .flatten()
            .and_then(|v| v.parse::<u64>().ok())
            .map(|s| s * 1000);
        *self.audit_check.lock().unwrap_or_else(|e| e.into_inner()) = Some(AuditStatusDto {
            ok: info.audit_ok,
            message: info.audit_message.clone(),
            checked_at_ms: now_ms(),
            events,
            full,
            full_check_at_ms,
        });
    }

    /// Dopo lo sblocco, in sottofondo: tutte le righe del registro (se lo sblocco ha guardato solo le
    /// recenti) e il confronto con le copie. Restituisce l'avviso da mostrare, se ce n'è uno nuovo.
    pub fn audit_background_check(&self) -> Res<Option<UnlockInfo>> {
        let _op = self.begin_op();
        let (keys, epoch) = self.op_session()?;
        let proceed = || self.still_current(epoch);
        let done = self.audit_check.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if done.as_ref().is_some_and(|d| !d.ok) {
            return Ok(None); // già segnalato allo sblocco
        }
        let copies = self.copied_checkpoints();
        let db = self.heavy_db(&keys)?;
        let mut events = done.as_ref().and_then(|d| d.events);
        if !done.is_some_and(|d| d.full) {
            let cp = match self.read_checkpoint() {
                Ok(cp) => cp,
                Err(info) => return Ok(Some(info)),
            };
            let Some((info, n)) = self.audit_verify_full(&db, cp.as_ref(), &proceed) else {
                return Err(CommandError::locked());
            };
            if info.audit_ok {
                self.note_full_check(&db);
            }
            self.remember_audit_check(&db, &info, n, true);
            if !info.audit_ok {
                return Ok(Some(info));
            }
            events = n;
        }
        let alert = self.compare_with_copies(&db, &copies)?;
        if let Some(info) = &alert {
            self.remember_audit_check(&db, info, events, true);
        }
        Ok(alert)
    }

    /// I checkpoint salvati fuori dall'archivio (snapshot dell'app e backup notturno), con l'ora in cui
    /// sono stati scritti. Una cartella di rete spenta può far aspettare: mai con la sessione occupata.
    fn copied_checkpoints(&self) -> Vec<(AuditCheckpoint, u64)> {
        let backup = self.active_backup_folder().map(|f| f.join(crate::backup::BACKUP_FOLDER));
        [self.snapshot_dir.clone(), backup]
            .into_iter()
            .flatten()
            .filter_map(|dir| {
                let path = dir.join(crate::backup::CHECKPOINT_FILE);
                let cp = AuditCheckpoint::from_line(&fs::read_to_string(&path).ok()?)?;
                let written = fs::metadata(&path).ok()?.modified().ok()?;
                Some((cp, written.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs()))
            })
            .collect()
    }

    /// Database e checkpoint riportati indietro insieme sono coerenti tra loro, ma una copia fatta dopo
    /// ha righe che qui non ci sono più. È normale solo se da allora si è ripristinato un archivio: il
    /// ripristino ha la sua riga. L'avviso resta nel registro, perché il backup dopo copre la differenza.
    fn compare_with_copies(&self, db: &Db, copies: &[(AuditCheckpoint, u64)]) -> Res<Option<UnlockInfo>> {
        for (cp, written) in copies {
            if db.audit_has(cp)? == Some(false) && !db.restored_since(*written)? {
                db.log_audit("AUDIT_ALERT", None, Some(&format!("missing_row={}", cp.last_id)))?;
                tracing::warn!("nel registro mancano righe presenti in una copia");
                return Ok(Some(UnlockInfo::warn(
                    format!(
                        "Nel registro degli accessi manca la riga {} presente nell'ultima copia: l'archivio potrebbe \
                         essere stato riportato a una versione precedente, e le ultime modifiche potrebbero mancare.",
                        cp.last_id
                    ),
                    Some(cp.last_id),
                )));
            }
        }
        Ok(None)
    }

    fn note_full_check(&self, db: &Db) {
        let now_secs = now_ms() / 1000;
        if let Err(e) = db.set_setting(crate::db::SETTING_AUDIT_FULL_CHECK_AT, Some(&now_secs.to_string())) {
            tracing::warn!(code = ?CommandError::from(e).code, "data del controllo completo non salvata");
        }
    }

    /// Controllo completo se richiesto, se manca il checkpoint o se l'ultimo completo riuscito
    /// ha più di `AUDIT_FULL_CHECK_EVERY`; altrimenti solo dal checkpoint in poi, così lo
    /// sblocco non rallenta con gli anni. Un controllo completo riuscito si annota nel DB
    /// cifrato. Restituisce esito, numero di righe del registro e se è stato completo.
    fn audit_verify(&self, db: &Db, force_full: bool) -> (UnlockInfo, Option<u64>, bool) {
        let now_secs = now_ms() / 1000;
        let last_full = db
            .get_setting(crate::db::SETTING_AUDIT_FULL_CHECK_AT)
            .ok()
            .flatten()
            .and_then(|v| v.parse::<u64>().ok());
        let full_due = last_full.is_none_or(|t| t > now_secs || now_secs - t >= AUDIT_FULL_CHECK_EVERY.as_secs()); // nel futuro: non vale
        let cp = match self.read_checkpoint() {
            Ok(cp) => cp,
            Err(info) => return (info, None, false),
        };
        if let (Some(c), false, false) = (&cp, force_full, full_due) {
            return match db.verify_audit_since_checkpoint(c) {
                Ok(n) => (UnlockInfo::ok(), Some(n), false),
                Err(DbError::AuditTampered { row_id, reason }) => {
                    (UnlockInfo::warn(format!("Registro degli accessi non coerente: {reason}"), row_id), None, false)
                }
                Err(e) => (UnlockInfo::warn(CommandError::from(e).message, None), None, false),
            };
        }
        let (info, events) = self.audit_verify_full(db, cp.as_ref(), &|| true).unwrap_or((UnlockInfo::ok(), None));
        if info.audit_ok {
            self.note_full_check(db);
        }
        (info, events, true)
    }

    /// Checkpoint esterno: `Ok(None)` se non c'è, `Err` (avviso pronto) se illeggibile.
    fn read_checkpoint(&self) -> Result<Option<AuditCheckpoint>, UnlockInfo> {
        match fs::read_to_string(self.checkpoint_path()) {
            Ok(s) => match AuditCheckpoint::from_line(&s) {
                Some(c) => Ok(Some(c)),
                None => Err(UnlockInfo::warn("Checkpoint del registro accessi illeggibile.", None)),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(_) => Err(UnlockInfo::warn("Checkpoint del registro accessi non leggibile.", None)),
        }
    }

    /// `None` se `proceed` ha fermato il controllo.
    fn audit_verify_full(
        &self, db: &Db, cp: Option<&AuditCheckpoint>, proceed: &dyn Fn() -> bool,
    ) -> Option<(UnlockInfo, Option<u64>)> {
        Some(match db.verify_audit_chain_while(cp, proceed).transpose()? {
            Err(DbError::AuditTampered { row_id, reason }) => {
                (UnlockInfo::warn(format!("Registro degli accessi non coerente: {reason}"), row_id), None)
            }
            Err(e) => (UnlockInfo::warn(CommandError::from(e).message, None), None),
            // il checkpoint si scrive alla creazione: se manca e il log non è vuoto, qualcuno
            // potrebbe averlo cancellato per nascondere un troncamento
            Ok(n) if cp.is_none() && n > 0 => (
                UnlockInfo::warn(
                    "Checkpoint del registro accessi mancante: un troncamento delle ultime righe non sarebbe rilevabile.",
                    None,
                ),
                Some(n),
            ),
            Ok(n) => (UnlockInfo::ok(), Some(n)),
        })
    }

    pub fn change_password(&self, old_password: &str, new_password: &str) -> Res<()> {
        let _op = self.begin_op(); // la chiusura dell'app aspetta la scrittura di vault.meta
        self.auth()?;
        let _serial = self.serialize_auth();
        self.lock_throttle().check()?;
        match self.storage.change_password(old_password, new_password, self.kdf) {
            Ok(()) => {
                self.lock_throttle().reset();
                // la master key non cambia: la sessione in corso resta valida. L'audit si può
                // scrivere solo dopo: la password è in vault.meta, fuori dal database.
                self.with_db(|db| db.log_audit("CHANGE_PASSWORD", None, None)).map_err(|e| {
                    CommandError::new(e.code, "Password cambiata, ma non è stato possibile registrarlo nel registro degli accessi.")
                        .with_detail(e.message)
                })
            }
            Err(StorageError::Crypto(CryptoError::WrongPasswordOrCorrupted)) => {
                self.password_failed();
                Err(CryptoError::WrongPasswordOrCorrupted.into())
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Snapshot cifrato e consistente del DB in `snapshot_dir`, più il checkpoint dell'audit.
    /// Pensato per il thread periodico: NON conta come attività (non rinvia il blocco per
    /// inattività) e usa la sessione già aperta. Il DB contiene solo metadati: è piccolo.
    pub fn snapshot_db(&self) -> Res<()> {
        if !self.keystore.is_unlocked() {
            self.close_session()?;
            return Err(CommandError::locked());
        }
        let dir = self.snapshot_dir.as_ref().ok_or_else(|| CommandError::invalid("Cartella di backup non configurata."))?;
        let g = self.lock_session();
        let s = g.as_ref().ok_or_else(CommandError::locked)?;
        write_snapshot(&s.db, &s.keys, dir)?;
        self.write_checkpoint(&s.db)
    }
}

#[cfg(test)]
mod tests;
