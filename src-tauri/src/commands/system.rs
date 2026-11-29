//! Comandi delle Impostazioni: stato del backup, stato del registro, informazioni di sistema.

use super::*;
use crate::backup::{LastBackup, DB_FILE};
use crate::storage::IntegrityProblem;

/// Stato dei backup, per il riquadro in Impostazioni.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupStatusDto {
    /// Ultimo snapshot cifrato scritto dall'app (al blocco o ogni 30 minuti), in ms dal 1970.
    pub last_snapshot_ms: Option<u64>,
    /// Esito dell'ultimo backup notturno (`--backup-db`), se ne è mai girato uno.
    pub last_backup: Option<LastBackup>,
}

/// Esito dell'ultima verifica della catena del registro degli accessi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditStatusDto {
    pub ok: bool,
    pub message: Option<String>,
    pub checked_at_ms: u64,
    /// Eventi verificati (assente se la verifica non è arrivata in fondo).
    pub events: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemInfoDto {
    pub app_version: String,
    pub schema_version: u32,
    pub data_dir: String,
}

pub(super) fn now_ms() -> u64 {
    ms_since_epoch(std::time::SystemTime::now())
}

fn ms_since_epoch(t: std::time::SystemTime) -> u64 {
    t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

impl AppCore {
    fn data_dir(&self) -> &Path {
        self.db_path.parent().unwrap_or(Path::new("."))
    }

    pub fn backup_status(&self) -> Res<BackupStatusDto> {
        self.auth()?;
        let last_snapshot_ms = self
            .snapshot_dir
            .as_ref()
            .and_then(|d| fs::metadata(d.join(DB_FILE)).ok())
            .and_then(|m| m.modified().ok())
            .map(ms_since_epoch);
        Ok(BackupStatusDto { last_snapshot_ms, last_backup: LastBackup::read(self.data_dir()) })
    }

    /// Esito memorizzato dell'ultima verifica (fatta allo sblocco).
    pub fn audit_status(&self) -> Res<Option<AuditStatusDto>> {
        self.auth()?;
        Ok(self.audit_check.lock().unwrap_or_else(|e| e.into_inner()).clone())
    }

    /// Rifà la verifica della catena adesso.
    pub fn verify_audit_now(&self) -> Res<AuditStatusDto> {
        self.auth()?;
        {
            let g = self.lock_session();
            let s = g.as_ref().ok_or_else(CommandError::locked)?;
            self.audit_info(&s.db);
        }
        self.audit_status()?.ok_or_else(|| CommandError::new(ErrorCode::Internal, "Verifica non riuscita."))
    }

    pub fn system_info(&self) -> Res<SystemInfoDto> {
        let schema_version = self.with_db(|db| db.schema_version())?;
        Ok(SystemInfoDto {
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            schema_version,
            data_dir: self.data_dir().display().to_string(),
        })
    }

    /// Verifica completa: decifra ogni documento e lo confronta con il DB. Lunga (minuti
    /// con molti GB): una sola alla volta, insieme alla manutenzione, e si ferma se
    /// l'archivio viene bloccato. Non scrive nulla e non apre i documenti a nessuno.
    pub fn verify_archive(&self, mut progress: impl FnMut(u32, u32)) -> Res<IntegrityReportDto> {
        let _single = match self.maintenance_lock.try_lock() {
            Ok(g) => g,
            Err(std::sync::TryLockError::WouldBlock) => {
                return Err(CommandError::new(
                    ErrorCode::InvalidState,
                    "È già in corso una verifica o la manutenzione: riprova tra qualche minuto.",
                ));
            }
            Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
        };
        let _op = self.begin_op();
        let (keys, epoch) = self.op_session()?;
        let db = self.heavy_db(&keys)?;
        let r = self.storage.verify_all_checked(&db, &keys, &|| self.still_current(epoch), &mut progress)?;
        if r.interrupted {
            return Err(CommandError::locked());
        }
        let mut problems = Vec::with_capacity(r.problems.len());
        for (doc_id, problem) in &r.problems {
            let doc = db.get_document(doc_id)?;
            let patient = db.get_patient(&doc.patient_id)?;
            problems.push(IntegrityProblemDto {
                document_id: doc.id,
                patient_id: patient.id,
                patient_name: format!("{} {}", patient.last_name, patient.first_name),
                filename: doc.original_filename,
                in_trash: doc.deleted_at.is_some(),
                problem: match problem {
                    IntegrityProblem::Missing => "missing",
                    IntegrityProblem::Corrupted => "corrupted",
                    IntegrityProblem::Mismatch => "mismatch",
                },
            });
        }
        Ok(IntegrityReportDto {
            checked: r.checked,
            bytes: r.bytes,
            problems,
            orphans: r.orphans,
            quarantined: self.storage.list_quarantine()?.len() as u32,
        })
    }

    pub fn list_quarantine(&self) -> Res<Vec<QuarantinedDto>> {
        let keys = self.auth()?;
        let mut out = Vec::new();
        for q in self.storage.list_quarantine()? {
            let head = self.storage.quarantined_head(&keys, &q.name)?;
            out.push(QuarantinedDto {
                kind: head.as_deref().and_then(crate::preview::sniff_ext).map(str::to_string),
                readable: head.is_some(),
                name: q.name,
                encrypted_bytes: q.encrypted_bytes,
                modified_ms: q.modified.map(ms_since_epoch),
            });
        }
        Ok(out)
    }

    /// Anteprima di un file in quarantena: byte da mostrare (TIFF e DICOM convertiti in PNG).
    /// Registra OPEN_FILE con `from_quarantine=1`.
    pub fn open_quarantined(&self, name: &str) -> Res<Zeroizing<Vec<u8>>> {
        let _op = self.begin_op();
        let keys = self.auth()?;
        let bytes = self.storage.open_quarantined(&keys, name, self.viewer_limit)?;
        let id = name.get(..36).unwrap_or_default().to_string();
        self.with_db(|db| db.log_audit("OPEN_FILE", Some(&id), Some("from_quarantine=1")))?;
        match crate::preview::conversion_for("application/octet-stream", &bytes) {
            Some(kind) => crate::preview::to_png(kind, &bytes)
                .map(Zeroizing::new)
                .map_err(|_| CommandError::new(ErrorCode::Corrupted, "Anteprima non disponibile per questo file.")),
            None => Ok(bytes),
        }
    }

    /// Rimette un file in quarantena nella scheda di un paziente. Se il nome non ha
    /// estensione si aggiunge quella riconosciuta dal contenuto.
    pub fn restore_quarantined(&self, name: &str, patient_id: &str, filename: &str, category: &str) -> Res<String> {
        let _op = self.begin_op();
        let (keys, _) = self.op_session()?;
        let filename = filename.trim();
        if filename.is_empty() {
            return Err(CommandError::invalid("Scrivi un nome per il documento."));
        }
        check_len(filename, 200)?;
        let mut filename = filename.to_string();
        if !filename.contains('.') {
            if let Some(ext) = self.storage.quarantined_head(&keys, name)?.as_deref().and_then(crate::preview::sniff_ext) {
                filename = format!("{filename}.{ext}");
            }
        }
        let mime = mime_for(&filename);
        let db = self.heavy_db(&keys)?;
        Ok(self.storage.restore_quarantined(&db, &keys, name, patient_id, &filename, mime, category)?)
    }

    /// ZIP dei log diagnostici (senza dati dei pazienti) per l'assistenza.
    pub fn export_logs(&self, dest: &Path) -> Res<u32> {
        self.auth()?;
        check_export_dest(&self.vault_dir, dest, "zip")?;
        let dir = self.data_dir().join(crate::logging::LOGS_DIR);
        let io_err = |_| CommandError::new(ErrorCode::IoError, "Non è stato possibile creare lo ZIP dei log.");
        let mut files: Vec<PathBuf> = match fs::read_dir(&dir) {
            Ok(rd) => rd.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect(),
            Err(_) => Vec::new(),
        };
        files.sort();
        let out = File::options().write(true).create_new(true).open(dest).map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                CommandError::new(ErrorCode::AlreadyExists, "Il file di destinazione esiste già.")
            } else {
                io_err(e)
            }
        })?;
        let result = (|| -> std::io::Result<u32> {
            let mut zip = zip::ZipWriter::new(std::io::BufWriter::new(out));
            let opts = zip::write::FileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            for p in &files {
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                zip.start_file(name, opts)?;
                std::io::copy(&mut File::open(p)?, &mut zip)?;
            }
            let w = zip.finish()?;
            w.into_inner().map_err(|e| e.into_error())?.sync_all()?;
            Ok(files.len() as u32)
        })();
        result.map_err(|e| {
            let _ = fs::remove_file(dest);
            io_err(e)
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrityProblemDto {
    pub document_id: String,
    pub patient_id: String,
    pub patient_name: String,
    pub filename: String,
    pub in_trash: bool,
    /// `missing`, `corrupted` o `mismatch`.
    pub problem: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrityReportDto {
    pub checked: u32,
    pub bytes: u64,
    pub problems: Vec<IntegrityProblemDto>,
    /// File senza riga ancora nella cartella dell'archivio (la manutenzione li sposta in quarantena).
    pub orphans: u32,
    pub quarantined: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuarantinedDto {
    pub name: String,
    pub encrypted_bytes: u64,
    pub modified_ms: Option<u64>,
    /// Estensione riconosciuta dal contenuto (`jpg`, `pdf`, `dcm`…), se riconosciuta.
    pub kind: Option<String>,
    /// `false` se non si decifra con questo archivio.
    pub readable: bool,
}
