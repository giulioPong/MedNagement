//! Verifica completa dell'archivio (ogni file decifrato e confrontato con il DB) e gestione
//! della quarantena (anteprima e reinserimento dei `.enc` rimasti senza riga).

use super::*;

/// Ogni quanti byte decifrati la verifica ricontrolla che l'archivio sia ancora aperto.
const CHECK_EVERY: u64 = 8 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntegrityProblem {
    /// Il file `.enc` non c'è.
    Missing,
    /// Il file non si decifra: danneggiato, troncato o non di questo archivio.
    Corrupted,
    /// Si decifra, ma dimensione o SHA-256 non coincidono con quelli registrati.
    Mismatch,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct IntegrityReport {
    /// Documenti verificati (cestino compreso).
    pub checked: u32,
    /// Byte in chiaro verificati.
    pub bytes: u64,
    pub problems: Vec<(String, IntegrityProblem)>,
    /// `.enc` senza riga nel DB ancora nella cartella principale.
    pub orphans: u32,
    /// Interrotta dal blocco dell'archivio.
    pub interrupted: bool,
}

/// File in `quarantine/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuarantinedFile {
    /// Nome del file in quarantena (`<id>.enc` o `<id>-2.enc`).
    pub name: String,
    /// Id del documento originale (serve a decifrarlo: fa parte dell'AAD).
    pub doc_id: String,
    pub encrypted_bytes: u64,
    pub modified: Option<std::time::SystemTime>,
}

/// Scrittore che calcola SHA-256 e dimensione senza tenere i dati, e si ferma se
/// `proceed()` diventa falso.
struct HashSink<'a> {
    hasher: Sha256,
    len: u64,
    next_check: u64,
    proceed: &'a dyn Fn() -> bool,
    stopped: bool,
}

impl Write for HashSink<'_> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        // il controllo viene PRIMA di contare i byte, e l'errore non è `Interrupted`:
        // `write_all` riproverebbe con gli stessi dati, contandoli due volte e ignorando lo stop
        if self.stopped {
            return Err(io::Error::other("archivio bloccato"));
        }
        if self.len >= self.next_check {
            self.next_check = self.len + CHECK_EVERY;
            if !(self.proceed)() {
                self.stopped = true;
                return Err(io::Error::other("archivio bloccato"));
            }
        }
        self.hasher.update(data);
        self.len += data.len() as u64;
        Ok(data.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Decifra `path` (documento `doc_id`) in streaming: SHA-256 e dimensione del contenuto.
/// `Ok(None)` se interrotto.
fn hash_encrypted(keys: &Keys, doc_id: &str, path: &Path, proceed: &dyn Fn() -> bool) -> Result<Option<([u8; 32], u64)>> {
    let (key, f) = Storage::open_enc(keys, doc_id, path)?;
    let mut sink = HashSink { hasher: Sha256::new(), len: 0, next_check: CHECK_EVERY, proceed, stopped: false };
    match crypto::decrypt_stream(&key, doc_id, f, &mut sink) {
        Ok(_) if sink.stopped => Ok(None),
        Ok(_) => Ok(Some((sink.hasher.finalize().into(), sink.len))),
        Err(_) if sink.stopped => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Id del documento dal nome in quarantena (`<uuid>.enc` o `<uuid>-N.enc`).
pub(super) fn quarantine_doc_id(name: &str) -> Option<&str> {
    let stem = name.strip_suffix(".enc")?;
    let id = stem.get(..36)?;
    let rest = &stem[36..];
    let suffix_ok = rest.is_empty() || (rest.starts_with('-') && rest[1..].chars().all(|c| c.is_ascii_digit()) && rest.len() > 1);
    (is_enc_name(&format!("{id}.enc")) && suffix_ok).then_some(id)
}

impl Storage {
    /// Decifra ogni documento registrato (cestino compreso) e ne confronta dimensione e
    /// SHA-256 con il DB. Non scrive nulla. `progress(fatti, totale)` dopo ogni file.
    pub fn verify_all_checked(
        &self,
        db: &Db,
        keys: &Keys,
        proceed: &dyn Fn() -> bool,
        progress: &mut dyn FnMut(u32, u32),
    ) -> Result<IntegrityReport> {
        let docs = db.all_documents()?;
        let total = docs.len() as u32;
        let mut report = IntegrityReport::default();
        for d in &docs {
            if !proceed() {
                report.interrupted = true;
                return Ok(report);
            }
            let path = self.enc_path(&d.id);
            let problem = if !path.exists() {
                Some(IntegrityProblem::Missing)
            } else {
                match hash_encrypted(keys, &d.id, &path, proceed) {
                    Ok(None) => {
                        report.interrupted = true;
                        return Ok(report);
                    }
                    Ok(Some((sha, len))) => {
                        report.bytes += len;
                        (len != d.size_bytes || hex(&sha) != d.sha256).then_some(IntegrityProblem::Mismatch)
                    }
                    Err(_) => Some(IntegrityProblem::Corrupted),
                }
            };
            if let Some(p) = problem {
                report.problems.push((d.id.clone(), p));
            }
            report.checked += 1;
            progress(report.checked, total);
        }
        let known: HashSet<&str> = docs.iter().map(|d| d.id.as_str()).collect();
        report.orphans = self.list_enc_ids()?.iter().filter(|id| !known.contains(id.as_str())).count() as u32;
        Ok(report)
    }

    pub fn list_quarantine(&self) -> Result<Vec<QuarantinedFile>> {
        let mut out = Vec::new();
        let dir = self.quarantine_dir();
        if !dir.exists() {
            return Ok(out);
        }
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(doc_id) = quarantine_doc_id(&name) else { continue };
            let meta = entry.metadata()?;
            out.push(QuarantinedFile {
                doc_id: doc_id.to_string(),
                name,
                encrypted_bytes: meta.len(),
                modified: meta.modified().ok(),
            });
        }
        out.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.name.cmp(&b.name)));
        Ok(out)
    }

    fn quarantined_path(&self, name: &str) -> Result<(PathBuf, String)> {
        let id = quarantine_doc_id(name).ok_or(StorageError::InvalidInput("nome file in quarantena non valido"))?;
        let path = self.quarantine_dir().join(name);
        if !path.is_file() {
            return Err(StorageError::FileMissing(id.to_string()));
        }
        Ok((path, id.to_string()))
    }

    /// Primi byte in chiaro di un file in quarantena, per riconoscerne il tipo: si decifra
    /// (e si autentica) solo il primo blocco. `None` se il file non si decifra.
    pub fn quarantined_head(&self, keys: &Keys, name: &str) -> Result<Option<Vec<u8>>> {
        struct Head(Vec<u8>);
        impl Write for Head {
            fn write(&mut self, data: &[u8]) -> io::Result<usize> {
                let take = data.len().min(512 - self.0.len());
                self.0.extend_from_slice(&data[..take]);
                if self.0.len() >= 512 {
                    return Err(io::Error::other("basta così"));
                }
                Ok(data.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let (path, id) = self.quarantined_path(name)?;
        let mut head = Head(Vec::with_capacity(512));
        let (key, f) = Self::open_enc(keys, &id, &path)?;
        let r = crypto::decrypt_stream(&key, &id, f, &mut head);
        // l'errore "basta così" arriva dopo che il primo blocco è stato autenticato
        Ok((r.is_ok() || !head.0.is_empty()).then_some(head.0))
    }

    /// Anteprima in memoria di un file in quarantena (mai su disco).
    pub fn open_quarantined(&self, keys: &Keys, name: &str, max_bytes: usize) -> Result<Zeroizing<Vec<u8>>> {
        let (path, id) = self.quarantined_path(name)?;
        let (key, f) = Self::open_enc(keys, &id, &path)?;
        Ok(crypto::decrypt_to_vec(&key, &id, f, max_bytes, 0)?)
    }

    /// Rimette nell'archivio un file in quarantena, come documento di `patient_id`. Il file
    /// si decifra per intero (deve essere autentico) per ricavare dimensione e SHA-256, poi
    /// torna nella cartella principale con il suo id e la riga si aggiunge al DB con audit
    /// `UPLOAD_FILE` e `from_quarantine=1`. Restituisce l'id del documento. Se `proceed()`
    /// diventa falso (archivio bloccato) prima dello spostamento, il file resta in quarantena
    /// e la risposta è `Cancelled`.
    #[allow(clippy::too_many_arguments)]
    pub fn restore_quarantined(
        &self,
        db: &Db,
        keys: &Keys,
        name: &str,
        patient_id: &str,
        original_filename: &str,
        mime_type: &str,
        category_tag: &str,
        proceed: &dyn Fn() -> bool,
    ) -> Result<String> {
        if !CATEGORY_TAGS.contains(&category_tag) {
            return Err(StorageError::InvalidInput("categoria non valida"));
        }
        let (path, id) = self.quarantined_path(name)?;
        if !db.patient_active(patient_id)? {
            return Err(StorageError::Db(DbError::PatientInTrash));
        }
        if db.get_document(&id).is_ok() {
            return Err(StorageError::InvalidInput("esiste già un documento con questo identificativo"));
        }
        let (sha256, size_bytes) = hash_encrypted(keys, &id, &path, proceed)?.ok_or(StorageError::Cancelled)?;
        let _guard = self.read_lock();
        let _replace = self.lock_replace();
        // archivio bloccato durante la decifratura (o subito dopo): non si tocca nulla
        if !proceed() {
            return Err(StorageError::Cancelled);
        }
        let dest = self.enc_path(&id);
        remove_placeholder(&dest)?; // di un tentativo interrotto da un blackout
        rename_no_clobber(&path, &dest)?;
        sync_dir(&self.root)?;
        sync_dir(&self.quarantine_dir())?;
        let res = db.add_document_with_details(
            &NewDocument { id: &id, patient_id, original_filename, mime_type, category_tag, size_bytes, sha256 },
            Some("from_quarantine=1"),
        );
        if let Err(e) = res {
            // la riga non c'è: il file torna in quarantena com'era
            let _ = rename_no_clobber(&dest, &path);
            return Err(e.into());
        }
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::quarantine_doc_id;

    #[test]
    fn nomi_in_quarantena() {
        let id = "0f8fad5b-d9cb-469f-a165-70867728950e";
        assert_eq!(quarantine_doc_id(&format!("{id}.enc")), Some(id));
        assert_eq!(quarantine_doc_id(&format!("{id}-2.enc")), Some(id));
        assert_eq!(quarantine_doc_id(&format!("{id}-.enc")), None);
        assert_eq!(quarantine_doc_id(&format!("{id}-x.enc")), None);
        assert_eq!(quarantine_doc_id(&format!("{id}.txt")), None);
        assert_eq!(quarantine_doc_id("../../vault.meta"), None);
        assert_eq!(quarantine_doc_id("corto.enc"), None);
    }
}
