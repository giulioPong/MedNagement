//! "Collega telefono": avvio e chiusura del collegamento (`crate::phone`), scheda aperta sul
//! computer che il telefono segue (`phone_patient`), salvataggio di quello che arriva (file con il nome scelto sul telefono,
//! note di seduta, dati del paziente, anamnesi e appuntamenti) e blocco dell'archivio chiesto dal telefono.
//! Nel registro degli accessi tutto quello che arriva dal telefono porta `from_phone=1`.
//!
//! Quello che si salva dal telefono conta come attività e rinvia il blocco, come usare il
//! computer. La pagina lasciata aperta no: senza invii l'archivio si blocca, e con lui si chiude
//! il collegamento.

use super::*;
use crate::db::{AppointmentFields, GuardianFields};
use serde::Deserialize;
use crate::phone::{End, Hooks, Kind, Limits, RecordReply, Received, SaveError, Snapshot, Target};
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
}

/// Stato del collegamento, anche come evento `phone-status`.
#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct PhoneStatus {
    /// Numero del collegamento (0 = nessuno): gli avvisi di uno vecchio si riconoscono.
    pub session: u32,
    pub active: bool,
    pub paired: bool,
    /// Il telefono si è fatto vivo da poco; se no è in pausa (schermo spento, fuori dal Wi-Fi).
    pub online: bool,
    /// Ultima scheda in cui il telefono ha salvato qualcosa: il PC la ricarica se è aperta.
    pub patient_id: Option<String>,
    /// Foto e documenti salvati.
    pub received: u32,
    /// Note, dati del paziente e anamnesi salvati dal telefono.
    pub updates: u32,
    /// Perché si è chiuso; `None` finché è aperto.
    pub ended: Option<End>,
}

impl PhoneStatus {
    fn from_snapshot(s: Option<Snapshot>) -> Self {
        let s = s.unwrap_or_default();
        PhoneStatus {
            session: s.session,
            active: s.session > 0 && s.ended.is_none(),
            paired: s.paired,
            online: s.online,
            patient_id: s.patient,
            received: s.received,
            updates: s.updates,
            ended: s.ended,
        }
    }
}

/// Lunghezza massima del nome mostrato sul telefono (caratteri).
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

/// Richiesta del telefono (JSON in `POST /scheda`, già decifrato) per la scheda che mostrava.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PhoneEnvelope {
    patient_id: String,
    /// Numero dell'invio: lo usa il server per non salvare due volte (`phone::Done`).
    #[serde(default, rename = "requestId")]
    _request_id: Option<String>,
    request: PhoneRequest,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
enum PhoneRequest {
    /// Dati attuali, da mostrare nei moduli del telefono.
    Read {},
    /// Nota di seduta nel diario clinico.
    #[serde(rename_all = "camelCase")]
    Note { visit_date: String, reason: String, body: String, next_visit_date: Option<String> },
    /// Nome e recapiti; il resto della scheda (data di nascita, codice fiscale, tutore...) resta com'è.
    /// `base`: la `contacts_version` ricevuta con i dati.
    #[serde(rename_all = "camelCase")]
    Contacts { base: Option<String>, last_name: String, first_name: String, phone: String, email: String, address: String },
    /// `base`: la `anamnesis_version` ricevuta con i dati.
    #[serde(rename_all = "camelCase")]
    Anamnesis { base: Option<String>, allergies: String, conditions: String, medications: String, clinical_notes: String },
    /// Orari già occupati di un giorno, per scegliere quando fissare. La risposta è `PhoneDay`.
    Day { day: String },
    /// Appuntamento per questo paziente.
    #[serde(rename_all = "camelCase")]
    Appointment { day: String, start_min: u16, duration_min: u16, reason: String },
}

/// Un giorno dell'agenda come lo vede il telefono: solo gli orari, mai di chi sono.
#[derive(Debug, Serialize)]
struct PhoneDay {
    /// Inizio e fine in minuti dalla mezzanotte, in ordine. Annullati e assenti non occupano.
    busy: Vec<(u16, u16)>,
}

/// Quello che il telefono mostra e corregge: risposta a ogni richiesta per la scheda.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PhoneCard {
    last_name: String,
    first_name: String,
    /// Solo da mostrare: si cambia dal computer.
    birth_date: String,
    phone: String,
    email: String,
    address: String,
    allergies: String,
    conditions: String,
    medications: String,
    clinical_notes: String,
    /// Versioni da ridare salvando: dicono da quali dati è partito il telefono.
    contacts_version: Option<String>,
    anamnesis_version: Option<String>,
    /// Non salvato: i dati erano cambiati sul computer. Gli altri campi sono quelli di adesso.
    conflict: bool,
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

/// La scheda aperta come la mostra il telefono in alto: chi è e a cosa è allergico.
fn phone_target(p: &crate::db::PatientRecord, a: &crate::db::Anamnesis) -> Target {
    Target {
        id: p.id.clone(),
        name: phone_label(&p.last_name, &p.first_name),
        birth_date: p.birth_date.clone(),
        allergies: a.allergies.clone(),
    }
}

/// Nome da mostrare sul telefono, nell'ordine della scheda: "Rossi Mario".
pub(super) fn phone_label(last_name: &str, first_name: &str) -> String {
    let full = format!("{last_name} {first_name}");
    full.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_PHONE_LABEL_CHARS).collect()
}

impl AppCore {
    /// Apre il collegamento (chiudendo un eventuale precedente). `on_change` riceve ogni cambiamento di stato, fino alla chiusura compresa; `on_locked`
    /// è chiamata quando il telefono ha bloccato l'archivio.
    pub fn phone_start(
        self: &Arc<Self>, on_change: impl Fn(PhoneStatus) + Send + 'static, on_locked: impl Fn() + Send + 'static,
    ) -> Res<PhoneLink> {
        self.auth()?;
        let ip = self.phone_ip.or_else(crate::phone::lan_ipv4).ok_or_else(|| {
            CommandError::new(
                ErrorCode::InvalidState,
                "Il computer non risulta collegato a una rete locale (Wi-Fi o cavo dello studio). Se usi una VPN, \
                 il telefono non può raggiungerlo.",
            )
        })?;
        let epoch = self.epoch.load(Ordering::SeqCst);
        let (w_save, w_alive, w_lock) = (Arc::downgrade(self), Arc::downgrade(self), Arc::downgrade(self));
        let (w_record, w_shown) = (Arc::downgrade(self), Arc::downgrade(self));
        let hooks = Hooks {
            save: Box::new(move |item| match w_save.upgrade() {
                Some(core) => core.save_phone_file(epoch, item),
                None => Err(SaveError::Locked),
            }),
            record: Box::new(move |json| match w_record.upgrade() {
                Some(core) => core.phone_record(epoch, json),
                None => Err(SaveError::Locked),
            }),
            shown: Box::new(move |id| w_shown.upgrade().is_some_and(|core| core.phone_shown(epoch, id))),
            // solo la sessione che ha aperto il collegamento: una aperta dopo non si tocca
            lock: Box::new(move || {
                if let Some(core) = w_lock.upgrade().filter(|c| c.still_current(epoch)) {
                    let _ = core.lock();
                    on_locked();
                }
            }),
            alive: Box::new(move || Weak::upgrade(&w_alive).is_some_and(|c| c.still_current(epoch))),
            on_change: Box::new(move |s| on_change(PhoneStatus::from_snapshot(Some(s)))),
        };
        self.phone.set_agenda(self.get_preferences().agenda);
        let link = self
            .phone
            .start(ip, Limits::default(), hooks)
            .map_err(|e| CommandError::new(ErrorCode::IoError, "Impossibile aprire il collegamento con il telefono.").with_detail(e.to_string()))?;
        tracing::info!("collegamento con il telefono aperto");
        Ok(PhoneLink {
            session: link.session,
            url: link.url,
            address: link.address,
            qr_size: link.qr_size as u32,
            qr_modules: link.qr_modules,
        })
    }

    /// Scheda aperta adesso sul computer (`None` = nessuna): il telefono collegato la segue.
    /// Restituisce nome e data di nascita che mostra. Le schede nel cestino non si seguono.
    pub fn phone_patient(&self, patient_id: Option<&str>) -> Res<Option<PhonePatientDto>> {
        let Some(id) = patient_id else {
            self.phone.set_target(None);
            return Ok(None);
        };
        let found = self.with_db(|db| Ok((db.get_patient(id)?, db.get_anamnesis(id)?)));
        // anche con un errore: il telefono non deve restare sulla scheda di prima
        let target = found.as_ref().ok().filter(|(p, _)| p.deleted_at.is_none()).map(|(p, a)| phone_target(p, a));
        let shown = target.as_ref().map(|t| PhonePatientDto { name: t.name.clone(), birth_date: t.birth_date.clone() });
        self.phone.set_target(target);
        found.map(|_| shown)
    }

    /// Dati cambiati sul PC nella scheda che il telefono sta mostrando: un'allergia appena
    /// scritta deve comparire subito anche là. Un errore qui non annulla il salvataggio.
    pub(super) fn phone_refresh(&self, patient_id: &str) {
        if !self.phone.is_target(patient_id) {
            return;
        }
        match self.with_db(|db| Ok((db.get_patient(patient_id)?, db.get_anamnesis(patient_id)?))) {
            Ok((p, a)) => self.phone.refresh_target(phone_target(&p, &a)),
            Err(e) => tracing::warn!(code = ?e.code, "scheda sul telefono non aggiornata"),
        }
    }

    /// "Disconnetti", per il collegamento `session` (uno più recente resta
    /// aperto). Non serve l'archivio aperto: si può sempre chiudere.
    pub fn phone_stop(&self, session: u32) {
        self.phone.stop_session(session, End::Disconnected);
    }

    pub fn phone_status(&self) -> PhoneStatus {
        PhoneStatus::from_snapshot(self.phone.snapshot())
    }

    /// Il telefono scrive e legge solo nelle schede aperte sul computer da quando è collegato.
    fn phone_may_use(&self, patient_id: &str) -> Result<(), SaveError> {
        if self.phone.was_opened(patient_id) {
            return Ok(());
        }
        Err(SaveError::Invalid("Questa scheda non è stata aperta sul computer: aprila e riprova.".into()))
    }

    /// Nome, data di nascita e allergie della scheda aperta stanno per andare al telefono: conta
    /// come apertura della scheda, con `from_phone=1`. Falso se non si è potuto registrare.
    fn phone_shown(&self, epoch: u64, patient_id: &str) -> bool {
        let _op = self.begin_op();
        if !self.still_current(epoch) {
            return false;
        }
        let logged = self.keystore.keys_quiet().map_err(CommandError::from).and_then(|keys| {
            let mut db = self.heavy_db(&keys)?;
            db.mark_audit("from_phone=1");
            Ok(db.log_audit("VIEW_PATIENT", Some(patient_id), None)?)
        });
        if let Err(e) = &logged {
            tracing::warn!(code = ?e.code, "scheda non mandata al telefono: registro non scritto");
        }
        logged.is_ok()
    }

    /// Qualcosa salvato dal telefono: chi lavora c'è, il blocco per inattività riparte da capo.
    fn phone_activity(&self) {
        let _ = self.keystore.keys();
    }

    /// Richiesta per la scheda dal telefono: legge i dati da correggere, oppure salva una nota
    /// di seduta, nome e recapiti o l'anamnesi, e restituisce i dati aggiornati. Connessione
    /// propria, che segna il registro con `from_phone=1`. Solo le scritture rinviano il blocco.
    fn phone_record(&self, epoch: u64, json: &[u8]) -> Result<RecordReply, SaveError> {
        let _op = self.begin_op();
        if !self.still_current(epoch) {
            return Err(SaveError::Locked);
        }
        let PhoneEnvelope { patient_id, request: req, .. } = serde_json::from_slice(json)
            .map_err(|_| SaveError::Invalid("Richiesta non valida: ricarica la pagina sul telefono.".into()))?;
        let patient_id = patient_id.as_str();
        self.phone_may_use(patient_id)?;
        let keys = self.keystore.keys_quiet().map_err(|_| SaveError::Locked)?;
        if matches!(req, PhoneRequest::Day { .. } | PhoneRequest::Appointment { .. }) && !self.get_preferences().agenda {
            return Err(SaveError::Invalid("L'agenda è disattivata nelle Impostazioni del computer.".into()));
        }
        let mut db = self.heavy_db(&keys).map_err(|_| SaveError::Failed)?;
        db.mark_audit("from_phone=1");
        if let PhoneRequest::Day { day } = &req {
            let list = db.list_appointments(day).map_err(phone_db_error)?;
            let busy = list
                .iter()
                .filter(|a| matches!(a.status.as_str(), "fissato" | "completato"))
                .map(|a| (a.start_min, a.start_min + a.duration_min))
                .collect();
            let json = serde_json::to_vec(&PhoneDay { busy }).map_err(|_| SaveError::Failed)?;
            return Ok(RecordReply { json: Zeroizing::new(json), changed: None });
        }
        // dati cambiati sul computer dopo la lettura del telefono: non si salva niente e la
        // risposta (cifrata) porta quelli di adesso, da confrontare con quelli scritti
        let mut conflict = false;
        let mut saved = |r: Result<(), crate::db::DbError>| match r {
            Ok(()) => Ok(true),
            Err(crate::db::DbError::StaleData) => {
                conflict = true;
                Ok(false)
            }
            Err(e) => Err(phone_db_error(e)),
        };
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
            PhoneRequest::Contacts { base, last_name, first_name, phone, email, address } => {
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
                !same && saved(db.update_patient_from(patient_id, base.as_deref(), &f))?
            }
            PhoneRequest::Anamnesis { base, allergies, conditions, medications, clinical_notes } => {
                let before = db.get_anamnesis(patient_id).map_err(phone_db_error)?;
                let f = AnamnesisFields { allergies, conditions, medications, clinical_notes };
                let mut after = before.clone();
                saved(db.save_anamnesis_from(patient_id, base.as_deref(), &f).map(|a| after = a))?;
                after != before
            }
            PhoneRequest::Appointment { day, start_min, duration_min, reason } => {
                let f = AppointmentFields {
                    patient_id: Some(patient_id),
                    label: "",
                    day,
                    start_min: *start_min,
                    duration_min: *duration_min,
                    reason,
                };
                Self::check_appointment(&f).map_err(|e| phone_message(&e.message))?;
                db.add_appointment(&f).map_err(phone_db_error)?;
                true
            }
            PhoneRequest::Day { .. } => false, // già risposto sopra
        };
        let card = PhoneCard { conflict, ..Self::phone_card(&db, patient_id).map_err(phone_db_error)? };
        let json = Zeroizing::new(serde_json::to_vec(&card).map_err(|_| SaveError::Failed)?);
        if !matches!(req, PhoneRequest::Read {}) {
            self.phone_activity();
        }
        self.phone.refresh_target(Target {
            id: patient_id.to_string(),
            name: phone_label(&card.last_name, &card.first_name),
            birth_date: card.birth_date.clone(),
            allergies: card.allergies.clone(),
        });
        Ok(RecordReply { json, changed: changed.then(|| patient_id.to_string()) })
    }

    fn phone_card(db: &crate::db::Db, patient_id: &str) -> Result<PhoneCard, crate::db::DbError> {
        let p = db.get_patient(patient_id)?;
        let a = db.get_anamnesis(patient_id)?;
        Ok(PhoneCard {
            last_name: p.last_name,
            first_name: p.first_name,
            birth_date: p.birth_date,
            phone: p.phone.unwrap_or_default(),
            email: p.email.unwrap_or_default(),
            address: p.address.unwrap_or_default(),
            allergies: a.allergies,
            conditions: a.conditions,
            medications: a.medications,
            clinical_notes: a.clinical_notes,
            contacts_version: p.updated_at,
            anamnesis_version: a.updated_at,
            conflict: false,
        })
    }

    /// Un file arrivato dal telefono nella categoria del suo tipo; restituisce la categoria.
    /// Solo con la stessa sessione con cui il collegamento è stato aperto.
    fn save_phone_file(&self, epoch: u64, item: Received<'_>) -> Result<&'static str, SaveError> {
        let _op = self.begin_op();
        if !self.still_current(epoch) {
            return Err(SaveError::Locked);
        }
        self.phone_may_use(item.patient)?;
        let keys = self.keystore.keys_quiet().map_err(|_| SaveError::Locked)?;
        let db = self.heavy_db(&keys).map_err(|_| SaveError::Failed)?;
        let name = phone_file_name(&item, local_time());
        let (mime, category) = phone_file_type(item.kind, &name, item.file);
        let req = UploadRequest { patient_id: item.patient, original_filename: &name, mime_type: mime, category_tag: category };
        match self.storage.upload_document_with_details(&db, &keys, &req, item.file, Some("from_phone=1")) {
            Ok(_) => {
                self.phone_activity();
                Ok(category)
            }
            Err(e) => {
                let e = CommandError::from(e);
                tracing::warn!(code = ?e.code, "file dal telefono non salvato");
                if self.still_current(epoch) { Err(SaveError::Failed) } else { Err(SaveError::Locked) }
            }
        }
    }
}
