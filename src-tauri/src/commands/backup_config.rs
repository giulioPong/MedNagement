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
/// Un'ora prima della chiusura tipica degli studi; se a quell'ora il computer è spento il
/// backup parte alla riaccensione.
pub const DEFAULT_BACKUP_TIME: &str = "19:00";

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupConfig {
    folder: String,
    time: String,
    /// `false` dopo "Disattiva": l'app non lo riattiva da sola.
    #[serde(default = "yes")]
    enabled: bool,
}

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "BackupConfig")]
#[serde(rename_all = "camelCase")]
pub struct BackupConfigDto {
    /// Backup notturno attivo.
    pub enabled: bool,
    /// Cartella usata (o, se disattivato, quella che si userebbe).
    pub folder: Option<String>,
    /// `HH:MM`
    pub time: String,
    /// L'attività pianificata di Windows esiste.
    pub task_active: bool,
    /// La cartella scelta oggi è raggiungibile (il disco è collegato).
    pub folder_available: bool,
    /// Stesso disco dei dati: non protegge da un guasto del disco.
    pub same_disk: bool,
    /// Cartella predefinita (quella dell'utente di Windows).
    pub default_folder: Option<String>,
}

/// Cartella predefinita del backup: quella dell'utente di Windows (`C:\Users\<nome>`), dove
/// nasce `MedNagement-backup`. Non Documenti o Desktop, spesso sincronizzati con OneDrive: i
/// dati dei pazienti non devono finire nel cloud, nemmeno cifrati.
pub fn default_backup_folder() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(PathBuf::from).filter(|p| p.is_dir())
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

fn task_error(e: String) -> CommandError {
    tracing::warn!(error = %e, "attività pianificata non creata");
    CommandError::new(ErrorCode::IoError, "Non è stato possibile creare l'attività pianificata di Windows.")
}

impl AppCore {
    fn backup_config_path(&self) -> PathBuf {
        self.data_dir().join(BACKUP_CONFIG_FILE)
    }

    fn read_backup_config(&self) -> Option<BackupConfig> {
        serde_json::from_slice(&fs::read(self.backup_config_path()).ok()?).ok()
    }

    fn write_backup_config(&self, cfg: &BackupConfig) -> Res<()> {
        let json = serde_json::to_vec_pretty(cfg).map_err(|_| CommandError::new(ErrorCode::Internal, "Configurazione non salvata."))?;
        write_replace_synced(&self.backup_config_path(), &json)
            .map_err(|_| CommandError::new(ErrorCode::IoError, "Non è stato possibile salvare la configurazione del backup."))
    }

    pub fn backup_config(&self) -> Res<BackupConfigDto> {
        self.auth()?;
        let default = default_backup_folder();
        let cfg = self.read_backup_config();
        let enabled = cfg.as_ref().is_some_and(|c| c.enabled);
        let folder = cfg.as_ref().map(|c| PathBuf::from(&c.folder)).or_else(|| default.clone());
        Ok(BackupConfigDto {
            enabled,
            folder_available: folder.as_ref().is_some_and(|f| f.is_dir()),
            same_disk: folder.as_ref().is_some_and(|f| disk_of(f) == disk_of(self.data_dir())),
            folder: folder.map(|f| f.to_string_lossy().into_owned()),
            time: cfg.map(|c| c.time).unwrap_or_else(|| DEFAULT_BACKUP_TIME.into()),
            task_active: scheduled_task::exists(),
            default_folder: default.map(|f| f.to_string_lossy().into_owned()),
        })
    }

    /// Cartella del backup notturno, se è attivo.
    pub(super) fn active_backup_folder(&self) -> Option<PathBuf> {
        self.read_backup_config().filter(|c| c.enabled).map(|c| PathBuf::from(c.folder))
    }

    /// Controlla la cartella, crea (o aggiorna) l'attività e salva la configurazione attiva.
    fn schedule_backup(&self, dir: &Path, h: u8, m: u8, exe: &Path) -> Res<()> {
        if !dir.is_dir() {
            return Err(CommandError::invalid("La cartella non esiste: collega il disco del backup e riprova."));
        }
        if let (Ok(d), Ok(data)) = (fs::canonicalize(dir), fs::canonicalize(self.data_dir()))
            && d.starts_with(&data)
        {
            return Err(CommandError::invalid("Scegli una cartella fuori da quella dei dati di MedNagement, meglio su un disco esterno."));
        }
        scheduled_task::create(exe, dir, h, m).map_err(task_error)?;
        self.write_backup_config(&BackupConfig { folder: dir.to_string_lossy().into_owned(), time: format!("{h:02}:{m:02}"), enabled: true })?;
        tracing::info!(hour = h, minute = m, "backup notturno configurato");
        Ok(())
    }

    /// Salva cartella e ora, crea (o aggiorna) l'attività pianificata e fa subito un backup.
    /// `exe`: l'eseguibile che l'attività avvierà con `--backup`.
    pub fn configure_backup(&self, folder: &str, time: &str, exe: &Path) -> Res<LastBackup> {
        self.auth()?;
        let (h, m) = parse_time(time).ok_or_else(|| CommandError::invalid("Ora non valida (usa HH:MM)."))?;
        self.schedule_backup(&PathBuf::from(folder.trim()), h, m, exe)?;
        self.log_setting("backup=1");
        self.run_backup_now()
    }

    /// All'apertura dell'archivio: se il backup non è mai stato configurato lo attiva con
    /// cartella e ora predefinite (`Ok(true)`: il chiamante fa subito il primo backup); se è
    /// attivo ma l'attività di Windows è sparita la ricrea. Dopo "Disattiva" non fa nulla.
    pub fn ensure_backup_configured(&self, exe: &Path) -> Res<bool> {
        self.auth()?;
        match self.read_backup_config() {
            Some(c) if !c.enabled => Ok(false),
            Some(c) => {
                if !scheduled_task::exists() {
                    let (h, m) = parse_time(&c.time).unwrap_or((19, 0));
                    scheduled_task::create(exe, Path::new(&c.folder), h, m).map_err(task_error)?;
                    tracing::info!("attività del backup notturno ricreata");
                }
                Ok(false)
            }
            None => {
                let dir = default_backup_folder()
                    .ok_or_else(|| CommandError::new(ErrorCode::InvalidState, "Cartella dell'utente non trovata."))?;
                self.schedule_backup(&dir, 19, 0, exe)?;
                Ok(true)
            }
        }
    }

    /// Backup completo adesso, nella cartella configurata. Prima si aggiorna lo snapshot
    /// dell'app, così la copia contiene anche le ultime modifiche. L'esito (anche un errore,
    /// per esempio il disco scollegato) finisce in `backup-last.json` come per l'attività.
    pub fn run_backup_now(&self) -> Res<LastBackup> {
        let _op = self.begin_op();
        self.auth()?;
        let cfg = self
            .read_backup_config()
            .filter(|c| c.enabled)
            .ok_or_else(|| CommandError::new(ErrorCode::InvalidState, "Il backup notturno non è attivo."))?;
        self.snapshot_db()?;
        let started = Instant::now();
        let result = bk::backup_full(self.data_dir(), Path::new(&cfg.folder));
        let ms = started.elapsed().as_millis();
        let (ok, warning, line) = match &result {
            Ok(o) => (true, o.needs_attention(), o.summary(ms)),
            Err(e) => (false, false, format!("ERRORE {e} (dopo {ms} ms)")),
        };
        bk::record_last_backup(self.data_dir(), ok, warning, &line);
        tracing::info!(ok, warning, "backup eseguito dall'app");
        match result {
            Ok(_) => LastBackup::read(self.data_dir()).ok_or_else(|| CommandError::new(ErrorCode::IoError, "Esito del backup non salvato.")),
            Err(e) => Err(CommandError::new(ErrorCode::IoError, &format!("Backup non riuscito: {e}."))),
        }
    }

    /// Toglie l'attività pianificata e ricorda la scelta (l'app non riattiva il backup da
    /// sola). Le copie già fatte restano dove sono.
    pub fn disable_backup(&self) -> Res<()> {
        self.auth()?;
        scheduled_task::delete().map_err(|_| CommandError::new(ErrorCode::IoError, "Non è stato possibile togliere l'attività pianificata."))?;
        let cfg = match self.read_backup_config() {
            Some(c) => BackupConfig { enabled: false, ..c },
            None => BackupConfig {
                folder: default_backup_folder().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default(),
                time: DEFAULT_BACKUP_TIME.into(),
                enabled: false,
            },
        };
        self.write_backup_config(&cfg)?;
        self.log_setting("backup=0");
        tracing::info!("backup notturno disattivato");
        Ok(())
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
