//! "Foto dal telefono" dalla scheda del paziente: avvio e chiusura del collegamento
//! (`crate::phone`) e salvataggio delle foto ricevute nella categoria Foto.
//!
//! Le foto dal telefono non contano come attività: un computer lasciato sbloccato alla
//! scrivania si blocca comunque per inattività, e con lui si chiude il collegamento.

use super::*;
use crate::phone::{End, Hooks, Limits, SaveError, Snapshot};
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
    /// Scheda a cui vanno le foto; `None` se non è mai stato aperto un collegamento.
    pub patient_id: Option<String>,
    pub active: bool,
    pub paired: bool,
    pub photos: u32,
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
            photos: s.photos,
            ended: s.ended,
        }
    }
}

/// Iniziali da mostrare sul telefono, nell'ordine della scheda ("Rossi Mario" → "R. M.").
fn initials(last_name: &str, first_name: &str) -> String {
    [last_name, first_name]
        .iter()
        .filter_map(|n| n.trim().chars().next())
        .map(|c| format!("{}.", c.to_uppercase()))
        .collect::<Vec<_>>()
        .join(" ")
}

impl AppCore {
    /// Apre il collegamento per la scheda `patient_id` (chiudendo un eventuale precedente).
    /// `on_change` riceve ogni cambiamento di stato, fino alla chiusura compresa.
    pub fn phone_start(
        self: &Arc<Self>, patient_id: &str, on_change: impl Fn(PhoneStatus) + Send + 'static,
    ) -> Res<PhoneLink> {
        self.phone_start_with(patient_id, Limits::default(), on_change)
    }

    pub(super) fn phone_start_with(
        self: &Arc<Self>, patient_id: &str, limits: Limits, on_change: impl Fn(PhoneStatus) + Send + 'static,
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
        let (w_save, w_alive) = (Arc::downgrade(self), Arc::downgrade(self));
        let save_id = id.clone();
        let status_id = id.clone();
        let hooks = Hooks {
            save: Box::new(move |jpeg| match w_save.upgrade() {
                Some(core) => core.save_phone_photo(&save_id, epoch, jpeg),
                None => Err(SaveError::Locked),
            }),
            alive: Box::new(move || Weak::upgrade(&w_alive).is_some_and(|c| c.still_current(epoch))),
            on_change: Box::new(move |s| on_change(PhoneStatus::from_snapshot(Some(status_id.clone()), Some(s)))),
        };
        let link = self
            .phone
            .start(&id, ip, &initials(&p.last_name, &p.first_name), limits, hooks)
            .map_err(|e| CommandError::new(ErrorCode::IoError, "Impossibile aprire il collegamento con il telefono.").with_detail(e.to_string()))?;
        tracing::info!("collegamento con il telefono aperto");
        Ok(PhoneLink { session: link.session, url: link.url, address: link.address, qr_size: link.qr_size as u32, qr_modules: link.qr_modules })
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

    /// Una foto arrivata dal telefono (JPEG già verificato) nella categoria Foto. Solo con la
    /// stessa sessione con cui il collegamento è stato aperto; non rinvia il blocco.
    fn save_phone_photo(&self, patient_id: &str, epoch: u64, jpeg: &[u8]) -> Result<(), SaveError> {
        let _op = self.begin_op();
        if !self.still_current(epoch) {
            return Err(SaveError::Locked);
        }
        let keys = self.keystore.keys_quiet().map_err(|_| SaveError::Locked)?;
        let db = self.heavy_db(&keys).map_err(|_| SaveError::Failed)?;
        let name = match local_time() {
            Some([y, mo, d, h, mi, s]) => format!("Foto dal telefono {y:04}-{mo:02}-{d:02} {h:02}.{mi:02}.{s:02}.jpg"),
            None => "Foto dal telefono.jpg".to_string(),
        };
        let req = UploadRequest { patient_id, original_filename: &name, mime_type: "image/jpeg", category_tag: "Foto" };
        match self.storage.upload_document_with_details(&db, &keys, &req, jpeg, Some("from_phone=1")) {
            Ok(_) => Ok(()),
            Err(e) => {
                let e = CommandError::from(e);
                tracing::warn!(code = ?e.code, "foto dal telefono non salvata");
                if self.still_current(epoch) { Err(SaveError::Failed) } else { Err(SaveError::Locked) }
            }
        }
    }
}
