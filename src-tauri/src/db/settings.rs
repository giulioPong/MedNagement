//! Impostazioni dell'archivio (tabella `settings`, MIGRATION_V2): solo quelle che non devono
//! poter essere cambiate modificando un file in chiaro.

use super::*;

/// Giorni dopo cui il cestino si svuota da solo. Assente = solo eliminazione manuale.
pub const SETTING_TRASH_RETENTION_DAYS: &str = "trash_retention_days";

#[cfg_attr(not(test), allow(dead_code))]
const KNOWN_SETTINGS: &[&str] = &[SETTING_TRASH_RETENTION_DAYS];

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
    #[cfg_attr(not(test), allow(dead_code))]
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

    /// Conservazione del cestino in giorni; `None` (di serie) = nulla si elimina da solo.
    /// Un valore illeggibile vale come `None`: nel dubbio non si cancella niente.
    pub fn trash_retention_days(&self) -> Result<Option<u32>> {
        Ok(self
            .get_setting(SETTING_TRASH_RETENTION_DAYS)?
            .and_then(|v| v.parse::<u32>().ok())
            .filter(|d| *d >= 1))
    }
}
