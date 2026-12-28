//! Disinstallazione dalle Impostazioni, con la scelta di cosa fare dell'archivio:
//! - conservarlo sul computer (di serie: reinstallando si ritrova tutto);
//! - salvarne una copia completa in un file ZIP e poi eliminarlo dal computer;
//! - eliminarlo senza copia.
//!
//! La copia ZIP contiene l'archivio COSÌ COM'È, cifrato: database, documenti `.enc`, chiavi
//! avvolte (`vault.meta`, `vault.recovery`), checkpoint del registro e preferenze. Si apre solo
//! con la password (o la chiave di recupero) e si rimette al suo posto con le istruzioni del
//! `LEGGIMI.txt` incluso. Nessun dato in chiaro esce dall'app.
//!
//! I dati li cancella il disinstallatore (NSIS, `windows/installer-hooks.nsh`), dopo che l'app
//! si è chiusa, solo se trova il segnale `DELETE_DATA_MARKER` nella cartella dei dati. Se il
//! disinstallatore viene annullato l'app, alla partenza successiva, toglie il segnale: una
//! disinstallazione futura non cancellerà nulla senza una nuova scelta.

use super::*;
use crate::backup::{DB_FILE, TEMPLATES_FILE, VAULT_DIR};

/// Segnale per il disinstallatore: "elimina anche la cartella dei dati".
pub const DELETE_DATA_MARKER: &str = "uninstall-delete-data";

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "ArchiveExport")]
#[serde(rename_all = "camelCase")]
pub struct ArchiveExportDto {
    /// File nello ZIP (database, documenti, chiavi, istruzioni).
    pub files: u32,
    pub bytes: u64,
}

const README: &str = "MedNagement - copia completa dell'archivio\r\n\
\r\n\
Questo ZIP contiene l'archivio dei pazienti COSI' COM'E', CIFRATO: senza la password\r\n\
dell'archivio (o la chiave di recupero) nessuno puo' leggerne il contenuto.\r\n\
\r\n\
Per rimetterlo in uso su un computer:\r\n\
1. Installa MedNagement e NON aprirlo (o chiudilo).\r\n\
2. Apri la cartella %APPDATA%\\com.p0ng.mednagement (scrivila nella barra di Esplora file).\r\n\
   Se contiene gia' un archivio, spostalo altrove prima di continuare.\r\n\
3. Estrai qui tutto il contenuto dello ZIP: il file gestionale.db e la cartella vault\r\n\
   devono stare direttamente dentro com.p0ng.mednagement.\r\n\
4. Apri MedNagement e inserisci la password dell'archivio.\r\n\
\r\n\
Conserva questo file con cura: e' l'intera documentazione clinica dello studio.\r\n";

impl AppCore {
    /// Password dell'archivio, con lo stesso limite ai tentativi dello sblocco.
    pub(super) fn check_password(&self, password: &str) -> Res<()> {
        let _serial = self.serialize_auth();
        self.lock_throttle().check()?;
        match self.storage.verify_password(password) {
            Ok(()) => {
                self.lock_throttle().reset();
                Ok(())
            }
            Err(StorageError::Crypto(CryptoError::WrongPasswordOrCorrupted)) => {
                self.lock_throttle().fail();
                Err(CommandError::new(ErrorCode::WrongPassword, "La password non è corretta."))
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Copia completa dell'archivio cifrato in uno ZIP (vedi il commento del modulo). Serve
    /// la password: è l'intero archivio. Registrata come EXPORT_ZIP con `archive=1`.
    pub fn export_archive_zip(&self, password: &str, dest: &Path) -> Res<ArchiveExportDto> {
        check_export_dest(self.data_dir(), dest, "zip")?;
        let _op = self.begin_op();
        let (keys, epoch) = self.op_session()?;
        self.check_password(password)?;

        // copia coerente del database (anche mentre l'app lo usa), nella cartella temporanea
        let tmp_db = self.vault_dir.join("tmp").join(format!("archivio-{}.db", crate::db::new_uuid()));
        let _ = fs::create_dir_all(self.vault_dir.join("tmp"));
        {
            let g = self.lock_session();
            let s = g.as_ref().ok_or_else(CommandError::locked)?;
            s.db.backup_to(&tmp_db, &keys)?;
            self.write_checkpoint(&s.db)?;
        }
        let result = (|| -> Res<ArchiveExportDto> {
            let mut entries: Vec<(String, PathBuf)> = vec![(DB_FILE.to_string(), tmp_db.clone())];
            collect_vault(&self.vault_dir, &self.vault_dir, &mut entries)?;
            for name in [PREFERENCES_FILE, TEMPLATES_FILE] {
                let p = self.data_dir().join(name);
                if p.is_file() {
                    entries.push((name.to_string(), p));
                }
            }
            let bytes: u64 = entries.iter().filter_map(|(_, p)| fs::metadata(p).ok()).map(|m| m.len()).sum();
            let texts = [("LEGGIMI.txt".to_string(), README.as_bytes().to_vec())];
            let files = self.storage.zip_files(&entries, &texts, dest, &|| self.still_current(epoch))?;
            Ok(ArchiveExportDto { files, bytes })
        })();
        let _ = fs::remove_file(&tmp_db);
        let r = result?;
        let documents = r.files.saturating_sub(1);
        if let Err(e) = self.with_db(|db| db.log_audit("EXPORT_ZIP", None, Some(&format!("archive=1;files={documents}")))) {
            let _ = fs::remove_file(dest); // senza registro non si consegna
            return Err(e);
        }
        Ok(r)
    }

    /// Prima di avviare il disinstallatore: con `delete_data` (serve la password) lascia il
    /// segnale che gli fa cancellare la cartella dei dati; altrimenti lo toglie.
    pub fn prepare_uninstall(&self, delete_data: bool, password: Option<&str>) -> Res<()> {
        self.auth()?;
        let marker = self.data_dir().join(DELETE_DATA_MARKER);
        if !delete_data {
            return match fs::remove_file(&marker) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(io_failure()),
                _ => Ok(()),
            };
        }
        self.check_password(password.unwrap_or(""))?;
        write_replace_synced(&marker, b"MedNagement: eliminare la cartella dei dati alla disinstallazione\r\n").map_err(|_| io_failure())
    }

    /// Alla partenza: un segnale rimasto vuol dire che la disinstallazione è stata annullata.
    pub fn clear_uninstall_marker(&self) {
        let _ = fs::remove_file(self.data_dir().join(DELETE_DATA_MARKER));
    }
}

fn io_failure() -> CommandError {
    CommandError::new(ErrorCode::IoError, "Non è stato possibile preparare la disinstallazione.")
}

/// Tutto `vault/` tranne la cartella temporanea, con i nomi `vault/...` dentro lo ZIP.
fn collect_vault(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) -> Res<()> {
    let rd = fs::read_dir(dir).map_err(|_| CommandError::new(ErrorCode::IoError, "Cartella dell'archivio non leggibile."))?;
    for e in rd.flatten() {
        let p = e.path();
        let rel = p.strip_prefix(root).unwrap_or(&p);
        if rel == Path::new("tmp") {
            continue;
        }
        let ft = match e.file_type() {
            Ok(t) => t,
            Err(_) => continue,
        };
        if ft.is_dir() {
            collect_vault(root, &p, out)?;
        } else if ft.is_file() {
            let name = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
            out.push((format!("{VAULT_DIR}/{name}"), p));
        }
    }
    Ok(())
}
