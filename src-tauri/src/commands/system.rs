//! Comandi delle Impostazioni: stato del backup, stato del registro, informazioni di sistema.

use super::*;
use crate::backup::{LastBackup, DB_FILE};
use crate::storage::IntegrityProblem;

/// Stato dei backup, per il riquadro in Impostazioni.
#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "BackupStatus")]
#[serde(rename_all = "camelCase")]
pub struct BackupStatusDto {
    /// Ultimo snapshot cifrato scritto dall'app (al blocco o ogni 30 minuti), in ms dal 1970.
    pub last_snapshot_ms: Option<u64>,
    /// Esito dell'ultimo backup notturno (`--backup-db`), se ne è mai girato uno.
    pub last_backup: Option<LastBackup>,
}

/// Esito dell'ultima verifica della catena del registro degli accessi.
#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "AuditStatus")]
#[serde(rename_all = "camelCase")]
pub struct AuditStatusDto {
    pub ok: bool,
    pub message: Option<String>,
    pub checked_at_ms: u64,
    /// Righe del registro (assente se la verifica non è arrivata in fondo).
    pub events: Option<u64>,
    /// `true`: controllo completo di tutte le righe; `false`: solo le nuove dopo il checkpoint.
    pub full: bool,
    /// Ultimo controllo completo riuscito, in ms dal 1970.
    pub full_check_at_ms: Option<u64>,
}

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "SystemInfo")]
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
    /// Cartella dei dati: quella che contiene `vault/` e `gestionale.db`.
    pub(super) fn data_dir(&self) -> &Path {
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
        let copies = self.copied_checkpoints();
        {
            let g = self.lock_session();
            let s = g.as_ref().ok_or_else(CommandError::locked)?;
            // "Verifica ora": sempre completo
            if self.audit_info_with(&s.db, true).audit_ok
                && let Some(alert) = self.compare_with_copies(&s.db, &copies)?
            {
                self.remember_audit_check(&s.db, &alert, None, true);
            }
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
        let (keys, epoch) = self.op_session()?;
        let filename = filename.trim();
        if filename.is_empty() {
            return Err(CommandError::invalid("Scrivi un nome per il documento."));
        }
        check_len(filename, 200)?;
        let mut filename = filename.to_string();
        if !filename.contains('.')
            && let Some(ext) = self.storage.quarantined_head(&keys, name)?.as_deref().and_then(crate::preview::sniff_ext)
        {
            filename = format!("{filename}.{ext}");
        }
        let mime = mime_for(&filename);
        let db = self.heavy_db(&keys)?;
        Ok(self.storage.restore_quarantined(&db, &keys, name, patient_id, &filename, mime, category, &|| {
            self.still_current(epoch)
        })?)
    }

    /// ZIP dei log diagnostici (senza dati dei pazienti) per l'assistenza.
    pub fn export_logs(&self, dest: &Path) -> Res<u32> {
        self.auth()?;
        check_export_dest(self.data_dir(), dest, "zip")?;
        let dir = self.data_dir().join(crate::logging::LOGS_DIR);
        let io_err = |_: ()| CommandError::new(ErrorCode::IoError, "Non è stato possibile creare lo ZIP dei log.");
        let mut files: Vec<PathBuf> = match fs::read_dir(&dir) {
            Ok(rd) => rd.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect(),
            Err(_) => Vec::new(),
        };
        files.sort();
        self.storage.zip_plain_files(&files, dest).map_err(|e| match e {
            StorageError::DestinationExists => CommandError::from(e),
            _ => io_err(()),
        })
    }
}

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "IntegrityProblem")]
#[serde(rename_all = "camelCase")]
pub struct IntegrityProblemDto {
    pub document_id: String,
    pub patient_id: String,
    pub patient_name: String,
    pub filename: String,
    pub in_trash: bool,
    /// `missing`, `corrupted` o `mismatch`.
    #[ts(as = "crate::commands::ts_types::IntegrityProblemKind")]
    pub problem: &'static str,
}

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "IntegrityReport")]
#[serde(rename_all = "camelCase")]
pub struct IntegrityReportDto {
    pub checked: u32,
    pub bytes: u64,
    pub problems: Vec<IntegrityProblemDto>,
    /// File senza riga ancora nella cartella dell'archivio (la manutenzione li sposta in quarantena).
    pub orphans: u32,
    pub quarantined: u32,
}

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "QuarantinedFile")]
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

/// Spazio libero (byte) sul disco di `dir`, per chi scrive lì (quote comprese). `None` se la
/// cartella non è raggiungibile o il sistema non lo dice.
#[cfg(windows)]
pub(super) fn free_space(dir: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    if !dir.is_dir() {
        return None;
    }
    let wide = dir_for_free_space(dir).encode_wide().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let mut available: u64 = 0;
    // SAFETY: percorso terminato da zero; gli altri puntatori possono essere nulli.
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut available, std::ptr::null_mut(), std::ptr::null_mut()) };
    (ok != 0).then_some(available)
}

/// Percorso per `GetDiskFreeSpaceExW`, che con un percorso di rete (`\\nas\backup`) vuole la
/// barra finale: senza, lo spazio libero di un backup su NAS non si legge. Una barra in più non
/// cambia nulla per le cartelle locali.
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn dir_for_free_space(dir: &Path) -> std::ffi::OsString {
    let mut s = dir.as_os_str().to_owned();
    if !s.to_string_lossy().ends_with(['\\', '/']) {
        s.push("\\");
    }
    s
}

#[cfg(not(windows))]
pub(super) fn free_space(_dir: &Path) -> Option<u64> {
    None
}

impl AppCore {
    /// Pagina "Statistiche": conteggi del DB e spazio libero sul disco del backup. Solo
    /// numeri anonimi: niente voce nel registro degli accessi.
    pub fn get_stats(&self) -> Res<StatsReportDto> {
        let s = self.with_db(|db| db.stats())?;
        let backup = self.active_backup_folder();
        Ok(StatsReportDto {
            archive_bytes: s.archive_bytes,
            trash_bytes: s.trash_bytes,
            backup_configured: backup.is_some(),
            backup_free_bytes: backup.as_deref().and_then(free_space),
            active_patients: s.active_patients,
            trashed_patients: s.trashed_patients,
            active_documents: s.active_documents,
            trashed_documents: s.trashed_documents,
            pending_recalls: s.pending_recalls,
            new_patients_by_month: s.new_patients_by_month.into_iter().map(Into::into).collect(),
            visits_by_month: s.visits_by_month.into_iter().map(Into::into).collect(),
        })
    }
}
