//! "Dal telefono" nella scheda del paziente: avvio e chiusura del collegamento
//! (`crate::phone`), salvataggio di quello che arriva (file con il nome scelto sul telefono,
//! note di seduta, dati del paziente e anamnesi) e blocco dell'archivio chiesto dal telefono.
//! Nel registro degli accessi tutto quello che arriva dal telefono porta `from_phone=1`.
//!
//! I file dal telefono non contano come attività: un computer lasciato sbloccato alla
//! scrivania si blocca comunque per inattività, e con lui si chiude il collegamento.

use super::*;
use crate::db::GuardianFields;
use serde::Deserialize;
use crate::phone::{End, Hooks, Kind, Limits, RecordReply, Received, SaveError, Snapshot};
use std::sync::{Arc, Weak};

/// Collegamento appena aperto: il QR da mostrare e l'indirizzo, per chi lo scrive a mano.
#[derive(ts_rs::TS, Debug, Clone, Serialize)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct PhoneLink {
    /// Da passare a `phone_stop`.
    pub session: u32,
    pub url: String,
    /// `IP:porta` del computer sulla rete dello studio.
    pub address: String,
    /// Lato del QR in moduli; `qr_modules` è riga per riga, `true` = scuro.
    pub qr_size: u32,
    pub qr_modules: Vec<bool>,
    /// Minuti senza invii dopo i quali si chiude; 0 = nessun limite (impostazione).
    pub idle_minutes: u32,
}

/// Stato del collegamento, anche come evento `phone-status`.
#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct PhoneStatus {
    /// Numero del collegamento (0 = nessuno): gli avvisi di uno vecchio si riconoscono.
    pub session: u32,
    /// Scheda a cui vanno le foto; `None` se non è mai stato aperto un collegamento.
    pub patient_id: Option<String>,
    pub active: bool,
    pub paired: bool,
    /// Foto e documenti salvati.
    pub received: u32,
    /// Note, dati del paziente e anamnesi salvati dal telefono: il PC ricarica la scheda.
    pub updates: u32,
    /// Perché si è chiuso; `None` finché è aperto.
    pub ended: Option<End>,
}

impl PhoneStatus {
    fn from_snapshot(patient_id: Option<String>, s: Option<Snapshot>) -> Self {
        let s = s.unwrap_or_default();
        PhoneStatus {
            session: s.session,
            active: patient_id.is_some() && s.ended.is_none(),
            patient_id,
            paired: s.paired,
            received: s.received,
            updates: s.updates,
            ended: s.ended,
        }
    }
}

/// Lunghezza massima del nome mostrato sul telefono (caratteri): il QR resta leggibile.
const MAX_PHONE_LABEL_CHARS: usize = 60;
/// Lunghezza massima del nome scelto sul telefono (byte UTF-8, estensione compresa), come i
/// nomi dei file nell'esportazione.
const MAX_PHONE_NAME_BYTES: usize = 120;

/// Nome scritto sul telefono, reso un nome di file valido con la stessa regola
/// dell'esportazione (`sanitize_filename`). Le barre sul telefono separano parole, non
/// cartelle: diventano spazi. Vuoto se non resta nulla.
pub(super) fn clean_phone_name(raw: &str) -> String {
    let spaced: String = raw.chars().map(|c| if c.is_control() || c == '/' || c == '\\' { ' ' } else { c }).collect();
    let joined = spaced.split_whitespace().collect::<Vec<_>>().join(" ");
    if joined.trim_matches(['.', ' ']).is_empty() {
        return String::new();
    }
    crate::storage::sanitize_filename(&joined, MAX_PHONE_NAME_BYTES)
}

/// Nome con cui il file entra nell'archivio. Foto e documenti fotografati sono sempre `.jpg`;
/// gli altri file tengono l'estensione arrivata dal telefono.
fn phone_file_name(item: &Received<'_>, now: Option<[u16; 6]>) -> String {
    let name = clean_phone_name(item.name);
    let stamp = || match now {
        Some([y, mo, d, h, mi, s]) => format!(" {y:04}-{mo:02}-{d:02} {h:02}.{mi:02}.{s:02}"),
        None => String::new(),
    };
    match item.kind {
        Kind::Photo | Kind::Paper => {
            let lower = name.to_lowercase();
            let base = [".jpg", ".jpeg"].iter().find_map(|e| lower.ends_with(e).then(|| &name[..name.len() - e.len()]));
            let base = base.unwrap_or(&name).trim_end_matches(['.', ' ']);
            if base.is_empty() {
                let what = if item.kind == Kind::Photo { "Foto" } else { "Documento" };
                format!("{what} dal telefono{}.jpg", stamp())
            } else {
                format!("{base}.jpg")
            }
        }
        Kind::File if name.is_empty() || name.starts_with('.') => {
            let ext = crate::preview::sniff_ext(item.file).map(|e| format!(".{e}")).unwrap_or_default();
            format!("File dal telefono{}{}{ext}", stamp(), name)
        }
        Kind::File => name,
    }
}

/// Tipo e categoria di un file arrivato dal telefono.
fn phone_file_type(kind: Kind, name: &str, file: &[u8]) -> (&'static str, &'static str) {
    match kind {
        Kind::Photo => ("image/jpeg", "Foto"),
        Kind::Paper => ("image/jpeg", "Documenti cartacei"),
        Kind::File => {
            let mime = match mime_for(name) {
                "application/octet-stream" => crate::preview::sniff_ext(file)
                    .map(|e| mime_for(&format!("x.{e}")))
                    .unwrap_or("application/octet-stream"),
                m => m,
            };
            let category = match mime {
                "application/pdf" => "Documenti cartacei",
                m if m.starts_with("image/") => "Foto",
                _ => "Altro",
            };
            (mime, category)
        }
    }
}

/// Richiesta del telefono per la scheda (JSON in `POST /scheda`, già decifrato).
#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
enum PhoneRequest {
    /// Dati attuali, da mostrare nei moduli del telefono.
    Read {},
    /// Nota di seduta nel diario clinico.
    #[serde(rename_all = "camelCase")]
    Note { visit_date: String, reason: String, body: String, next_visit_date: Option<String> },
    /// Nome e recapiti; il resto della scheda (data di nascita, codice fiscale, tutore...) resta com'è.
    #[serde(rename_all = "camelCase")]
    Contacts { last_name: String, first_name: String, phone: String, email: String, address: String },
    #[serde(rename_all = "camelCase")]
    Anamnesis { allergies: String, conditions: String, medications: String, clinical_notes: String },
}

/// Quello che il telefono mostra e corregge: risposta a ogni richiesta per la scheda.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PhoneCard {
    last_name: String,
    first_name: String,
    phone: String,
    email: String,
    address: String,
    allergies: String,
    conditions: String,
    medications: String,
    clinical_notes: String,
}

/// Messaggio per il telefono, con la maiuscola: "indirizzo email non valido" → "Indirizzo…".
fn phone_message(message: &str) -> SaveError {
    let mut chars = message.chars();
    let text = match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    };
    SaveError::Invalid(text)
}

/// Errore del database come lo vede il telefono: un messaggio da mostrare se è un dato non
/// accettato, altrimenti "riprova".
fn phone_db_error(e: crate::db::DbError) -> SaveError {
    let e = CommandError::from(e);
    match e.code {
        ErrorCode::InvalidInput | ErrorCode::PatientInTrash | ErrorCode::NotFound | ErrorCode::DuplicateFiscalCode => {
            phone_message(&e.message)
        }
        _ => {
            tracing::warn!(code = ?e.code, "dati dal telefono non salvati");
            SaveError::Failed
        }
    }
}

/// Nome da mostrare sul telefono, nell'ordine della scheda: "Rossi Mario".
pub(super) fn phone_label(last_name: &str, first_name: &str) -> String {
    let full = format!("{last_name} {first_name}");
    full.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_PHONE_LABEL_CHARS).collect()
}

impl AppCore {
    /// Apre il collegamento per la scheda `patient_id` (chiudendo un eventuale precedente).
    /// `on_change` riceve ogni cambiamento di stato, fino alla chiusura compresa; `on_locked`
    /// è chiamata quando il telefono ha bloccato l'archivio.
    pub fn phone_start(
        self: &Arc<Self>, patient_id: &str, on_change: impl Fn(PhoneStatus) + Send + 'static,
        on_locked: impl Fn() + Send + 'static,
    ) -> Res<PhoneLink> {
        let idle = self.get_preferences().phone_idle();
        self.phone_start_with(patient_id, Limits { idle, ..Limits::default() }, on_change, on_locked)
    }

    pub(super) fn phone_start_with(
        self: &Arc<Self>, patient_id: &str, limits: Limits, on_change: impl Fn(PhoneStatus) + Send + 'static,
        on_locked: impl Fn() + Send + 'static,
    ) -> Res<PhoneLink> {
        let p = self.with_db(|db| db.get_patient(patient_id))?;
        if p.deleted_at.is_some() {
            return Err(CommandError::new(ErrorCode::InvalidState, "Il paziente è nel cestino: ripristinalo prima di aggiungere foto."));
        }
        let ip = self.phone_ip.or_else(crate::phone::lan_ipv4).ok_or_else(|| {
            CommandError::new(
                ErrorCode::InvalidState,
                "Il computer non risulta collegato a una rete locale (Wi-Fi o cavo dello studio). Se usi una VPN, \
                 il telefono non può raggiungerlo.",
            )
        })?;
        let epoch = self.epoch.load(Ordering::SeqCst);
        let id = patient_id.to_string();
        let (w_save, w_alive, w_lock) = (Arc::downgrade(self), Arc::downgrade(self), Arc::downgrade(self));
        let w_record = Arc::downgrade(self);
        let save_id = id.clone();
        let record_id = id.clone();
        let status_id = id.clone();
        let hooks = Hooks {
            save: Box::new(move |item| match w_save.upgrade() {
                Some(core) => core.save_phone_file(&save_id, epoch, item),
                None => Err(SaveError::Locked),
            }),
            record: Box::new(move |json| match w_record.upgrade() {
                Some(core) => core.phone_record(&record_id, epoch, json),
                None => Err(SaveError::Locked),
            }),
            // solo la sessione che ha aperto il collegamento: una aperta dopo non si tocca
            lock: Box::new(move || {
                if let Some(core) = w_lock.upgrade().filter(|c| c.still_current(epoch)) {
                    let _ = core.lock();
                    on_locked();
                }
            }),
            alive: Box::new(move || Weak::upgrade(&w_alive).is_some_and(|c| c.still_current(epoch))),
            on_change: Box::new(move |s| on_change(PhoneStatus::from_snapshot(Some(status_id.clone()), Some(s)))),
        };
        let link = self
            .phone
            .start(&id, ip, &phone_label(&p.last_name, &p.first_name), limits, hooks)
            .map_err(|e| CommandError::new(ErrorCode::IoError, "Impossibile aprire il collegamento con il telefono.").with_detail(e.to_string()))?;
        tracing::info!("collegamento con il telefono aperto");
        let idle_minutes = limits.idle.map_or(0, |d| (d.as_secs() / 60) as u32);
        Ok(PhoneLink {
            session: link.session,
            url: link.url,
            address: link.address,
            qr_size: link.qr_size as u32,
            qr_modules: link.qr_modules,
            idle_minutes,
        })
    }

    /// "Disconnetti" o finestra chiusa, per il collegamento `session` (uno più recente resta
    /// aperto). Non serve l'archivio aperto: si può sempre chiudere.
    pub fn phone_stop(&self, session: u32) {
        self.phone.stop_session(session, End::Disconnected);
    }

    pub fn phone_status(&self) -> PhoneStatus {
        match self.phone.snapshot() {
            Some((id, s)) => PhoneStatus::from_snapshot(Some(id), Some(s)),
            None => PhoneStatus::from_snapshot(None, None),
        }
    }

    /// Richiesta per la scheda dal telefono: legge i dati da correggere, oppure salva una nota
    /// di seduta, nome e recapiti o l'anamnesi, e restituisce i dati aggiornati. Connessione
    /// propria, che segna il registro con `from_phone=1`; non rinvia il blocco.
    fn phone_record(&self, patient_id: &str, epoch: u64, json: &[u8]) -> Result<RecordReply, SaveError> {
        let _op = self.begin_op();
        if !self.still_current(epoch) {
            return Err(SaveError::Locked);
        }
        let req: PhoneRequest = serde_json::from_slice(json)
            .map_err(|_| SaveError::Invalid("Richiesta non valida: ricarica la pagina sul telefono.".into()))?;
        let keys = self.keystore.keys_quiet().map_err(|_| SaveError::Locked)?;
        let mut db = self.heavy_db(&keys).map_err(|_| SaveError::Failed)?;
        db.mark_audit("from_phone=1");
        let changed = match &req {
            // il telefono mostra dati e anamnesi: conta come apertura della scheda
            PhoneRequest::Read {} => {
                db.log_audit("VIEW_PATIENT", Some(patient_id), None).map_err(phone_db_error)?;
                false
            }
            PhoneRequest::Note { visit_date, reason, body, next_visit_date } => {
                let f = NoteFields {
                    visit_date,
                    reason,
                    body,
                    next_visit_date: next_visit_date.as_deref(),
                    document_ids: &[],
                    teeth: &[],
                };
                Self::check_note(&f).map_err(|e| phone_message(&e.message))?;
                db.add_note(patient_id, &f).map_err(phone_db_error)?;
                true
            }
            PhoneRequest::Contacts { last_name, first_name, phone, email, address } => {
                let p = db.get_patient(patient_id).map_err(phone_db_error)?;
                let guardian = p.guardian.as_ref().map(|g| GuardianFields {
                    role: &g.role,
                    name: &g.name,
                    fiscal_code: g.fiscal_code.as_deref(),
                    phone: g.phone.as_deref(),
                    email: g.email.as_deref(),
                });
                let f = PatientFields {
                    first_name,
                    last_name,
                    birth_date: &p.birth_date,
                    fiscal_code: p.fiscal_code.as_deref(),
                    phone: Some(phone),
                    email: Some(email),
                    address: Some(address),
                    sex: p.sex.as_deref(),
                    birth_place: p.birth_place.as_deref(),
                    birth_place_code: p.birth_place_code.as_deref(),
                    guardian,
                };
                Self::check_patient_fields(&f).map_err(|e| phone_message(&e.message))?;
                let same = (p.last_name.as_str(), p.first_name.as_str()) == (last_name.trim(), first_name.trim())
                    && p.phone.as_deref().unwrap_or("") == phone.trim()
                    && p.email.as_deref().unwrap_or("") == email.trim()
                    && p.address.as_deref().unwrap_or("") == address.trim();
                if !same {
                    db.update_patient(patient_id, &f).map_err(phone_db_error)?;
                }
                !same
            }
            PhoneRequest::Anamnesis { allergies, conditions, medications, clinical_notes } => {
                let before = db.get_anamnesis(patient_id).map_err(phone_db_error)?;
                let f = AnamnesisFields { allergies, conditions, medications, clinical_notes };
                let after = db.save_anamnesis(patient_id, &f).map_err(phone_db_error)?;
                after != before
            }
        };
        let card = Self::phone_card(&db, patient_id).map_err(phone_db_error)?;
        let json = Zeroizing::new(serde_json::to_vec(&card).map_err(|_| SaveError::Failed)?);
        Ok(RecordReply { json, changed })
    }

    fn phone_card(db: &crate::db::Db, patient_id: &str) -> Result<PhoneCard, crate::db::DbError> {
        let p = db.get_patient(patient_id)?;
        let a = db.get_anamnesis(patient_id)?;
        Ok(PhoneCard {
            last_name: p.last_name,
            first_name: p.first_name,
            phone: p.phone.unwrap_or_default(),
            email: p.email.unwrap_or_default(),
            address: p.address.unwrap_or_default(),
            allergies: a.allergies,
            conditions: a.conditions,
            medications: a.medications,
            clinical_notes: a.clinical_notes,
        })
    }

    /// Un file arrivato dal telefono nella categoria del suo tipo; restituisce la categoria.
    /// Solo con la stessa sessione con cui il collegamento è stato aperto; non rinvia il blocco.
    fn save_phone_file(&self, patient_id: &str, epoch: u64, item: Received<'_>) -> Result<&'static str, SaveError> {
        let _op = self.begin_op();
        if !self.still_current(epoch) {
            return Err(SaveError::Locked);
        }
        let keys = self.keystore.keys_quiet().map_err(|_| SaveError::Locked)?;
        let db = self.heavy_db(&keys).map_err(|_| SaveError::Failed)?;
        let name = phone_file_name(&item, local_time());
        let (mime, category) = phone_file_type(item.kind, &name, item.file);
        let req = UploadRequest { patient_id, original_filename: &name, mime_type: mime, category_tag: category };
        match self.storage.upload_document_with_details(&db, &keys, &req, item.file, Some("from_phone=1")) {
            Ok(_) => Ok(category),
            Err(e) => {
                let e = CommandError::from(e);
                tracing::warn!(code = ?e.code, "file dal telefono non salvato");
                if self.still_current(epoch) { Err(SaveError::Failed) } else { Err(SaveError::Locked) }
            }
        }
    }
}
