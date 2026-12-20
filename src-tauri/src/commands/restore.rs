//! Ripristino e verifica di una copia dell'archivio: la cartella del backup notturno
//! (`MedNagement-backup`, o quella che la contiene) oppure lo ZIP completo fatto dalle
//! Impostazioni o prima di disinstallare.
//!
//! In entrambi i casi la copia si prepara in `<dati>/ripristino-in-corso/`, la si apre con
//! la password come farebbe l'app (verifica del registro e migrazione allo schema attuale
//! comprese) e si contano schede e documenti. La verifica si ferma qui e cancella la cartella
//! di lavoro. Il ripristino poi mette da parte l'archivio attuale in
//! `<dati>/archivio-sostituito-<data>/` (non lo cancella mai) e al suo posto mette la copia.
//! Se qualcosa va storto a metà, l'archivio attuale torna al suo posto.

use super::*;
use crate::backup::{BACKUP_FOLDER, CHECKPOINT_FILE, DB_FILE, QUARANTINE_DIR, STAGING_DIR, VAULT_DIR};
use std::io::Read;

const WORK_DIR: &str = "ripristino-in-corso";

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "RestoreReport")]
#[serde(rename_all = "camelCase")]
pub struct RestoreReportDto {
    /// Schede fuori dal cestino.
    pub patients: u32,
    /// Documenti (cestino compreso).
    pub documents: u32,
    /// Documenti senza il loro file nella copia.
    pub missing_files: u32,
    /// Documenti il cui file c'è ma non si apre o non coincide (copia rovinata).
    pub damaged_files: u32,
    /// Il registro degli accessi della copia è integro.
    pub audit_ok: bool,
    /// Solo dopo un ripristino: cartella (nome, dentro quella dei dati) con l'archivio sostituito.
    pub set_aside: Option<String>,
}

fn invalid_copy() -> CommandError {
    CommandError::invalid("Non sembra una copia di MedNagement: mancano il database o le chiavi dell'archivio.")
}

fn io(msg: &str) -> CommandError {
    CommandError::new(ErrorCode::IoError, msg)
}

/// Solo i file che servono: `gestionale.db`, i file diretti di `vault/` (chiavi, checkpoint,
/// documenti) e quelli di `vault/quarantine/` (documenti senza riga, a volte gli unici
/// originali). Nessun'altra sottocartella, niente altro.
fn wanted(rel: &Path) -> bool {
    let parts: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    match parts.as_slice() {
        [f] => f == DB_FILE,
        [d, f] => d == VAULT_DIR && !f.is_empty(),
        [d, q, f] => d == VAULT_DIR && q == QUARANTINE_DIR && f.ends_with(".enc"),
        _ => false,
    }
}

/// I file diretti di `from` in `to` (che esiste già).
fn copy_files(from: &Path, to: &Path) -> Res<()> {
    let rd = fs::read_dir(from).map_err(|_| invalid_copy())?;
    for e in rd.flatten() {
        if e.file_type().is_ok_and(|t| t.is_file()) {
            fs::copy(e.path(), to.join(e.file_name())).map_err(|_| io("Un file della copia non è leggibile."))?;
        }
    }
    Ok(())
}

fn copy_folder(src: &Path, work: &Path) -> Res<()> {
    fs::copy(src.join(DB_FILE), work.join(DB_FILE)).map_err(|_| io("Database della copia non leggibile."))?;
    copy_files(&src.join(VAULT_DIR), &work.join(VAULT_DIR))?;
    let quarantine = src.join(VAULT_DIR).join(QUARANTINE_DIR);
    if quarantine.is_dir() {
        let dest = work.join(VAULT_DIR).join(QUARANTINE_DIR);
        fs::create_dir_all(&dest).map_err(|_| io("Cartella di lavoro non scrivibile."))?;
        copy_files(&quarantine, &dest)?;
    }
    Ok(())
}

fn extract_zip(src: &Path, work: &Path) -> Res<()> {
    let file = File::open(src).map_err(|_| io("File ZIP non leggibile."))?;
    let mut zip = zip::ZipArchive::new(BufReader::new(file)).map_err(|_| CommandError::invalid("Il file non è uno ZIP valido."))?;
    for i in 0..zip.len() {
        let mut e = zip.by_index(i).map_err(|_| CommandError::new(ErrorCode::Corrupted, "Lo ZIP è danneggiato."))?;
        // nome sicuro (niente "..", niente percorsi assoluti) e tra quelli attesi
        let Some(rel) = e.enclosed_name().map(|p| p.to_path_buf()) else { continue };
        if e.is_dir() || !wanted(&rel) {
            continue;
        }
        let dest = work.join(&rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|_| io("Cartella di lavoro non scrivibile."))?;
        }
        let mut out = File::create(&dest).map_err(|_| io("Cartella di lavoro non scrivibile."))?;
        let mut buf = vec![0u8; 1 << 20];
        loop {
            let n = e.read(&mut buf).map_err(|_| CommandError::new(ErrorCode::Corrupted, "Lo ZIP è danneggiato."))?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(|_| io("Spazio su disco insufficiente per il ripristino?"))?;
        }
        out.sync_all().map_err(|_| io("Cartella di lavoro non scrivibile."))?;
    }
    Ok(())
}

/// `<dati>/archivio-sostituito-AAAA-MM-GG_HH-MM-SS` (UTC), mai uno già esistente.
fn aside_dir(data: &Path) -> PathBuf {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let stamp = crate::backup::utc_stamp(secs);
    let mut p = data.join(format!("archivio-sostituito-{stamp}"));
    let mut n = 2;
    while p.exists() {
        p = data.join(format!("archivio-sostituito-{stamp}-{n}"));
        n += 1;
    }
    p
}

impl AppCore {
    /// Copia `source` nella cartella di lavoro e la apre con la password. Restituisce il
    /// resoconto; la cartella di lavoro resta (la toglie il chiamante).
    fn prepare_copy(&self, source: &Path, password: &str) -> Res<(PathBuf, RestoreReportDto)> {
        let work = self.data_dir().join(WORK_DIR);
        let _ = fs::remove_dir_all(&work); // resti di un tentativo interrotto
        fs::create_dir_all(work.join(VAULT_DIR)).map_err(|_| io("Cartella di lavoro non scrivibile."))?;
        let result = (|| -> Res<RestoreReportDto> {
            if source.is_dir() {
                // la cartella scelta può essere quella del backup o quella che la contiene
                let inner = source.join(BACKUP_FOLDER);
                let src = if inner.join(DB_FILE).is_file() { inner } else { source.to_path_buf() };
                if !src.join(DB_FILE).is_file() || !src.join(VAULT_DIR).join("vault.meta").is_file() {
                    return Err(invalid_copy());
                }
                if fs::canonicalize(&src).ok() == fs::canonicalize(self.data_dir()).ok() {
                    return Err(CommandError::invalid("Questa è la cartella dei dati in uso, non una copia."));
                }
                copy_folder(&src, &work)?;
            } else if source.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
                extract_zip(source, &work)?;
            } else {
                return Err(CommandError::invalid("Scegli la cartella del backup o un file ZIP di MedNagement."));
            }
            if !work.join(DB_FILE).is_file() || !work.join(VAULT_DIR).join("vault.meta").is_file() {
                return Err(invalid_copy());
            }
            // il checkpoint del registro sta anche accanto al database nel backup notturno
            if !work.join(VAULT_DIR).join(CHECKPOINT_FILE).exists() {
                let beside = source.join(BACKUP_FOLDER).join(CHECKPOINT_FILE);
                let _ = fs::copy(beside, work.join(VAULT_DIR).join(CHECKPOINT_FILE));
            }
            self.inspect_copy(&work, password)
        })();
        match result {
            Ok(r) => Ok((work, r)),
            Err(e) => {
                let _ = fs::remove_dir_all(&work);
                Err(e)
            }
        }
    }

    /// Apre la copia come l'app (stesso limite ai tentativi di password) e conta.
    fn inspect_copy(&self, work: &Path, password: &str) -> Res<RestoreReportDto> {
        self.lock_throttle().check()?;
        // conta solo il limite ai tentativi di questo computer, non quello salvato nella copia
        // (uno ZIP contiene tutto `vault/`): potrebbe rifiutare anche la password giusta
        let _ = fs::remove_file(work.join(VAULT_DIR).join(THROTTLE_FILE));
        let c = AppCore::new(&work.join(VAULT_DIR), &work.join(DB_FILE), Duration::from_secs(600))?;
        let info = match c.unlock(password) {
            Ok(info) => {
                self.lock_throttle().reset();
                info
            }
            Err(e) if e.code == ErrorCode::WrongPassword => {
                self.lock_throttle().fail();
                return Err(CommandError::new(
                    ErrorCode::WrongPassword,
                    "Password errata per questa copia: serve la password che l'archivio aveva quando è stata fatta.",
                ));
            }
            Err(e) => return Err(e),
        };
        let counts = (|| -> Res<(u32, u32, u32, u32)> {
            let g = c.lock_session();
            let s = g.as_ref().ok_or_else(CommandError::locked)?;
            let (_, patients) = s.db.list_patients(crate::db::PatientSort::Name, 1, 0)?;
            let documents = s.db.all_documents()?.len() as u32;
            // ogni documento si decifra davvero: un file presente ma rovinato (disco del backup
            // che si guasta) si scopre qui, non quando qualcuno prova ad aprirlo
            let r = c.storage.verify_all_checked(&s.db, &s.keys, &|| true, &mut |_, _| {})?;
            let missing = r.problems.iter().filter(|(_, p)| matches!(p, crate::storage::IntegrityProblem::Missing)).count() as u32;
            let damaged = r.problems.len() as u32 - missing;
            Ok((patients, documents, missing, damaged))
        })();
        let _ = c.lock(); // checkpoint coerente con il database (eventualmente migrato)
        let (patients, documents, missing_files, damaged_files) = counts?;
        // file lasciati dall'apertura di prova
        let _ = fs::remove_file(work.join(VAULT_DIR).join(THROTTLE_FILE));
        Ok(RestoreReportDto { patients, documents, missing_files, damaged_files, audit_ok: info.audit_ok, set_aside: None })
    }

    /// Controlla che una copia si riapra davvero, senza toccare l'archivio in uso.
    pub fn verify_backup(&self, source: &Path, password: &str) -> Res<RestoreReportDto> {
        let _op = self.begin_op();
        let _serial = self.serialize_auth(); // tentativi di password contati come quelli dello sblocco
        let (work, report) = self.prepare_copy(source, password)?;
        let _ = fs::remove_dir_all(work);
        tracing::info!(patients = report.patients, documents = report.documents, "copia verificata");
        Ok(report)
    }

    /// Sostituisce l'archivio con la copia (l'attuale finisce da parte). Solo ad archivio
    /// bloccato: si fa dalla schermata della password. Poi si sblocca con la password della copia.
    pub fn restore_backup(&self, source: &Path, password: &str) -> Res<RestoreReportDto> {
        // per tutta la sostituzione: uno sblocco nel mezzo aprirebbe un archivio a metà
        let _serial = self.serialize_auth();
        if self.keystore.is_unlocked() {
            return Err(CommandError::new(ErrorCode::InvalidState, "Blocca l'archivio prima di ripristinare una copia."));
        }
        let _op = self.begin_op();
        self.close_session_logged("restore");
        let (work, mut report) = self.prepare_copy(source, password)?;
        let data = self.data_dir().to_path_buf();

        // 1. l'archivio attuale da parte (database, copie pre-migrazione, vault, snapshot)
        let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
        let aside = aside_dir(&data);
        let mut current: Vec<PathBuf> = vec![data.join(VAULT_DIR), data.join(STAGING_DIR)];
        if let Ok(rd) = fs::read_dir(&data) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name == DB_FILE || name.starts_with(&format!("{DB_FILE}-")) || name.starts_with(&format!("{DB_FILE}.pre-v")) {
                    current.push(e.path());
                }
            }
        }
        let rollback = |moved: &[(PathBuf, PathBuf)]| {
            for (from, to) in moved.iter().rev() {
                let _ = fs::rename(to, from);
            }
        };
        // un archivio vero ha il database o le chiavi; la sola cartella vault/ vuota la crea l'app
        let had_archive = data.join(DB_FILE).exists() || data.join(VAULT_DIR).join("vault.meta").exists();
        if current.iter().any(|p| p.exists()) {
            fs::create_dir_all(&aside).map_err(|_| io("Non è stato possibile mettere da parte l'archivio attuale."))?;
            for p in current.into_iter().filter(|p| p.exists()) {
                let to = aside.join(p.file_name().unwrap_or_default());
                if fs::rename(&p, &to).is_err() {
                    rollback(&moved);
                    let _ = fs::remove_dir(&aside);
                    let _ = fs::remove_dir_all(&work);
                    return Err(io("Un file dell'archivio attuale è in uso: chiudi gli altri programmi e riprova."));
                }
                moved.push((p, to));
            }
        }

        // 2. la copia al suo posto
        let installed = fs::rename(work.join(DB_FILE), data.join(DB_FILE))
            .and_then(|_| fs::rename(work.join(VAULT_DIR), data.join(VAULT_DIR)));
        if installed.is_err() {
            let _ = fs::remove_file(data.join(DB_FILE));
            let _ = fs::rename(data.join(VAULT_DIR), work.join(VAULT_DIR));
            rollback(&moved);
            let _ = fs::remove_dir(&aside);
            let _ = fs::remove_dir_all(&work);
            return Err(io("Ripristino non riuscito: l'archivio attuale è rimasto com'era."));
        }
        let _ = fs::remove_dir_all(&work);
        // cartelle di lavoro del vault (tmp, quarantena, purging)
        let _ = Storage::open(&self.vault_dir);
        if had_archive {
            report.set_aside = aside.file_name().map(|n| n.to_string_lossy().into_owned());
        } else {
            let _ = fs::remove_dir_all(&aside); // solo cartelle vuote create all'avvio
        }
        tracing::info!(patients = report.patients, documents = report.documents, set_aside = had_archive, "archivio ripristinato da una copia");
        Ok(report)
    }
}
