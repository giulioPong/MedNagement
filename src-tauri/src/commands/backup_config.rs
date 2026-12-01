//! Backup notturno configurato dalle Impostazioni: cartella (di solito un disco esterno),
//! ora, attività pianificata di Windows (`scheduled_task`) e "Esegui adesso". La copia vera
//! la fa `backup::backup_full`, sia dall'attività sia da qui.
//!
//! La configurazione sta in `backup.json` nella cartella dei dati, separata da
//! `preferences.json`: le Impostazioni salvano le preferenze tutte insieme e non devono
//! poterla sovrascrivere con una copia vecchia.

use super::*;
use crate::backup::{self as bk, LastBackup};
use crate::scheduled_task;
use serde::Deserialize;

pub const BACKUP_CONFIG_FILE: &str = "backup.json";
pub const DEFAULT_BACKUP_TIME: &str = "20:00";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupConfig {
    folder: String,
    time: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupConfigDto {
    /// Cartella scelta, se il backup è configurato.
    pub folder: Option<String>,
    /// `HH:MM`
    pub time: String,
    /// L'attività pianificata di Windows esiste.
    pub task_active: bool,
    /// La cartella scelta oggi è raggiungibile (il disco è collegato).
    pub folder_available: bool,
    /// Stesso disco dei dati: non protegge da un guasto del disco.
    pub same_disk: bool,
}

/// `HH:MM` → (ore, minuti).
fn parse_time(t: &str) -> Option<(u8, u8)> {
    let (h, m) = t.trim().split_once(':')?;
    let (h, m) = (h.parse::<u8>().ok()?, m.parse::<u8>().ok()?);
    (h < 24 && m < 60).then_some((h, m))
}

/// Lettera del disco (`C:`), o la prima parte del percorso se non c'è.
fn disk_of(p: &Path) -> String {
    match p.components().next() {
        Some(std::path::Component::Prefix(pre)) => pre.as_os_str().to_string_lossy().to_uppercase(),
        Some(c) => c.as_os_str().to_string_lossy().into_owned(),
        None => String::new(),
    }
}

impl AppCore {
    fn backup_config_path(&self) -> PathBuf {
        self.data_dir().join(BACKUP_CONFIG_FILE)
    }

    fn read_backup_config(&self) -> Option<BackupConfig> {
        serde_json::from_slice(&fs::read(self.backup_config_path()).ok()?).ok()
    }

    pub fn backup_config(&self) -> Res<BackupConfigDto> {
        self.auth()?;
        let cfg = self.read_backup_config();
        let folder = cfg.as_ref().map(|c| PathBuf::from(&c.folder));
        Ok(BackupConfigDto {
            folder_available: folder.as_ref().is_some_and(|f| f.is_dir()),
            same_disk: folder.as_ref().is_some_and(|f| disk_of(f) == disk_of(self.data_dir())),
            folder: cfg.as_ref().map(|c| c.folder.clone()),
            time: cfg.map(|c| c.time).unwrap_or_else(|| DEFAULT_BACKUP_TIME.into()),
            task_active: scheduled_task::exists(),
        })
    }

    /// Salva cartella e ora, crea (o aggiorna) l'attività pianificata e fa subito il primo
    /// backup. `exe`: l'eseguibile che l'attività avvierà con `--backup`.
    pub fn configure_backup(&self, folder: &str, time: &str, exe: &Path) -> Res<LastBackup> {
        self.auth()?;
        let (h, m) = parse_time(time).ok_or_else(|| CommandError::invalid("Ora non valida (usa HH:MM)."))?;
        let dir = PathBuf::from(folder.trim());
        if !dir.is_dir() {
            return Err(CommandError::invalid("La cartella non esiste: collega il disco del backup e riprova."));
        }
        if let (Ok(d), Ok(data)) = (fs::canonicalize(&dir), fs::canonicalize(self.data_dir())) {
            if d.starts_with(&data) {
                return Err(CommandError::invalid("Scegli una cartella fuori da quella dei dati di MedNagement, meglio su un disco esterno."));
            }
        }
        scheduled_task::create(exe, &dir, h, m).map_err(|e| {
            tracing::warn!(error = %e, "attività pianificata non creata");
            CommandError::new(ErrorCode::IoError, "Non è stato possibile creare l'attività pianificata di Windows.")
        })?;
        let cfg = BackupConfig { folder: dir.to_string_lossy().into_owned(), time: format!("{h:02}:{m:02}") };
        let json = serde_json::to_vec_pretty(&cfg).map_err(|_| CommandError::new(ErrorCode::Internal, "Configurazione non salvata."))?;
        write_replace_synced(&self.backup_config_path(), &json)
            .map_err(|_| CommandError::new(ErrorCode::IoError, "Non è stato possibile salvare la configurazione del backup."))?;
        tracing::info!(hour = h, minute = m, "backup notturno configurato");
        self.run_backup_now()
    }

    /// Backup completo adesso, nella cartella configurata. Prima si aggiorna lo snapshot
    /// dell'app, così la copia contiene anche le ultime modifiche. L'esito (anche un errore,
    /// per esempio il disco scollegato) finisce in `backup-last.json` come per l'attività.
    pub fn run_backup_now(&self) -> Res<LastBackup> {
        let _op = self.begin_op();
        self.auth()?;
        let cfg = self.read_backup_config().ok_or_else(|| CommandError::new(ErrorCode::InvalidState, "Il backup non è configurato."))?;
        self.snapshot_db()?;
        let started = Instant::now();
        let result = bk::backup_full(self.data_dir(), Path::new(&cfg.folder));
        let ms = started.elapsed().as_millis();
        let (ok, line) = match &result {
            Ok(o) => (true, o.summary(ms)),
            Err(e) => (false, format!("ERRORE {e} (dopo {ms} ms)")),
        };
        bk::record_last_backup(self.data_dir(), ok, &line);
        tracing::info!(ok, "backup eseguito dalle Impostazioni");
        match result {
            Ok(_) => LastBackup::read(self.data_dir()).ok_or_else(|| CommandError::new(ErrorCode::IoError, "Esito del backup non salvato.")),
            Err(e) => Err(CommandError::new(ErrorCode::IoError, &format!("Backup non riuscito: {e}."))),
        }
    }

    /// Toglie l'attività pianificata e la configurazione. Il backup già fatto resta dov'è.
    pub fn disable_backup(&self) -> Res<()> {
        self.auth()?;
        scheduled_task::delete().map_err(|_| CommandError::new(ErrorCode::IoError, "Non è stato possibile togliere l'attività pianificata."))?;
        match fs::remove_file(self.backup_config_path()) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(CommandError::new(ErrorCode::IoError, "Non è stato possibile togliere la configurazione del backup."))
            }
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn ora_e_disco() {
        assert_eq!(parse_time("20:00"), Some((20, 0)));
        assert_eq!(parse_time(" 7:05 "), Some((7, 5)));
        assert_eq!(parse_time("24:00"), None);
        assert_eq!(parse_time("20"), None);
        assert_eq!(parse_time("ab:cd"), None);
        #[cfg(windows)]
        {
            assert_eq!(disk_of(Path::new(r"c:\Users\x")), "C:");
            assert_eq!(disk_of(Path::new(r"E:\Backup")), "E:");
        }
    }
}
