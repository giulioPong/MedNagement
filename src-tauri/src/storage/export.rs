//! Export ZIP in chiaro dei documenti di un paziente e nomi file sicuri.

use super::*;

pub(super) const WINDOWS_RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
    "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Rende `raw` un nome file sicuro su Windows, macOS e Linux: toglie ogni percorso
/// (`../`, `C:\...`), sostituisce i caratteri non validi, rimuove punti e spazi finali,
/// prefissa i nomi riservati di Windows (anche con estensione: `CON.pdf`) e limita la
/// lunghezza mantenendo l'estensione.
pub fn sanitize_filename(raw: &str, max_bytes: usize) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("");
    let mut s: String = base
        .chars()
        .map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c })
        .collect();
    s = s.trim().trim_end_matches(['.', ' ']).to_string();
    if s.is_empty() {
        s = "file".to_string();
    }
    let stem = s.split('.').next().unwrap_or("").trim_end();
    if WINDOWS_RESERVED.iter().any(|r| r.eq_ignore_ascii_case(stem)) {
        s = format!("_{s}");
    }
    if s.len() > max_bytes {
        let (stem, ext) = match s.rfind('.') {
            Some(i) if i > 0 && s.len() - i <= 16 => (s[..i].to_string(), s[i..].to_string()),
            _ => (s.clone(), String::new()),
        };
        let mut keep = max_bytes.saturating_sub(ext.len()).max(1);
        while !stem.is_char_boundary(keep) {
            keep -= 1;
        }
        s = format!("{}{}", stem[..keep].trim_end_matches(['.', ' ']), ext);
    }
    s
}

/// `YYYY-MM-DD_Tag_NomeFile`, con la data di caricamento del documento.
pub(super) fn export_entry_name(d: &DocumentRecord) -> String {
    let date = d.created_at.get(..10).unwrap_or("0000-00-00");
    let tag = sanitize_filename(&d.category_tag.replace(' ', "-"), 30);
    let name = sanitize_filename(&d.original_filename, 120);
    format!("{date}_{tag}_{name}")
}

pub(super) fn unique_name(used: &mut HashSet<String>, name: String) -> String {
    if used.insert(name.to_lowercase()) {
        return name;
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (name[..i].to_string(), name[i..].to_string()),
        _ => (name.clone(), String::new()),
    };
    let mut n = 2;
    loop {
        let candidate = format!("{stem}-{n}{ext}");
        if used.insert(candidate.to_lowercase()) {
            return candidate;
        }
        n += 1;
    }
}

/// I formati già compressi si memorizzano così come sono (niente CPU sprecata).
pub(super) fn compression_for(name: &str) -> CompressionMethod {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" | "png" | "webp" | "pdf" | "zip" | "heic" => CompressionMethod::Stored,
        _ => CompressionMethod::Deflated,
    }
}

/// Scheda del paziente in testa allo ZIP: leggibile e strutturata.
/// Ogni quanti byte in chiaro l'export di un singolo documento ricontrolla la sessione.
const EXPORT_CHECK_EVERY: u64 = 8 * 1024 * 1024;
const RECORD_TXT: &str = "00_Scheda_paziente.txt";
const RECORD_JSON: &str = "00_Scheda_paziente.json";

/// `2026-11-29T14:08:03.123Z` → `29/11/2026 14:08 (UTC)`; `1958-03-14` → `14/03/1958`.
fn it_date(iso: &str) -> String {
    let d = iso.get(..10).unwrap_or(iso);
    let parts: Vec<&str> = d.split('-').collect();
    let date = if parts.len() == 3 { format!("{}/{}/{}", parts[2], parts[1], parts[0]) } else { d.to_string() };
    match iso.get(11..16) {
        Some(time) => format!("{date} {time} (UTC)"),
        None => date,
    }
}

fn opt(v: &Option<String>) -> &str {
    v.as_deref().filter(|s| !s.is_empty()).unwrap_or("non indicato")
}

/// Tutto ciò che finisce nella scheda dello ZIP.
struct Record<'a> {
    patient: &'a PatientRecord,
    anamnesis: &'a Anamnesis,
    chart: &'a [crate::db::ToothState],
    privacy: &'a crate::db::PrivacyRecord,
    notes: &'a [PatientNote],
    appointments: &'a [crate::db::Appointment],
    docs: &'a [DocumentRecord],
    /// Nome di ogni documento dentro lo ZIP (stesso ordine di `docs`).
    names: &'a [String],
    exported_at: &'a str,
}

impl Record<'_> {
    fn name_in_zip(&self, doc_id: &str) -> Option<&str> {
        self.docs.iter().position(|d| d.id == doc_id).map(|i| self.names[i].as_str())
    }
}

fn hidden_char(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
}

fn teeth_text(t: &[u8]) -> String {
    t.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(", ")
}

fn or_none<'a>(text: &'a str, none: &'a str) -> &'a str {
    if text.trim().is_empty() { none } else { text.trim() }
}

/// Versione leggibile (UTF-8 con BOM, così Blocco note mostra bene le lettere accentate).
fn patient_record_txt(r: &Record) -> String {
    use std::fmt::Write as _;
    let (p, a) = (r.patient, r.anamnesis);
    let mut t = String::from("\u{feff}");
    let rule = "─".repeat(60);
    let _ = writeln!(t, "SCHEDA DEL PAZIENTE");
    let _ = writeln!(t, "Esportata da MedNagement il {}", it_date(r.exported_at));
    let _ = writeln!(t, "{rule}\n");
    let _ = writeln!(t, "Cognome:          {}", p.last_name);
    let _ = writeln!(t, "Nome:             {}", p.first_name);
    let _ = writeln!(t, "Data di nascita:  {}", it_date(&p.birth_date));
    let sex = match p.sex.as_deref() {
        Some("M") => "maschio",
        Some("F") => "femmina",
        _ => "non indicato",
    };
    let _ = writeln!(t, "Sesso:            {sex}");
    let place = match (&p.birth_place, &p.birth_place_code) {
        (Some(n), Some(c)) => format!("{n} ({c})"),
        (Some(n), None) => n.clone(),
        (None, Some(c)) => format!("codice {c}"),
        (None, None) => "non indicato".into(),
    };
    let _ = writeln!(t, "Luogo di nascita: {place}");
    if let Some(g) = &p.guardian {
        let role = match g.role.as_str() {
            "genitore" => "Genitore",
            "tutore" => "Tutore legale",
            _ => "Amministratore di sostegno",
        };
        let extra: Vec<String> = [g.fiscal_code.as_ref().map(|c| format!("C.F. {c}")), g.phone.clone(), g.email.clone()]
            .into_iter()
            .flatten()
            .collect();
        let extra = if extra.is_empty() { String::new() } else { format!(" ({})", extra.join(", ")) };
        let _ = writeln!(t, "{role}: {}{extra}", g.name);
    }
    let _ = writeln!(t, "Codice fiscale:   {}", opt(&p.fiscal_code));
    let _ = writeln!(t, "Cellulare:        {}", opt(&p.phone));
    let _ = writeln!(t, "Email:            {}", opt(&p.email));
    let _ = writeln!(t, "Indirizzo:        {}", opt(&p.address));
    let _ = writeln!(t, "Scheda creata il: {}", it_date(&p.created_at));
    let privacy = match (&r.privacy.signed_on, &r.privacy.document_id) {
        (Some(d), Some(doc)) => {
            format!("firmata il {}{}", it_date(d), r.name_in_zip(doc).map(|n| format!(" (documento {n})")).unwrap_or_default())
        }
        (Some(d), None) => format!("firmata il {}", it_date(d)),
        _ => "non registrata".to_string(),
    };
    let _ = writeln!(t, "Informativa privacy: {privacy}");

    let updated = a.updated_at.as_deref().map(|u| format!(" (aggiornata il {})", it_date(u))).unwrap_or_default();
    let _ = writeln!(t, "\nANAMNESI{updated}\n{rule}");
    let _ = writeln!(t, "Allergie:\n{}\n", or_none(&a.allergies, "Non indicate (non ancora chieste al paziente)."));
    let _ = writeln!(t, "Patologie rilevanti:\n{}\n", or_none(&a.conditions, "Non indicate."));
    let _ = writeln!(t, "Terapie / farmaci in corso:\n{}\n", or_none(&a.medications, "Non indicate."));
    let _ = writeln!(t, "Note cliniche:\n{}", or_none(&a.clinical_notes, "Nessuna nota."));

    let _ = writeln!(t, "\nODONTOGRAMMA (numerazione FDI)\n{rule}");
    if r.chart.is_empty() {
        let _ = writeln!(t, "Nessuna condizione registrata.");
    }
    for tooth in r.chart {
        let _ = writeln!(t, "{}: {}", tooth.tooth, tooth.conditions.join(", ").replace('_', " "));
    }
    let _ = writeln!(t, "\nDIARIO CLINICO ({} annotazioni, dalla visita più recente)\n{rule}", r.notes.len());
    if r.notes.is_empty() {
        let _ = writeln!(t, "Il diario clinico è vuoto.");
    }
    for n in r.notes {
        let reason = if n.reason.trim().is_empty() { String::new() } else { format!(" — {}", n.reason.trim()) };
        let edited = n.updated_at.as_deref().map(|u| format!(", modificata il {}", it_date(u))).unwrap_or_default();
        let _ = writeln!(t, "[Visita del {}{reason}] (scritta il {}{edited})", it_date(&n.visit_date), it_date(&n.created_at));
        if !n.body.trim().is_empty() {
            let _ = writeln!(t, "{}", n.body.trim());
        }
        if !n.teeth.is_empty() {
            let _ = writeln!(t, "Denti: {}", teeth_text(&n.teeth));
        }
        if let Some(next) = &n.next_visit_date {
            let _ = writeln!(t, "Richiamo: {}", it_date(next));
        }
        let linked: Vec<&str> = n.document_ids.iter().filter_map(|id| r.name_in_zip(id)).collect();
        if !linked.is_empty() {
            let _ = writeln!(t, "Documenti collegati: {}", linked.join(", "));
        }
        let _ = writeln!(t);
    }
    let _ = writeln!(t, "\nAPPUNTAMENTI ({}, dal più recente)\n{rule}", r.appointments.len());
    if r.appointments.is_empty() {
        let _ = writeln!(t, "Nessun appuntamento.");
    }
    for a in r.appointments {
        let reason = if a.reason.is_empty() { String::new() } else { format!(" — {}", a.reason) };
        let (h, m) = (a.start_min / 60, a.start_min % 60);
        let _ = writeln!(t, "{} {h:02}:{m:02}, {} minuti{reason} [{}]", it_date(&a.day), a.duration_min, a.status);
    }
    let _ = writeln!(t, "\nDOCUMENTI ({})\n{rule}", r.docs.len());
    if r.docs.is_empty() {
        let _ = writeln!(t, "Nessun documento.");
    }
    for (d, name) in r.docs.iter().zip(r.names) {
        let _ = writeln!(
            t,
            "{name}\n  categoria: {}{}, caricato il {}, {} byte\n  nome originale: {}\n  SHA-256: {}\n",
            d.category_tag,
            if d.teeth.is_empty() { String::new() } else { format!(", denti {}", teeth_text(&d.teeth)) },
            it_date(&d.created_at),
            d.size_bytes,
            d.original_filename,
            d.sha256
        );
    }
    // Un archivio di prima può avere caratteri di controllo o segni di direzione nei campi:
    // nel file di testo resterebbero invisibili o cambierebbero quello che si legge.
    let t: String = t
        .chars()
        .enumerate()
        .filter(|&(i, c)| c == '\n' || c == '\t' || (i == 0 && c == '\u{feff}') || !hidden_char(c))
        .map(|(_, c)| c)
        .collect();
    t.replace('\n', "\r\n")
}

/// Versione strutturata, per la portabilità dei dati (GDPR, art. 20). Versione 2 dalla 0.2.0
/// (anamnesi, visite, documenti collegati), 3 con odontogramma, denti, informativa privacy,
/// sesso e luogo di nascita, 4 con gli appuntamenti.
fn patient_record_json(r: &Record) -> String {
    let (p, a) = (r.patient, r.anamnesis);
    let value = serde_json::json!({
        "format": "mednagement-patient-record",
        "version": 4,
        "exportedAt": r.exported_at,
        "patient": {
            "id": p.id,
            "lastName": p.last_name,
            "firstName": p.first_name,
            "birthDate": p.birth_date,
            "sex": p.sex,
            "birthPlace": p.birth_place,
            "birthPlaceCode": p.birth_place_code,
            "guardian": p.guardian.as_ref().map(|g| serde_json::json!({
                "role": g.role, "name": g.name, "fiscalCode": g.fiscal_code, "phone": g.phone, "email": g.email,
            })),
            "fiscalCode": p.fiscal_code,
            "phone": p.phone,
            "email": p.email,
            "address": p.address,
            "createdAt": p.created_at,
            "privacySignedOn": r.privacy.signed_on,
            "privacyDocument": r.privacy.document_id.as_deref().and_then(|d| r.name_in_zip(d)),
        },
        "dentalChart": r.chart.iter().map(|t| serde_json::json!({ "tooth": t.tooth, "conditions": t.conditions })).collect::<Vec<_>>(),
        "anamnesis": {
            "allergies": a.allergies,
            "conditions": a.conditions,
            "medications": a.medications,
            "clinicalNotes": a.clinical_notes,
            "updatedAt": a.updated_at,
        },
        "clinicalDiary": r.notes.iter().map(|n| serde_json::json!({
            "visitDate": n.visit_date,
            "reason": n.reason,
            "text": n.body,
            "nextVisitDate": n.next_visit_date,
            "teeth": n.teeth,
            "documents": n.document_ids.iter().filter_map(|id| r.name_in_zip(id)).collect::<Vec<_>>(),
            "createdAt": n.created_at,
            "updatedAt": n.updated_at,
        })).collect::<Vec<_>>(),
        "appointments": r.appointments.iter().map(|a| serde_json::json!({
            "day": a.day,
            "time": format!("{:02}:{:02}", a.start_min / 60, a.start_min % 60),
            "durationMinutes": a.duration_min,
            "reason": a.reason,
            "status": a.status,
        })).collect::<Vec<_>>(),
        "documents": r.docs.iter().zip(r.names).map(|(d, name)| serde_json::json!({
            "fileInZip": name,
            "originalFilename": d.original_filename,
            "category": d.category_tag,
            "mimeType": d.mime_type,
            "uploadedAt": d.created_at,
            "sizeBytes": d.size_bytes,
            "sha256": d.sha256,
            "teeth": d.teeth,
            "rotation": d.rotation,
        })).collect::<Vec<_>>(),
    });
    serde_json::to_string_pretty(&value).unwrap_or_default()
}

/// Costruisce uno ZIP in `<dest>.part` e lo consegna con un rename solo a lavoro finito e
/// sincronizzato su disco; `dest` non deve esistere. Se `fill` fallisce (o la consegna non
/// riesce) il `.part` viene tolto, e se non si riesce lo si dice. Unico punto che scrive ZIP.
pub(super) fn write_zip_atomic<T>(dest: &Path, fill: impl FnOnce(&mut ZipWriter<BufWriter<File>>) -> Result<T>) -> Result<T> {
    if dest.exists() {
        return Err(StorageError::DestinationExists);
    }
    let mut part_name = dest.as_os_str().to_owned();
    part_name.push(".part");
    let part = PathBuf::from(part_name);
    let result = (|| -> Result<T> {
        let file = OpenOptions::new().write(true).create_new(true).open(&part)?;
        let mut zip = ZipWriter::new(BufWriter::new(file));
        let out = fill(&mut zip)?;
        let mut w = zip.finish()?;
        w.flush()?;
        let file = w.into_inner().map_err(|e| e.into_error())?;
        file.sync_all()?;
        drop(file);
        rename_no_clobber(&part, dest)?;
        if let Some(parent) = dest.parent().filter(|p| !p.as_os_str().is_empty()) {
            let _ = sync_dir(parent); // solo durabilità: non deve far fallire uno ZIP già completo
        }
        Ok(out)
    })();
    result.map_err(|e| fail_with_cleanup(&part, e))
}

impl Storage {
    /// ZIP dei file indicati (i log diagnostici), ognuno col suo nome. Restituisce quanti.
    pub fn zip_plain_files(&self, files: &[PathBuf], dest: &Path) -> Result<u32> {
        let entries: Vec<(String, PathBuf)> = files
            .iter()
            .map(|p| (p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), p.clone()))
            .collect();
        self.zip_files(&entries, &[], dest, &|| true)
    }

    /// ZIP di file (nome nello ZIP, percorso) e di testi. I file già cifrati o compressi
    /// (`.enc`, database, immagini) si mettono così come sono, il resto si comprime.
    /// `proceed()` si controlla prima di ogni file. Restituisce quanti elementi contiene.
    pub fn zip_files(
        &self, files: &[(String, PathBuf)], texts: &[(String, Vec<u8>)], dest: &Path, proceed: &dyn Fn() -> bool,
    ) -> Result<u32> {
        write_zip_atomic(dest, |zip| {
            let text_opts = FileOptions::default().compression_method(CompressionMethod::Deflated);
            for (name, bytes) in texts {
                zip.start_file(name.as_str(), text_opts)?;
                zip.write_all(bytes)?;
            }
            for (name, p) in files {
                if !proceed() {
                    return Err(StorageError::Cancelled);
                }
                let len = fs::metadata(p)?.len();
                let method = if name.ends_with(".enc") || name.ends_with(".db") { CompressionMethod::Stored } else { compression_for(name) };
                let opts = FileOptions::default().compression_method(method).large_file(len >= 0xFFFF_FFFF);
                zip.start_file(name.as_str(), opts)?;
                io::copy(&mut File::open(p)?, zip)?;
            }
            Ok((files.len() + texts.len()) as u32)
        })
    }

    /// ZIP con tutti i documenti attivi del paziente, in CHIARO, con nomi
    /// `YYYY-MM-DD_Tag_NomeFile`. Costruito in `<dest>.part` accanto alla destinazione e
    /// rinominato solo a lavoro finito; se un solo file fallisce (anche per un troncamento
    /// scoperto all'ultimo blocco) il `.part` viene cancellato.
    #[cfg(test)]
    pub fn export_patient_zip(&self, db: &Db, keys: &Keys, patient_id: &str, dest: &Path) -> Result<ExportReport> {
        self.export_patient_zip_checked(db, keys, patient_id, dest, &|| true)
    }

    /// Scrive in chiaro un solo documento in `dest` (che non deve esistere): decifra in
    /// streaming in `dest.part`, verifica dimensione e SHA-256 contro il DB, poi rinomina.
    /// Registra EXPORT_ZIP sul documento con `single_file=1`. Restituisce i byte scritti.
    pub fn export_document(&self, db: &Db, keys: &Keys, doc_id: &str, dest: &Path, proceed: &dyn Fn() -> bool) -> Result<u64> {
        if dest.exists() {
            return Err(StorageError::DestinationExists);
        }
        let rec = db.get_document(doc_id)?;
        if rec.deleted_at.is_some() {
            return Err(StorageError::Db(DbError::InvalidState("il documento è nel cestino")));
        }
        self.check_file(&rec)?;
        let mut part_name = dest.as_os_str().to_owned();
        part_name.push(".part");
        let part = PathBuf::from(part_name);

        // ogni `EXPORT_CHECK_EVERY` byte si ricontrolla `proceed()`: un blocco dell'archivio
        // ferma la decifratura e il file parziale si toglie
        struct Tee<'a, W: Write> {
            out: W,
            hasher: Sha256,
            len: u64,
            next_check: u64,
            proceed: &'a dyn Fn() -> bool,
            stopped: bool,
        }
        impl<W: Write> Write for Tee<'_, W> {
            fn write(&mut self, data: &[u8]) -> io::Result<usize> {
                if self.stopped {
                    return Err(io::Error::other("archivio bloccato"));
                }
                if self.len >= self.next_check {
                    self.next_check = self.len + EXPORT_CHECK_EVERY;
                    if !(self.proceed)() {
                        self.stopped = true;
                        return Err(io::Error::other("archivio bloccato"));
                    }
                }
                let n = self.out.write(data)?;
                self.hasher.update(&data[..n]);
                self.len += n as u64;
                Ok(n)
            }
            fn flush(&mut self) -> io::Result<()> {
                self.out.flush()
            }
        }

        let result = (|| -> Result<u64> {
            let file = OpenOptions::new().write(true).create_new(true).open(&part)?;
            let mut tee = Tee { out: BufWriter::new(file), hasher: Sha256::new(), len: 0, next_check: 0, proceed, stopped: false };
            let (key, src) = Self::open_enc(keys, &rec.id, &self.enc_path(&rec.id))?;
            let r = crypto::decrypt_stream(&key, &rec.id, src, &mut tee);
            if tee.stopped {
                return Err(StorageError::Cancelled);
            }
            r?;
            if tee.len != rec.size_bytes || hex(&tee.hasher.finalize()) != rec.sha256 {
                return Err(StorageError::IntegrityMismatch(rec.id.clone()));
            }
            let file = tee.out.into_inner().map_err(|e| e.into_error())?;
            file.sync_all()?;
            drop(file);
            if !proceed() {
                return Err(StorageError::Cancelled);
            }
            rename_no_clobber(&part, dest)?;
            Ok(rec.size_bytes)
        })();
        let n = match result {
            Ok(n) => n,
            // file in chiaro parziale: va tolto, e se non si riesce lo si dice
            Err(e) => return Err(fail_with_cleanup(&part, e)),
        };
        // senza registro non si consegna: il file in chiaro, ormai nella destinazione, si toglie
        if let Err(e) = db.log_audit("EXPORT_ZIP", Some(&rec.id), Some("single_file=1")) {
            return Err(fail_with_cleanup(dest, e.into()));
        }
        Ok(n)
    }

    /// Come `export_patient_zip`; `proceed()` si controlla prima di ogni documento e prima
    /// di consegnare lo ZIP: se l'archivio è stato bloccato lo ZIP non viene consegnato.
    /// In testa allo ZIP c'è la scheda completa del paziente (`00_Scheda_paziente.txt` e
    /// `.json`): anagrafica, recapiti, anamnesi, diario clinico con le visite ed elenco dei documenti. Serve alle
    /// richieste di accesso e portabilità dei dati (GDPR, artt. 15 e 20), quindi l'export si
    /// fa anche per un paziente senza documenti.
    pub fn export_patient_zip_checked(
        &self, db: &Db, keys: &Keys, patient_id: &str, dest: &Path, proceed: &dyn Fn() -> bool,
    ) -> Result<ExportReport> {
        if dest.exists() {
            return Err(StorageError::DestinationExists);
        }
        // scheda, visite e documenti dallo stesso stato del database: una modifica salvata
        // nel frattempo dalla sessione (altra connessione) non mescola due versioni nell'export
        let (patient, anamnesis, chart, privacy, notes, appointments, docs) = db.read_consistent(|db| {
            if !db.patient_active(patient_id)? {
                return Err(DbError::PatientInTrash);
            }
            Ok((
                db.get_patient(patient_id)?,
                db.get_anamnesis(patient_id)?,
                db.dental_chart(patient_id)?,
                db.privacy(patient_id)?,
                db.list_notes(patient_id)?,
                db.patient_appointments(patient_id)?,
                db.list_documents(patient_id, None)?,
            ))
        })?;
        for d in &docs {
            self.check_file(d)?; // controllo O(1) di tutti i file prima di creare lo ZIP
        }
        let mut used = HashSet::new();
        for reserved in [RECORD_TXT, RECORD_JSON] {
            used.insert(reserved.to_lowercase());
        }
        let names: Vec<String> = docs.iter().map(|d| unique_name(&mut used, export_entry_name(d))).collect();
        let exported_at = db.now_utc()?;
        let record = Record {
            patient: &patient, anamnesis: &anamnesis, chart: &chart, privacy: &privacy, notes: &notes, appointments: &appointments, docs: &docs, names: &names, exported_at: &exported_at,
        };
        let (txt, json) = (patient_record_txt(&record), patient_record_json(&record));

        let report = write_zip_atomic(dest, |zip| {
            let text_opts = FileOptions::default().compression_method(CompressionMethod::Deflated);
            zip.start_file(RECORD_TXT, text_opts)?;
            zip.write_all(txt.as_bytes())?;
            zip.start_file(RECORD_JSON, text_opts)?;
            zip.write_all(json.as_bytes())?;
            let mut total = 0u64;
            for (d, name) in docs.iter().zip(&names) {
                if !proceed() {
                    return Err(StorageError::Cancelled);
                }
                let opts = FileOptions::default()
                    .compression_method(compression_for(name))
                    .large_file(d.size_bytes >= 0xFFFF_FFFF);
                zip.start_file(name.as_str(), opts)?;
                let (key, f) = Self::open_enc(keys, &d.id, &self.enc_path(&d.id))?;
                let mut hw = HashingWriter::new(zip);
                crypto::decrypt_stream(&key, &d.id, f, &mut hw)?;
                let (count, sha) = hw.finish();
                if count != d.size_bytes || sha != d.sha256 {
                    return Err(StorageError::IntegrityMismatch(d.id.clone()));
                }
                total += count;
            }
            if !proceed() {
                return Err(StorageError::Cancelled);
            }
            Ok(ExportReport { documents: docs.len() as u32, plain_bytes: total })
        })?;

        let details = format!("documents={}", report.documents);
        if let Err(e) = db.log_audit("EXPORT_ZIP", Some(patient_id), Some(&details)) {
            // senza audit non si consegna l'export
            return Err(fail_with_cleanup(dest, e.into()));
        }
        Ok(report)
    }
}
