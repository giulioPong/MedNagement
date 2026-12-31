//! Impostazioni dell'archivio (tabella `settings`, MIGRATION_V2): solo quelle che non devono
//! poter essere cambiate modificando un file in chiaro.

use super::*;

/// Secondi dal 1970 dell'ultimo controllo completo riuscito della catena del registro.
pub const SETTING_AUDIT_FULL_CHECK_AT: &str = "audit_full_check_at";

/// Giorni dopo cui il cestino si svuota da solo (manutenzione all'apertura). Assente = mai.
pub const SETTING_TRASH_RETENTION_DAYS: &str = "trash_retention_days";

/// `0` = per eliminare definitivamente dal cestino non serve la password. Assente = serve.
pub const SETTING_TRASH_PURGE_PASSWORD: &str = "trash_purge_password";

/// Minuti di inattività prima del blocco, `0` = mai. Assente = mai scelto da quando sta qui.
pub const SETTING_IDLE_TIMEOUT_MINUTES: &str = "idle_timeout_minutes";

/// `0` = Win+L, blocco dello schermo e sospensione non bloccano l'archivio. Assente = lo bloccano.
pub const SETTING_LOCK_ON_SESSION_EVENTS: &str = "lock_on_session_events";

const KNOWN_SETTINGS: &[&str] = &[
    SETTING_AUDIT_FULL_CHECK_AT,
    SETTING_TRASH_RETENTION_DAYS,
    SETTING_TRASH_PURGE_PASSWORD,
    SETTING_IDLE_TIMEOUT_MINUTES,
    SETTING_LOCK_ON_SESSION_EVENTS,
];

impl Db {
    /// Versione dello schema (`user_version`): 2 dopo MIGRATION_V2.
    pub fn schema_version(&self) -> Result<u32> {
        Ok(self.conn.pragma_query_value(None, "user_version", |r| r.get(0))?)
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", params![key], |r| r.get(0))
            .optional()?)
    }

    /// `None` rimuove l'impostazione (torna al comportamento di serie).
    pub fn set_setting(&self, key: &str, value: Option<&str>) -> Result<()> {
        if !KNOWN_SETTINGS.contains(&key) {
            return Err(DbError::InvalidInput("impostazione sconosciuta"));
        }
        self.tx(|c| {
            match value {
                Some(v) => c.execute(
                    "INSERT INTO settings (key, value) VALUES (?1, ?2)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    params![key, v],
                )?,
                None => c.execute("DELETE FROM settings WHERE key = ?1", params![key])?,
            };
            Ok(())
        })
    }

    /// Blocco automatico scelto dallo studio: minuti (`0` = mai) e se blocca anche con Win+L e
    /// sospensione. `None` se non è mai stato salvato qui.
    pub fn lock_settings(&self) -> Result<Option<(u32, bool)>> {
        let Some(minutes) = self.get_setting(SETTING_IDLE_TIMEOUT_MINUTES)?.and_then(|v| v.parse().ok()) else { return Ok(None) };
        Ok(Some((minutes, self.get_setting(SETTING_LOCK_ON_SESSION_EVENTS)?.as_deref() != Some("0"))))
    }

    /// Le due voci insieme, o nessuna.
    pub fn set_lock_settings(&self, minutes: u32, on_session_events: bool) -> Result<()> {
        self.tx(|c| {
            for (key, value) in [
                (SETTING_IDLE_TIMEOUT_MINUTES, minutes.to_string()),
                (SETTING_LOCK_ON_SESSION_EVENTS, u8::from(on_session_events).to_string()),
            ] {
                c.execute(
                    "INSERT INTO settings (key, value) VALUES (?1, ?2)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    params![key, value],
                )?;
            }
            Ok(())
        })
    }

    /// Svuotamento automatico del cestino: giorni, `None` = mai. Valore illeggibile = mai
    /// (nel dubbio non si cancella niente).
    pub fn trash_retention_days(&self) -> Result<Option<u32>> {
        Ok(self.get_setting(SETTING_TRASH_RETENTION_DAYS)?.and_then(|v| v.parse::<u32>().ok()).filter(|d| *d >= 1))
    }

    /// Serve la password per eliminare definitivamente? Di serie sì; solo `0` la toglie.
    pub fn trash_purge_needs_password(&self) -> Result<bool> {
        Ok(self.get_setting(SETTING_TRASH_PURGE_PASSWORD)?.as_deref() != Some("0"))
    }
}
