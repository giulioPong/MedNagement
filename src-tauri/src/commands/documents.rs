//! Comandi sui documenti: metadati sulla connessione di sessione, operazioni pesanti
//! (upload, viewer, export, manutenzione) su una connessione propria.

use super::*;
use std::cell::Cell;
use std::io::Read;

/// Ogni quanti byte letti l'upload ricontrolla che la sessione sia ancora aperta.
const UPLOAD_CHECK_EVERY: u64 = 8 * 1024 * 1024;

/// Sorgente dell'upload: impone un tetto ai byte letti DAVVERO (il file può crescere dopo
/// il controllo della dimensione) e ogni `UPLOAD_CHECK_EVERY` verifica la sessione. Il
/// motivo dell'interruzione finisce in `stop`, perché l'errore di I/O lo perde.
struct GuardedReader<'a, R> {
    inner: R,
    read: u64,
    limit: u64,
    next_check: u64,
    alive: &'a dyn Fn() -> bool,
    stop: &'a Cell<Option<ErrorCode>>,
}

impl<R: Read> Read for GuardedReader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.read >= self.next_check {
            if !(self.alive)() {
                self.stop.set(Some(ErrorCode::Locked));
                return Err(std::io::Error::other("archivio bloccato durante l'import"));
            }
            self.next_check = self.read + UPLOAD_CHECK_EVERY;
        }
        let n = self.inner.read(buf)?;
        self.read += n as u64;
        if self.read > self.limit {
            self.stop.set(Some(ErrorCode::TooLarge));
            return Err(std::io::Error::other("limite di dimensione superato"));
        }
        Ok(n)
    }
}

impl AppCore {
    pub fn list_documents(&self, patient_id: &str, tag: Option<&str>) -> Res<Vec<DocumentDto>> {
        let docs = self.with_db(|db| db.list_documents(patient_id, tag))?;
        Ok(docs.into_iter().map(Into::into).collect())
    }
    pub fn delete_document(&self, id: &str) -> Res<()> {
        self.with_db(|db| db.soft_delete_document(id))
    }
    pub fn restore_document(&self, id: &str) -> Res<()> {
        self.with_db(|db| db.restore_document(id))
    }
    pub fn reassign_document(&self, doc_id: &str, new_patient_id: &str) -> Res<()> {
        self.with_db(|db| db.reassign_document(doc_id, new_patient_id))
    }
    pub fn update_document_category(&self, doc_id: &str, category: &str) -> Res<()> {
        self.with_db(|db| db.update_document_category(doc_id, category))
    }

    pub fn list_trash(&self) -> Res<TrashDto> {
        let t = self.list_db("trash", |db| db.list_trash(), |t| t.patients.is_empty() && t.documents.is_empty())?;
        Ok(TrashDto {
            patients: t
                .patients
                .into_iter()
                .map(|p| TrashedPatientDto {
                    id: p.id, first_name: p.first_name, last_name: p.last_name, birth_date: p.birth_date,
                    fiscal_code: p.fiscal_code, deleted_at: p.deleted_at, documents: p.documents,
                })
                .collect(),
            documents: t
                .documents
                .into_iter()
                .map(|d| TrashedDocumentDto {
                    document: d.doc.into(),
                    patient_first_name: d.patient_first_name,
                    patient_last_name: d.patient_last_name,
                })
                .collect(),
        })
    }

    // ───── operazioni pesanti ─────

    /// Importa file e cartelle (percorsi scelti dall'utente, mai contenuti via IPC). Un errore
    /// su un file non ferma gli altri: finisce in `failed`. Collegamenti simbolici e file del
    /// vault vengono ignorati e segnalati. `on_progress(fatti, totali)` dopo ogni file.
    pub fn upload_documents(
        &self,
        patient_id: &str,
        items: &[UploadItem],
        mut on_progress: impl FnMut(usize, usize),
    ) -> Res<UploadReport> {
        let _op = self.begin_op();
        let (keys, epoch) = self.op_session()?;
        let db = self.heavy_db(&keys)?;
        let mut report = UploadReport::default();
        // ogni file prende la categoria del suo elemento (una cartella la dà a tutto il contenuto)
        let mut files: Vec<(PathBuf, &str)> = Vec::new();
        for item in items {
            for f in self.collect_files(std::slice::from_ref(&item.path), &mut report.failed)? {
                files.push((f, item.category.as_str()));
            }
        }
        let total = files.len();
        let total_bytes: u64 = files.iter().filter_map(|(p, _)| fs::metadata(p).ok()).map(|m| m.len()).sum();
        if total_bytes > MAX_UPLOAD_BATCH_BYTES {
            return Err(CommandError::new(ErrorCode::TooLarge, "Import troppo grande (massimo 20 GB per operazione): dividilo in più parti."));
        }
        let mut budget = MAX_UPLOAD_BATCH_BYTES;

        for (i, (path, category_tag)) in files.iter().enumerate() {
            let name = display_name(path);
            let session = self.auth().and_then(|_| if self.still_current(epoch) { Ok(()) } else { Err(CommandError::locked()) });
            if let Err(e) = session {
                // archivio bloccato a metà: i file restanti non vengono importati
                for (rest, _) in &files[i..] {
                    report.failed.push(UploadFailure { name: display_name(rest), code: e.code, message: e.message.clone() });
                }
                break;
            }
            match self.upload_one(&db, &keys, patient_id, path, &name, category_tag, epoch, &mut budget) {
                Ok(id) => report.uploaded.push(UploadedDto { id, name }),
                Err(e) => report.failed.push(UploadFailure { name, code: e.code, message: e.message }),
            }
            on_progress(i + 1, total);
        }
        Ok(report)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn upload_one(
        &self, db: &Db, keys: &Keys, patient_id: &str, path: &Path, name: &str, tag: &str,
        epoch: u64, budget: &mut u64,
    ) -> Res<String> {
        let file = File::open(path).map_err(|_| CommandError::new(ErrorCode::IoError, "File non leggibile."))?;
        let len = file.metadata().map_err(|_| CommandError::new(ErrorCode::IoError, "File non leggibile."))?.len();
        if len > MAX_UPLOAD_FILE_BYTES {
            return Err(CommandError::new(ErrorCode::TooLarge, "File troppo grande (massimo 4 GB)."));
        }
        let mime = match mime_for(name) {
            // senza estensione riconosciuta (es. DICOM "IM0001" dei sensori): si guarda il contenuto
            "application/octet-stream" => sniff_mime(path).unwrap_or("application/octet-stream"),
            m => m,
        };
        let req = UploadRequest { patient_id, original_filename: name, mime_type: mime, category_tag: tag };
        let stop = Cell::new(None);
        let alive = || self.still_current(epoch);
        let mut reader = GuardedReader {
            inner: BufReader::new(file),
            read: 0,
            limit: MAX_UPLOAD_FILE_BYTES.min(*budget),
            next_check: 0,
            alive: &alive,
            stop: &stop,
        };
        let r = self.storage.upload_document(db, keys, &req, &mut reader);
        *budget = budget.saturating_sub(reader.read);
        r.map_err(|e| match stop.get() {
            Some(ErrorCode::Locked) => CommandError::locked(),
            Some(ErrorCode::TooLarge) => CommandError::new(
                ErrorCode::TooLarge,
                "File troppo grande, cresciuto durante l'import o oltre il limite dell'operazione.",
            ),
            _ => e.into(),
        })
    }

    pub(super) fn collect_files(&self, paths: &[String], failures: &mut Vec<UploadFailure>) -> Res<Vec<PathBuf>> {
        let vault = fs::canonicalize(&self.vault_dir).ok();
        let mut out = Vec::new();
        for p in paths {
            self.walk(Path::new(p), 0, &vault, &mut out, failures)?;
        }
        Ok(out)
    }

    pub(super) fn walk(&self, path: &Path, depth: usize, vault: &Option<PathBuf>, out: &mut Vec<PathBuf>, failures: &mut Vec<UploadFailure>) -> Res<()> {
        let name = display_name(path);
        let mut fail = |code: ErrorCode, msg: &str| failures.push(UploadFailure { name: name.clone(), code, message: msg.to_string() });
        let meta = match fs::symlink_metadata(path) {
            Ok(m) => m,
            Err(_) => {
                fail(ErrorCode::NotFound, "File o cartella non trovati.");
                return Ok(());
            }
        };
        if meta.file_type().is_symlink() {
            fail(ErrorCode::InvalidInput, "Collegamento simbolico ignorato.");
            return Ok(());
        }
        if let (Some(v), Ok(c)) = (vault, fs::canonicalize(path))
            && c.starts_with(v)
        {
            fail(ErrorCode::InvalidInput, "File dell'archivio ignorato.");
            return Ok(());
        }
        if meta.is_dir() {
            if depth >= MAX_DIR_DEPTH {
                fail(ErrorCode::InvalidInput, "Cartella troppo annidata: ignorata.");
                return Ok(());
            }
            let mut children: Vec<PathBuf> = Vec::new();
            let mut unreadable = 0usize;
            match fs::read_dir(path) {
                Ok(rd) => {
                    for e in rd {
                        match e {
                            Ok(e) => children.push(e.path()),
                            Err(_) => unreadable += 1,
                        }
                    }
                }
                Err(_) => {
                    fail(ErrorCode::IoError, "Cartella non leggibile.");
                    return Ok(());
                }
            }
            if unreadable > 0 {
                // la cartella si importa comunque, ma va detto che qualcosa è rimasto fuori
                fail(ErrorCode::IoError, &format!("{unreadable} elementi della cartella non leggibili: non importati."));
            }
            children.sort();
            for child in children {
                if is_ignored_child(&display_name(&child)) {
                    continue;
                }
                self.walk(&child, depth + 1, vault, out, failures)?;
            }
        } else if meta.is_file() {
            if out.len() >= MAX_FILES_PER_UPLOAD {
                return Err(CommandError::invalid("Troppi file in una sola operazione (massimo 5000)."));
            }
            out.push(path.to_path_buf());
        } else {
            fail(ErrorCode::InvalidInput, "Elemento non supportato (né file né cartella): ignorato.");
        }
        Ok(())
    }

    /// Viewer: decifra in RAM (limite `viewer_limit`), registra OPEN_FILE.
    pub fn open_document(&self, id: &str) -> Res<(DocumentDto, Zeroizing<Vec<u8>>)> {
        let _op = self.begin_op();
        let (keys, epoch) = self.op_session()?;
        let db = self.heavy_db(&keys)?;
        let (rec, bytes) =
            self.storage.open_document_checked(&db, &keys, id, self.viewer_limit, &|| self.still_current(epoch))?;
        // TIFF e DICOM: la WebView non li mostra, si convertono in PNG (vedi `preview`)
        let Some(kind) = crate::preview::conversion_for(&rec.mime_type, &bytes) else {
            if rec.mime_type == "application/octet-stream" {
                return Err(CommandError::new(
                    ErrorCode::InvalidInput,
                    "Anteprima non disponibile per questo tipo di file. Per aprirlo con un altro programma scaricalo dalla scheda.",
                ));
            }
            return Ok((rec.into(), bytes));
        };
        let png = crate::preview::to_png(kind, &bytes).map_err(|e| match e {
            crate::preview::PreviewError::TooLarge => CommandError::new(
                ErrorCode::TooLarge,
                "Immagine troppo grande per l'anteprima. Per aprirla con un altro programma usa “Esporta in ZIP”.",
            ),
            crate::preview::PreviewError::Unsupported => CommandError::new(
                ErrorCode::Corrupted,
                "Anteprima non disponibile: il file usa una variante del formato che l'app non sa leggere. Per aprirlo con il programma della radiografia usa “Esporta in ZIP”.",
            ),
        })?;
        drop(bytes); // azzerato subito: serve solo il PNG
        let mut dto: DocumentDto = rec.into();
        dto.mime_type = "image/png".into();
        Ok((dto, Zeroizing::new(png)))
    }

    /// Scarica in CHIARO un solo documento nel percorso scelto (fuori dal vault, file nuovo).
    pub fn export_document(&self, id: &str, dest: &Path) -> Res<u64> {
        let _op = self.begin_op();
        let (keys, epoch) = self.op_session()?;
        check_plain_dest(self.data_dir(), dest)?;
        let db = self.heavy_db(&keys)?;
        Ok(self.storage.export_document(&db, &keys, id, dest, &|| self.still_current(epoch))?)
    }

    /// Esporta in CHIARO. La destinazione deve essere un `.zip` in una cartella esistente e
    /// non dentro il vault (finirebbe nel raggio del backup).
    pub fn export_patient_zip(&self, patient_id: &str, dest: &Path) -> Res<ExportDto> {
        let _op = self.begin_op();
        let (keys, epoch) = self.op_session()?;
        check_export_dest(self.data_dir(), dest, "zip")?;
        let db = self.heavy_db(&keys)?;
        let r = self.storage.export_patient_zip_checked(&db, &keys, patient_id, dest, &|| self.still_current(epoch))?;
        Ok(ExportDto { documents: r.documents, plain_bytes: r.plain_bytes })
    }

    /// Quarantena degli orfani (solo file più vecchi di 5 minuti), completamento di
    /// un'eliminazione interrotta e, solo se attivato nelle Impostazioni, svuotamento
    /// automatico del cestino scaduto (di serie: mai).
    /// Una sola alla volta: se ne è già in corso un'altra risponde subito `already_running`.
    /// Si ferma tra un elemento e l'altro se la sessione cambia (blocco), invece di continuare
    /// a spostare file e scrivere audit con la copia delle chiavi della sessione chiusa.
    pub fn maintenance(&self) -> Res<MaintenanceReport> {
        let _single = match self.maintenance_lock.try_lock() {
            Ok(g) => g,
            Err(std::sync::TryLockError::WouldBlock) => {
                return Ok(MaintenanceReport { already_running: true, ..Default::default() });
            }
            Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
        };
        let _op = self.begin_op();
        let (keys, epoch) = self.op_session()?;
        let db = self.heavy_db(&keys)?;
        let proceed = || self.still_current(epoch);
        let quarantined = self.storage.quarantine_orphans_checked(&db, ORPHAN_MIN_AGE, &proceed)?;
        if !proceed() {
            return Ok(MaintenanceReport { quarantined_files: quarantined.len() as u32, interrupted: true, ..Default::default() });
        }
        self.storage.recover_interrupted_purge(&db)?;
        let mut report = MaintenanceReport { quarantined_files: quarantined.len() as u32, ..Default::default() };
        if let Some(days) = db.trash_retention_days()? {
            let scope = db.expired_trash(days)?;
            if !scope.documents.is_empty() || !scope.patients.is_empty() {
                let r = self.storage.purge_checked(&db, &scope, &proceed)?;
                self.snapshot_after_purge(r.documents + r.patients);
                report.auto_purged = r.documents + r.patients;
                report.interrupted = r.interrupted;
                tracing::info!(documents = r.documents, patients = r.patients, days, "svuotamento automatico del cestino");
            }
        }
        Ok(report)
    }

    /// Dopo un'eliminazione definitiva lo snapshot per il backup si riscrive subito: il backup
    /// notturno con l'app aperta copia quello, e uno snapshot di prima citerebbe documenti i cui
    /// file non ci sono più. Best effort: se non riesce, ci pensa il giro successivo del
    /// backup (vedi `backup::backup_full`) a non togliere quei file troppo presto.
    fn snapshot_after_purge(&self, purged: u32) {
        if purged == 0 || self.snapshot_dir.is_none() {
            return;
        }
        if let Err(e) = self.snapshot_db() {
            tracing::warn!(code = ?e.code, "snapshot dopo l'eliminazione definitiva non scritto");
        }
    }

    /// Eliminazione definitiva, scelta dall'utente, di documenti e schede nel cestino. Di serie
    /// serve la password (l'operazione distrugge dati clinici); si può togliere dalle
    /// Impostazioni, sempre con la password. Gli elementi non più
    /// nel cestino (ripristinati nel frattempo) si saltano. Una sola alla volta, come la
    /// manutenzione, e si ferma se l'archivio viene bloccato.
    pub fn purge_trash(&self, password: Option<&str>, document_ids: &[String], patient_ids: &[String]) -> Res<PurgeResultDto> {
        if document_ids.is_empty() && patient_ids.is_empty() {
            return Err(CommandError::invalid("Nessun elemento scelto."));
        }
        if document_ids.len() + patient_ids.len() > MAX_FILES_PER_UPLOAD {
            return Err(CommandError::invalid("Troppi elementi in una volta."));
        }
        if document_ids.iter().chain(patient_ids).any(|id| uuid::Uuid::parse_str(id).is_err()) {
            return Err(CommandError::invalid("Identificativo non valido."));
        }
        let _op = self.begin_op();
        let (keys, epoch) = self.op_session()?;
        if self.with_db(|db| db.trash_purge_needs_password())? {
            self.check_password(password.unwrap_or(""))?;
        }
        let _single = self.maintenance_lock.lock().unwrap_or_else(|e| e.into_inner());
        let db = self.heavy_db(&keys)?;
        let scope = PurgeScope { documents: document_ids.to_vec(), patients: patient_ids.to_vec(), auto: false };
        let r = self.storage.purge_checked(&db, &scope, &|| self.still_current(epoch))?;
        self.snapshot_after_purge(r.documents + r.patients);
        if r.interrupted {
            return Err(CommandError::locked());
        }
        Ok(PurgeResultDto {
            documents: r.documents,
            patients: r.patients,
            failed_files: r.failed_files,
            deferred_files: r.deferred_files,
            skipped: r.skipped,
        })
    }
}
