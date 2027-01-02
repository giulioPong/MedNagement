//! Ricifratura dei documenti dopo un cambio della chiave principale (vedi `commands::key_rotation`).
//!
//! Un file alla volta: si ricifra in `tmp/`, si sincronizza, si rilegge e solo allora prende il posto
//! del vecchio con un `rename`. In ogni istante il documento è tutto vecchio o tutto nuovo, e si apre
//! in tutti e due i casi: per questo ci si può fermare quando si vuole.

use super::*;
use crate::backup::{QUARANTINE_DIR, REKEY_LIST};
use crate::crypto::FH_LEN;
use std::time::Instant;

#[derive(Debug, PartialEq, Eq)]
pub enum Rekeyed {
    Done,
    /// Non c'è più (eliminato definitivamente o spostato nel frattempo).
    Gone,
    /// Resta com'era: `corrupted` o `unreadable`.
    Problem(&'static str),
    /// Un altro programma lo tiene aperto: si riprova più tardi.
    Busy,
    Stopped,
}

/// Quanto ci mette questo computer, misurato ricifrando qualche documento senza sostituirlo.
#[derive(Debug, Default, Clone, Copy)]
pub struct RekeySample {
    pub per_file: Duration,
    pub secs_per_byte: f64,
}

struct Watched<'a> {
    file: File,
    proceed: &'a dyn Fn() -> bool,
    on_bytes: &'a dyn Fn(u64),
    stopped: bool,
    failed: bool,
}

impl Read for Watched<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if !(self.proceed)() {
            self.stopped = true;
            return Err(io::Error::other("interrotto"));
        }
        let n = self.file.read(buf).inspect_err(|e| self.failed = e.kind() != io::ErrorKind::Interrupted)?;
        (self.on_bytes)(n as u64);
        Ok(n)
    }
}

struct Part {
    path: PathBuf,
    header: [u8; FH_LEN],
}

impl Drop for Part {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path); // già rinominato, di solito
    }
}

/// Riga di `REKEY_LIST`: nome e intestazione del file ricifrato.
fn list_line(name: &str, header: &[u8; FH_LEN]) -> String {
    format!("{name} {}", hex(header))
}

fn header_of(path: &Path) -> io::Result<[u8; FH_LEN]> {
    let mut h = [0u8; FH_LEN];
    File::open(path)?.read_exact(&mut h)?;
    Ok(h)
}

impl Storage {
    /// Documenti e file in quarantena, con la loro lunghezza: `<id>.enc` o `quarantine/<nome>`.
    pub fn rekey_files(&self) -> Result<Vec<(String, u64)>> {
        let mut out = Vec::new();
        for id in self.list_enc_ids()? {
            out.push((format!("{id}.enc"), fs::metadata(self.enc_path(&id))?.len()));
        }
        out.extend(self.list_quarantine()?.into_iter().map(|q| (format!("{QUARANTINE_DIR}/{}", q.name), q.encrypted_bytes)));
        Ok(out)
    }

    fn rekey_path(&self, name: &str) -> Result<(PathBuf, String)> {
        if let Some(n) = name.strip_prefix(QUARANTINE_DIR).and_then(|n| n.strip_prefix('/')) {
            let id = quarantine_doc_id(n).ok_or(StorageError::InvalidInput("nome file non valido"))?;
            return Ok((self.quarantine_dir().join(n), id.to_string()));
        }
        if !is_enc_name(name) {
            return Err(StorageError::InvalidInput("nome file non valido"));
        }
        Ok((self.root.join(name), name[..36].to_string()))
    }

    /// Ricifra `src` in `tmp/`, lo sincronizza e lo rilegge. `Err(Ok(..))`: niente da consegnare, e perché.
    fn rekey_part(
        &self, old: &[u8; 32], new: &[u8; 32], id: &str, src: File, proceed: &dyn Fn() -> bool, on_bytes: &dyn Fn(u64),
    ) -> std::result::Result<Part, std::result::Result<Rekeyed, StorageError>> {
        let fail = |e: io::Error| Err(StorageError::Io(e));
        let modified = src.metadata().and_then(|m| m.modified()).ok();
        let mut part = Part { path: self.tmp_dir().join(format!("{}.part", new_uuid())), header: [0; FH_LEN] };
        let out = OpenOptions::new().write(true).create_new(true).open(&part.path).map_err(fail)?;
        let mut input = Watched { file: src, proceed, on_bytes, stopped: false, failed: false };
        let info = match crypto::reencrypt_stream(old, new, id, &mut input, &out) {
            Ok((header, info)) => {
                part.header = header;
                info
            }
            Err(_) if input.stopped => return Err(Ok(Rekeyed::Stopped)),
            Err(_) if input.failed => return Err(Ok(Rekeyed::Problem("unreadable"))),
            Err(CryptoError::FileCorrupted | CryptoError::InvalidFormat(_)) => return Err(Ok(Rekeyed::Problem("corrupted"))),
            Err(e) => return Err(Err(e.into())),
        };
        if let Some(t) = modified {
            let _ = out.set_modified(t); // la data resta quella del documento
        }
        out.sync_all().map_err(fail)?;
        drop(out);
        // l'originale sta per sparire: quello nuovo deve aprirsi ed essere uguale
        let mut sink = io::sink();
        let mut check = HashingWriter::new(&mut sink);
        let read = crypto::decrypt_stream(new, id, File::open(&part.path).map_err(fail)?, &mut check);
        let (len, sha) = check.finish();
        if read.is_err() || len != info.size_bytes || sha != hex(&info.sha256) {
            return Err(fail(io::Error::other("documento ricifrato riletto diverso da come è stato scritto")));
        }
        Ok(part)
    }

    /// Porta un file alla chiave attuale. Ripeterla su uno già a posto non fa nulla.
    pub fn rekey_file(&self, keys: &Keys, name: &str, proceed: &dyn Fn() -> bool, on_bytes: &dyn Fn(u64)) -> Result<Rekeyed> {
        let (path, id) = self.rekey_path(name)?;
        let mut src = match File::open(&path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Rekeyed::Gone),
            Err(_) => return Ok(Rekeyed::Problem("unreadable")),
        };
        let old = match crypto::which_key(keys, &id, &mut src) {
            Ok(Some((k, false))) => k,
            Ok(Some((_, true))) => {
                // già a posto: interrotti dopo il `rename`, o caricato dopo il cambio
                self.list_rekeyed(name, &header_of(&path)?)?;
                return Ok(Rekeyed::Done);
            }
            Ok(None) => return Ok(Rekeyed::Problem("corrupted")),
            Err(_) => return Ok(Rekeyed::Problem("unreadable")),
        };
        let before = match header_of(&path) {
            Ok(h) => h,
            Err(_) => return Ok(Rekeyed::Gone),
        };
        let part = match self.rekey_part(&old, keys.files_key(), &id, src, proceed, on_bytes) {
            Ok(p) => p,
            Err(r) => return r,
        };
        if !proceed() {
            return Ok(Rekeyed::Stopped);
        }
        // prima del `rename`: una riga in più non fa danni, una in meno lascerebbe il backup indietro
        self.list_rekeyed(name, &part.header)?;
        let _guard = self.lock_replace();
        for attempt in 0..5 {
            // eliminato o spostato mentre si ricifrava: rimetterlo lì lo farebbe risorgere
            match header_of(&path) {
                Ok(h) if h == before => {}
                Ok(_) => return Ok(Rekeyed::Busy),
                Err(_) if !path.exists() => return Ok(Rekeyed::Gone),
                Err(_) => return Ok(Rekeyed::Busy),
            }
            match fs::rename(&part.path, &path) {
                Ok(()) => {
                    sync_dir(path.parent().unwrap_or(&self.root))?;
                    return Ok(Rekeyed::Done);
                }
                Err(_) if attempt < 4 => std::thread::sleep(Duration::from_millis(100)),
                Err(_) => {}
            }
        }
        Ok(Rekeyed::Busy)
    }

    /// Annota in `REKEY_LIST` che `name` è stato ricifrato dal programma: il backup, che non ha le
    /// chiavi, da lì sa che il cambiamento è voluto.
    fn list_rekeyed(&self, name: &str, header: &[u8; FH_LEN]) -> Result<()> {
        let mut f = OpenOptions::new().create(true).append(true).open(self.root.join(REKEY_LIST))?;
        f.write_all(format!("{}\n", list_line(name, header)).as_bytes())?;
        f.sync_all()?;
        Ok(())
    }

    /// File ancora con una chiave vecchia e non in `REKEY_LIST`: arrivati da un'altra cartella mentre si
    /// lavorava. Di quelli già annotati si legge solo l'intestazione.
    pub fn rekey_leftovers(&self, keys: &Keys, proceed: &dyn Fn() -> bool) -> Result<Vec<(String, u64)>> {
        let listed = fs::read_to_string(self.root.join(REKEY_LIST)).unwrap_or_default();
        let listed: HashSet<&str> = listed.lines().collect();
        let mut out = Vec::new();
        for (name, bytes) in self.rekey_files()? {
            if !proceed() {
                break;
            }
            let (path, id) = self.rekey_path(&name)?;
            if header_of(&path).is_ok_and(|h| listed.contains(list_line(&name, &h).as_str())) {
                continue;
            }
            let Ok(mut f) = File::open(&path) else { continue };
            if matches!(crypto::which_key(keys, &id, &mut f), Ok(Some((_, false)))) {
                out.push((name, bytes));
            }
        }
        Ok(out)
    }

    /// Prova di velocità sui documenti veri, per al massimo `budget` (il file in corso si interrompe).
    /// Non cambia nulla: i file di prova si cancellano.
    pub fn rekey_sample(&self, keys: &Keys, files: &[(String, u64)], budget: Duration, proceed: &dyn Fn() -> bool) -> Result<RekeySample> {
        let started = Instant::now();
        // costo fisso di un file (creazione, sincronizzazione, rilettura), con uno minuscolo
        let tiny = self.tmp_dir().join(format!("{}.part", new_uuid()));
        let tiny = Part { path: tiny, header: [0; FH_LEN] };
        let mut enc = Vec::new();
        crypto::encrypt_stream(keys.files_key(), "prova", &[0u8; 64][..], &mut enc)?;
        write_new_synced(&tiny.path, &enc)?;
        const TINY: u32 = 5;
        let t = Instant::now();
        for _ in 0..TINY {
            let src = File::open(&tiny.path)?;
            match self.rekey_part(keys.files_key(), keys.files_key(), "prova", src, &|| true, &|_| {}) {
                Ok(p) => self.sample_rename(&p)?,
                Err(Err(e)) => return Err(e),
                Err(Ok(_)) => {}
            }
        }
        let per_file = t.elapsed() / TINY;

        // dai più grandi: pesa il contenuto, e quelli piccoli li conta già il costo fisso
        // Quelli enormi in fondo: interrotti a metà danno una misura meno precisa.
        const HUGE: u64 = 64 * 1024 * 1024;
        let mut by_size: Vec<&(String, u64)> = files.iter().collect();
        by_size.sort_by_key(|f| (f.1 > HUGE, if f.1 > HUGE { f.1 } else { HUGE - f.1 }));
        let bytes = std::cell::Cell::new(0u64);
        let t = Instant::now();
        let mut done = 0u32;
        for (name, _) in by_size {
            if started.elapsed() >= budget || !proceed() {
                break;
            }
            let (path, id) = self.rekey_path(name)?;
            let Ok(mut src) = File::open(&path) else { continue };
            let Ok(Some((old, _))) = crypto::which_key(keys, &id, &mut src) else { continue };
            let in_time = || started.elapsed() < budget && proceed();
            match self.rekey_part(&old, keys.files_key(), &id, src, &in_time, &|n| bytes.set(bytes.get() + n)) {
                Ok(_) => done += 1,
                Err(Err(e)) => return Err(e),
                Err(Ok(_)) => {}
            }
        }
        let spent = t.elapsed().saturating_sub(per_file * done).as_secs_f64();
        let secs_per_byte = if bytes.get() == 0 { 0.0 } else { spent / bytes.get() as f64 };
        Ok(RekeySample { per_file, secs_per_byte })
    }

    /// Nella prova, al posto del `rename` vero.
    fn sample_rename(&self, p: &Part) -> Result<()> {
        let to = p.path.with_extension("prova.part");
        fs::rename(&p.path, &to)?;
        sync_dir(&self.tmp_dir())?;
        Ok(fs::remove_file(to)?)
    }
}
