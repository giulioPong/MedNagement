//! Impostazioni del cestino: svuotamento automatico (di serie mai) e password per
//! l'eliminazione definitiva (di serie sì). Stanno nel database cifrato, non in un file in
//! chiaro: chi accede alla cartella non deve poter togliere la password con un editor di
//! testo. Cambiarle chiede sempre la password dell'archivio.

use super::*;
use crate::db::{SETTING_TRASH_PURGE_PASSWORD, SETTING_TRASH_RETENTION_DAYS};

/// Giorni proposti per lo svuotamento automatico.
pub const TRASH_RETENTION_CHOICES: [u32; 5] = [30, 60, 90, 180, 365];

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "TrashSettings")]
#[serde(rename_all = "camelCase")]
pub struct TrashSettingsDto {
    /// Giorni dopo cui il cestino si svuota da solo; `None` = mai.
    pub retention_days: Option<u32>,
    /// Serve la password per eliminare definitivamente.
    pub require_password: bool,
}

impl AppCore {
    pub fn trash_settings(&self) -> Res<TrashSettingsDto> {
        self.with_db(|db| Ok(TrashSettingsDto { retention_days: db.trash_retention_days()?, require_password: db.trash_purge_needs_password()? }))
    }

    pub fn set_trash_settings(&self, password: &str, retention_days: Option<u32>, require_password: bool) -> Res<TrashSettingsDto> {
        self.auth()?;
        if let Some(d) = retention_days {
            if !TRASH_RETENTION_CHOICES.contains(&d) {
                return Err(CommandError::invalid("Tempo di svuotamento non valido."));
            }
        }
        self.check_password(password)?;
        self.with_db(|db| {
            db.set_setting(SETTING_TRASH_RETENTION_DAYS, retention_days.map(|d| d.to_string()).as_deref())?;
            db.set_setting(SETTING_TRASH_PURGE_PASSWORD, if require_password { None } else { Some("0") })
        })?;
        tracing::info!(retention_days = ?retention_days, require_password, "impostazioni del cestino cambiate");
        self.trash_settings()
    }
}
