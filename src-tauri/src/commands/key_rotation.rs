//! Nuova chiave principale dalle Impostazioni, per quando la password (o il foglio di recupero) può
//! essere finita in mano a qualcuno: da quel momento una vecchia copia dell'archivio con la vecchia
//! password non apre più nulla di quello che c'è qui.
//!
//! 1. `prepare_key_rotation`: con la password attuale e quella nuova prepara tutto IN MEMORIA e
//!    restituisce la nuova chiave di recupero da stampare. Non è ancora cambiato nulla.
//! 2. `confirm_key_rotation`: database e chiavi cambiano insieme. I file nuovi si preparano in
//!    `<dati>/chiave-in-corso/`; quando ci sono tutti e sono su disco compare il segnale `pronto`, e
//!    da lì si può solo andare avanti: se il computer si spegne nel mezzo, lo scambio lo finisce
//!    l'avvio o lo sblocco successivo (`finish_key_switch`), che non ha bisogno della password.
//! 3. `run_key_rotation`: in sottofondo ricifra i documenti uno alla volta (`storage::rekey`). Intanto
//!    l'archivio si usa normalmente, perché nel database ci sono anche le chiavi di prima. Si ferma
//!    con la pausa, con il blocco dell'archivio e con la chiusura del programma; riparte dallo stesso
//!    punto con "Riprendi" o allo sblocco successivo. Quello a metà si rifà da capo.
//!
//! Le chiavi di prima restano nel database anche alla fine: chi può leggerle ha già la chiave nuova,
//! e servono per le copie dei documenti rimaste nel backup fino al giro successivo.

use super::*;
use crate::backup::{CHECKPOINT_FILE, DB_FILE, KEY_SWITCH_DIR, KEY_SWITCH_READY, REKEY_LIST, STAGING_DIR, VAULT_DIR};
use crate::crypto::Rotation;
use crate::storage::Rekeyed;
use std::cell::Cell;

/// Quanto pesa un file in più rispetto ai suoi byte, nel calcolo del tempo che manca.
const FILE_WORK: u64 = 2 * 1024 * 1024;
const SAMPLE_BUDGET: Duration = Duration::from_secs(3);
const DRAIN_WAIT: Duration = Duration::from_secs(10);
const SAVE_EVERY: Duration = Duration::from_secs(1);
/// Un documento tenuto aperto da un altro programma: quante volte si riprova e ogni quanto.
const BUSY_ROUNDS: u32 = 6;
const BUSY_WAIT: Duration = Duration::from_secs(5);
const SPACE_MARGIN: u64 = 50 * 1024 * 1024;
const STAGED_SNAPSHOT: &str = "snapshot.db";
const STAGED_SNAPSHOT_CHECKPOINT: &str = "snapshot.checkpoint";

/// Preventivo: quanto lavoro c'è, misurato su questo computer.
#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "KeyRotationEstimate")]
#[serde(rename_all = "camelCase")]
pub struct KeyRotationEstimateDto {
    /// Documenti, cestino e quarantena compresi.
    pub files: u64,
    pub bytes: u64,
    pub seconds: u64,
    /// Spazio libero che serve mentre lavora: un documento alla volta, non il doppio dell'archivio.
    pub needed_bytes: u64,
    /// `null` se il sistema non lo dice.
    pub free_bytes: Option<u64>,
}

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "KeyRotationStatus")]
#[serde(rename_all = "camelCase")]
pub struct KeyRotationStatusDto {
    /// `none` (mai fatta), `running`, `paused` o `finished`.
    #[ts(as = "crate::commands::ts_types::KeyRotationState")]
    pub state: &'static str,
    pub done_files: u64,
    pub total_files: u64,
    pub done_bytes: u64,
    pub total_bytes: u64,
    /// Documenti rimasti com'erano: mancano, sono rovinati o non si leggono.
    pub problems: u64,
    /// `null` finché non c'è una misura.
    pub seconds_left: Option<u64>,
    /// Perché si è fermata da sola (per esempio disco pieno).
    pub error: Option<String>,
}

/// Pronta in memoria, in attesa che la nuova chiave di recupero sia al sicuro.
pub(super) struct PendingRotation {
    rotation: Rotation,
    epoch: u64,
}

/// Avanzamento del giro in corso. Il punto a cui si è arrivati davvero è nel database.
#[derive(Default)]
pub(super) struct RekeyLive {
    since: Option<Instant>,
    /// Lavoro fatto in questo giro.
    files: u64,
    bytes: u64,
    /// Ancora da fare, e byte già letti del file in corso.
    left_files: u64,
    left_bytes: u64,
    current: u64,
    error: Option<String>,
}

fn io_err(msg: &str) -> CommandError {
    CommandError::new(ErrorCode::IoError, msg)
}

fn sync_file(p: &Path) -> std::io::Result<()> {
    fs::OpenOptions::new().write(true).open(p)?.sync_all()
}

/// `rename` che riprova: su Windows un antivirus o il backup possono tenere aperto il file un attimo.
fn rename_retry(from: &Path, to: &Path) -> std::io::Result<()> {
    for _ in 0..20 {
        if fs::rename(from, to).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    fs::rename(from, to)
}

fn remove_if_there(p: &Path) -> std::io::Result<()> {
    match fs::remove_file(p) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn with_suffix(p: &Path, suffix: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

/// Porta a termine uno scambio cominciato, anche dopo un blackout: ogni passo si può ripetere.
/// `Ok(true)` se ce n'era uno. Senza il segnale `pronto` la cartella è un tentativo mai partito e si
/// butta. Non serve la password.
pub fn finish_key_switch(data: &Path) -> std::io::Result<bool> {
    let stage = data.join(KEY_SWITCH_DIR);
    if !stage.join(KEY_SWITCH_READY).exists() {
        if stage.exists() {
            fs::remove_dir_all(&stage)?;
        }
        return Ok(false);
    }
    let (db, vault, snapshots) = (data.join(DB_FILE), data.join(VAULT_DIR), data.join(STAGING_DIR));
    let install = |name: &str, to: &Path| {
        let from = stage.join(name);
        if from.exists() { rename_retry(&from, to) } else { Ok(()) }
    };
    fs::create_dir_all(&snapshots)?;
    install(STAGED_SNAPSHOT, &snapshots.join(DB_FILE))?;
    install(STAGED_SNAPSHOT_CHECKPOINT, &snapshots.join(CHECKPOINT_FILE))?;
    if stage.join(DB_FILE).exists() {
        // un `-wal` del database di prima rovinerebbe quello nuovo, che contiene già tutto
        remove_if_there(&with_suffix(&db, "-wal"))?;
        remove_if_there(&with_suffix(&db, "-shm"))?;
        install(DB_FILE, &db)?;
    }
    install(CHECKPOINT_FILE, &vault.join(CHECKPOINT_FILE))?;
    install("vault.recovery", &vault.join("vault.recovery"))?;
    install("vault.meta", &vault.join("vault.meta"))?;
    // quello che si apriva con le chiavi di prima e che con le nuove non si apre più
    for name in ["vault.meta.bak", "vault.meta.tmp", "vault.recovery.bak", "vault.recovery.tmp", REKEY_LIST] {
        remove_if_there(&vault.join(name))?;
    }
    for e in fs::read_dir(data)?.flatten() {
        if e.file_name().to_string_lossy().starts_with(&format!("{DB_FILE}.pre-v")) {
            remove_if_there(&e.path())?;
        }
    }
    #[cfg(unix)]
    for d in [data, &vault, &snapshots] {
        File::open(d)?.sync_all()?;
    }
    fs::remove_file(stage.join(KEY_SWITCH_READY))?;
    let _ = fs::remove_dir_all(&stage);
    Ok(true)
}

/// Finché vive, le operazioni pesanti nuove aspettano (vedi `AppCore::begin_op`).
struct SwitchGate<'a>(&'a AppCore);

impl Drop for SwitchGate<'_> {
    fn drop(&mut self) {
        self.0.switching.store(false, Ordering::SeqCst);
        self.0.ops_done.notify_all();
    }
}

impl AppCore {
    pub(super) fn pending_rotation(&self) -> MutexGuard<'_, Option<PendingRotation>> {
        self.pending_rotation.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn rekey_live(&self) -> MutexGuard<'_, RekeyLive> {
        self.rekey_live.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Prima di aprire l'archivio o di metterlo da parte.
    pub(super) fn complete_key_switch(&self) -> Res<()> {
        match finish_key_switch(self.data_dir()) {
            Ok(true) => {
                tracing::warn!("cambio della chiave principale interrotto: completato");
                Ok(())
            }
            Ok(false) => Ok(()),
            Err(e) => {
                tracing::error!(kind = ?e.kind(), "cambio della chiave principale non completato");
                Err(io_err("Il cambio della chiave dell'archivio è rimasto a metà e un file è in uso: chiudi gli altri programmi e riprova."))
            }
        }
    }

    fn rotation_needs(&self, files: &[(String, u64)]) -> u64 {
        let db = fs::metadata(&self.db_path).map_or(0, |m| m.len());
        files.iter().map(|f| f.1).max().unwrap_or(0) + 3 * db + SPACE_MARGIN
    }

    /// Calcolatore: documenti, tempo e spazio. Il tempo si misura ricifrando per finta qualche
    /// documento di questo archivio. Non cambia nulla.
    pub fn estimate_key_rotation(&self) -> Res<KeyRotationEstimateDto> {
        let _op = self.begin_op();
        let (keys, epoch) = self.op_session()?;
        let files = self.storage.rekey_files()?;
        let sample = self.storage.rekey_sample(&keys, &files, SAMPLE_BUDGET, &|| self.still_current(epoch))?;
        if !self.still_current(epoch) {
            return Err(CommandError::locked());
        }
        let bytes: u64 = files.iter().map(|f| f.1).sum();
        let seconds = sample.per_file.as_secs_f64() * files.len() as f64 + sample.secs_per_byte * bytes as f64;
        Ok(KeyRotationEstimateDto {
            files: files.len() as u64,
            bytes,
            seconds: seconds.ceil() as u64,
            needed_bytes: self.rotation_needs(&files),
            free_bytes: free_space(self.data_dir()),
        })
    }

    fn refuse_if_unfinished(&self, db: &Db) -> Res<()> {
        match db.rekey_job()? {
            Some(j) if !j.finished => Err(CommandError::new(
                ErrorCode::InvalidState,
                "I documenti si stanno ancora ricifrando con l'ultima chiave: aspetta che finisca, poi potrai cambiarla di nuovo.",
            )),
            _ => Ok(()),
        }
    }

    /// Passo 1: nuova chiave principale con una nuova password. Restituisce la chiave di recupero da
    /// stampare; nulla cambia fino a `confirm_key_rotation`.
    pub fn prepare_key_rotation(&self, password: &str, new_password: &str) -> Res<String> {
        let keys = self.auth()?;
        let _serial = self.serialize_auth();
        self.lock_throttle().check()?;
        {
            let g = self.lock_session();
            self.refuse_if_unfinished(&g.as_ref().ok_or_else(CommandError::locked)?.db)?;
        }
        let needed = self.rotation_needs(&self.storage.rekey_files()?);
        if free_space(self.data_dir()).is_some_and(|free| free < needed) {
            return Err(io_err("Non c'è abbastanza spazio libero sul disco dell'archivio."));
        }
        let epoch = self.epoch.load(Ordering::SeqCst);
        let meta = fs::read(self.meta_path()).map_err(|_| io_err("Chiavi dell'archivio non leggibili."))?;
        let rotation = match crate::crypto::rotate_vault(&meta, password, new_password, &keys, self.kdf) {
            Ok(r) => r,
            Err(CryptoError::WrongPasswordOrCorrupted) => {
                self.password_failed();
                return Err(CommandError::new(ErrorCode::WrongPassword, "La password attuale non è corretta."));
            }
            Err(e) => return Err(e.into()),
        };
        self.lock_throttle().reset();
        let shown = rotation.recovery_key.formatted().to_string();
        *self.pending_rotation() = Some(PendingRotation { rotation, epoch });
        self.auth()?; // bloccato nel frattempo: la chiave non si mostra
        Ok(shown)
    }

    /// Ferma le operazioni pesanti nuove e aspetta quelle in corso (`own`: quella di chi chiama).
    fn drain_ops(&self, own: usize) -> Res<SwitchGate<'_>> {
        let mut n = self.ops.lock().unwrap_or_else(|e| e.into_inner());
        self.switching.store(true, Ordering::SeqCst);
        let deadline = Instant::now() + DRAIN_WAIT;
        while *n > own {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                drop(n);
                drop(SwitchGate(self));
                return Err(CommandError::new(
                    ErrorCode::InvalidState,
                    "C'è un'altra operazione in corso (un caricamento, un backup o una verifica): riprova quando è finita.",
                ));
            }
            n = self.ops_done.wait_timeout(n, left).unwrap_or_else(|e| e.into_inner()).0;
        }
        Ok(SwitchGate(self))
    }

    /// Database e chiavi nuovi, completi e su disco, in `chiave-in-corso/`. Il segnale va per ultimo.
    fn stage_key_switch(&self, db: &Db, r: &Rotation) -> Res<()> {
        let stage = self.data_dir().join(KEY_SWITCH_DIR);
        let failed = |_| io_err("La cartella dei dati non è scrivibile: la chiave non è cambiata.");
        let _ = fs::remove_dir_all(&stage);
        fs::create_dir_all(&stage).map_err(failed)?;
        let files = self.storage.rekey_files()?;
        let new_db = stage.join(DB_FILE);
        db.backup_to(&new_db, &r.keys)?;
        {
            let d = Db::open(&new_db, &r.keys, ACTOR)?;
            d.begin_rekey(&r.keys.retire_previous(), &files)?;
            d.check_integrity()?;
            let checkpoint = d.audit_checkpoint()?.to_line();
            let mut names = vec![CHECKPOINT_FILE];
            if self.snapshot_dir.as_deref() == Some(&self.data_dir().join(STAGING_DIR)) {
                d.backup_to(&stage.join(STAGED_SNAPSHOT), &r.keys)?;
                sync_file(&stage.join(STAGED_SNAPSHOT)).map_err(failed)?;
                names.push(STAGED_SNAPSHOT_CHECKPOINT);
            }
            for n in names {
                write_replace_synced(&stage.join(n), checkpoint.as_bytes()).map_err(failed)?;
            }
        }
        if with_suffix(&new_db, "-wal").exists() {
            return Err(io_err("La copia del database non si è chiusa: la chiave non è cambiata."));
        }
        sync_file(&new_db).map_err(failed)?;
        for (name, bytes) in [("vault.meta", &r.meta), ("vault.recovery", &r.recovery)] {
            write_replace_synced(&stage.join(name), bytes).map_err(failed)?;
            if fs::read(stage.join(name)).ok().as_ref() != Some(bytes) {
                return Err(io_err("Le chiavi rilette sono diverse da come sono state scritte: la chiave non è cambiata."));
            }
        }
        write_replace_synced(&stage.join(KEY_SWITCH_READY), b"1").map_err(failed)
    }

    /// Passo 2: la chiave di recupero è al sicuro, si cambia. Dura qualche secondo; chi sta usando il
    /// programma aspetta e poi continua. I documenti li ricifra `run_key_rotation`.
    pub fn confirm_key_rotation(&self) -> Res<()> {
        let _op = self.begin_op(); // la chiusura dell'app aspetta
        self.auth()?;
        let _serial = self.serialize_auth();
        let mut pending = self.pending_rotation();
        let epoch = self.epoch.load(Ordering::SeqCst);
        let Some(p) = pending.as_ref().filter(|p| p.epoch == epoch) else {
            *pending = None;
            return Err(CommandError::new(ErrorCode::InvalidState, "Nessuna chiave da attivare: ricomincia dalle Impostazioni."));
        };
        let _gate = self.drain_ops(1)?;
        let mut session = self.lock_session();
        let s = session.as_ref().ok_or_else(CommandError::locked)?;
        self.refuse_if_unfinished(&s.db)?;
        if let Err(e) = self.stage_key_switch(&s.db, &p.rotation) {
            let _ = fs::remove_dir_all(self.data_dir().join(KEY_SWITCH_DIR));
            return Err(e);
        }
        // da qui si può solo andare avanti
        let keys = p.rotation.keys.clone();
        *pending = None;
        *self.pending_recovery() = None; // una chiave di recupero non confermata aprirebbe l'archivio di prima
        let (views, lists) = session.take().map(|s| (s.views, s.lists)).unwrap_or_default(); // chiude la connessione
        let opened = self.complete_key_switch().and_then(|()| Ok(Db::open(&self.db_path, &keys, ACTOR)?));
        match opened {
            Ok(db) => {
                *session = Some(Session { db, keys: keys.clone(), views, lists });
                // bloccato nel frattempo: resta bloccato, e la sessione la chiude chi ha bloccato
                self.keystore.replace(keys);
                *self.rekey_live() = RekeyLive::default();
                tracing::info!("chiave principale cambiata");
                Ok(())
            }
            Err(e) => {
                self.keystore.lock();
                tracing::error!(code = ?e.code, "chiave principale cambiata, archivio da riaprire");
                Err(CommandError::new(
                    ErrorCode::Locked,
                    "La chiave è cambiata ma l'archivio non si è riaperto: chiudi e riapri MedNagement ed entra con la nuova password.",
                ))
            }
        }
    }

    /// Passo 3, da un thread di fondo: dopo la conferma, dopo "Riprendi" e dopo ogni sblocco. Torna
    /// subito se non c'è nulla da fare. Non conta come attività: il blocco automatico resta com'è.
    pub fn run_key_rotation(&self) -> Res<()> {
        let _single = self.rekey_lock.lock().unwrap_or_else(|e| e.into_inner());
        let _op = self.begin_op();
        let run = self.rekey_run.load(Ordering::SeqCst);
        let keys = self.keystore.keys_quiet()?;
        let epoch = self.epoch.load(Ordering::SeqCst);
        let proceed = || self.still_current(epoch) && self.rekey_run.load(Ordering::SeqCst) == run;
        let db = self.heavy_db(&keys)?;
        let Some(job) = db.rekey_job()?.filter(|j| !j.finished && !j.paused) else { return Ok(()) };
        *self.rekey_live() = RekeyLive {
            since: Some(Instant::now()),
            left_files: job.left_files,
            left_bytes: job.left_bytes,
            ..RekeyLive::default()
        };
        let result = self.rekey_documents(&db, &keys, &proceed);
        let mut live = self.rekey_live();
        live.since = None;
        live.current = 0;
        if let Err(e) = &result
            && proceed()
        {
            // disco pieno o simili: insistere non serve, riprende chi lavora
            live.error = Some(e.message.clone());
            tracing::warn!(code = ?e.code, "ricifratura dei documenti fermata");
            drop(live);
            db.rekey_pause(true)?;
        }
        result
    }

    fn rekey_documents(&self, db: &Db, keys: &Keys, proceed: &dyn Fn() -> bool) -> Res<()> {
        let mut busy_rounds = 0;
        loop {
            let mut done: Vec<String> = Vec::new();
            let mut saved = Instant::now();
            let mut busy = Vec::new();
            for (name, bytes) in db.rekey_todo()? {
                let current = Cell::new(0u64);
                let on_bytes = |n: u64| {
                    current.set((current.get() + n).min(bytes));
                    self.rekey_live().current = current.get();
                };
                let outcome = match self.storage.rekey_file(keys, &name, proceed, &on_bytes) {
                    Ok(o) => o,
                    Err(e) => {
                        db.rekey_done(&done)?;
                        return Err(e.into());
                    }
                };
                match outcome {
                    Rekeyed::Stopped => {
                        db.rekey_done(&done)?;
                        return Ok(());
                    }
                    Rekeyed::Busy => {
                        self.rekey_live().current = 0;
                        busy.push(name);
                        continue;
                    }
                    Rekeyed::Problem(p) => db.rekey_problem(&name, p)?,
                    // spostato in quarantena: lo ritrova il controllo finale. Con la riga ancora nel
                    // database, invece, il documento manca
                    Rekeyed::Gone if name.strip_suffix(".enc").is_some_and(|id| db.get_document(id).is_ok()) => {
                        db.rekey_problem(&name, "missing")?
                    }
                    Rekeyed::Done | Rekeyed::Gone => done.push(name),
                }
                {
                    let mut l = self.rekey_live();
                    l.current = 0;
                    l.files += 1;
                    l.bytes += bytes;
                    l.left_files = l.left_files.saturating_sub(1);
                    l.left_bytes = l.left_bytes.saturating_sub(bytes);
                }
                // non a ogni file: se ci si interrompe prima, quelli già fatti si riconoscono da soli
                if saved.elapsed() >= SAVE_EVERY {
                    db.rekey_done(&done)?;
                    done.clear();
                    saved = Instant::now();
                }
            }
            db.rekey_done(&done)?;
            if !busy.is_empty() {
                busy_rounds += 1;
                if busy_rounds >= BUSY_ROUNDS {
                    for name in &busy {
                        db.rekey_problem(name, "unreadable")?;
                    }
                    continue;
                }
                let until = Instant::now() + BUSY_WAIT;
                while Instant::now() < until {
                    if !proceed() {
                        return Ok(());
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                continue;
            }
            // controllo finale su tutto quello che c'è nella cartella
            let mut left = Vec::new();
            for f in self.storage.rekey_leftovers(keys, proceed)? {
                if !db.rekey_known(&f.0)? {
                    left.push(f);
                }
            }
            if !proceed() {
                return Ok(());
            }
            if left.is_empty() {
                db.rekey_finish()?;
                tracing::info!("documenti ricifrati con la nuova chiave principale");
                return Ok(());
            }
            db.rekey_add(&left)?;
            let mut l = self.rekey_live();
            l.left_files += left.len() as u64;
            l.left_bytes += left.iter().map(|f| f.1).sum::<u64>();
        }
    }

    /// Si ferma entro un blocco del file in corso. Resta in pausa anche dopo un riavvio.
    pub fn pause_key_rotation(&self) -> Res<()> {
        self.with_db(|db| db.rekey_pause(true))?;
        self.rekey_run.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    /// Chi chiama poi fa partire `run_key_rotation`.
    pub fn resume_key_rotation(&self) -> Res<()> {
        self.with_db(|db| db.rekey_pause(false))?;
        self.rekey_live().error = None;
        Ok(())
    }

    /// A che punto è. L'interfaccia la chiede ogni secondo: non conta come attività.
    pub fn key_rotation_status(&self) -> Res<KeyRotationStatusDto> {
        self.keystore.keys_quiet()?;
        let job = {
            let g = self.lock_session();
            g.as_ref().ok_or_else(CommandError::locked)?.db.rekey_job()?
        };
        let Some(j) = job else {
            return Ok(KeyRotationStatusDto {
                state: "none", done_files: 0, total_files: 0, done_bytes: 0, total_bytes: 0, problems: 0, seconds_left: None, error: None,
            });
        };
        let l = self.rekey_live();
        let running = l.since.is_some() && !j.finished;
        let (left_files, left_bytes) = if running { (l.left_files, l.left_bytes.saturating_sub(l.current)) } else { (j.left_files, j.left_bytes) };
        let seconds_left = l.since.filter(|_| running && !j.paused).and_then(|since| {
            let work = l.bytes + l.current + l.files * FILE_WORK;
            let elapsed = since.elapsed().as_secs_f64();
            (elapsed >= 2.0 && work > 0).then(|| ((left_bytes + left_files * FILE_WORK) as f64 * elapsed / work as f64).ceil() as u64)
        });
        Ok(KeyRotationStatusDto {
            state: if j.finished { "finished" } else if j.paused { "paused" } else { "running" },
            done_files: j.total_files.saturating_sub(left_files),
            total_files: j.total_files,
            done_bytes: j.total_bytes.saturating_sub(left_bytes),
            total_bytes: j.total_bytes,
            problems: j.problems,
            seconds_left,
            error: l.error.clone(),
        })
    }
}

#[cfg(test)]
mod tests;
