//! `vault.recovery`: la chiave di recupero su disco (vedi `crypto::recovery`).

use super::*;
use crate::crypto::RecoveryKey;

impl Storage {
    pub fn has_recovery(&self) -> bool {
        self.recovery_path().is_file()
    }

    /// Genera una nuova chiave di recupero e la scrive in `vault.recovery` (alla creazione
    /// dell'archivio e quando si rigenera). Serve la password attuale. Sequenza a prova di
    /// crash: `.tmp` sincronizzato, la versione precedente in `.bak`, `rename`, verifica che
    /// la nuova chiave apra davvero il file, poi via il `.bak` (che conterrebbe la chiave
    /// vecchia, quella da invalidare). La chiave si restituisce una volta sola: non viene
    /// salvata in chiaro da nessuna parte.
    pub fn create_recovery(&self, password: &str) -> Result<RecoveryKey> {
        let meta = match fs::read(self.meta_path()) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(StorageError::VaultMissing),
            Err(e) => return Err(e.into()),
        };
        let key = RecoveryKey::generate();
        let sealed = crypto::seal_recovery(&meta, password, &key)?;
        let previous = match fs::read(self.recovery_path()) {
            Ok(b) => Some(b),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        write_new_synced(&self.recovery_tmp(), &sealed)?;
        if let Some(prev) = &previous {
            write_new_synced(&self.recovery_bak(), prev)?;
        }
        fs::rename(self.recovery_tmp(), self.recovery_path())?;
        sync_dir(&self.root)?;
        match crypto::check_recovery(&fs::read(self.recovery_path())?, &key) {
            Ok(()) => {
                remove_if_exists(&self.recovery_bak())?;
                sync_dir(&self.root)?;
                Ok(key)
            }
            Err(e) => {
                // si torna com'era: la chiave vecchia (o nessuna) resta quella valida
                match &previous {
                    Some(prev) => {
                        write_new_synced(&self.recovery_tmp(), prev)?;
                        fs::rename(self.recovery_tmp(), self.recovery_path())?;
                    }
                    None => remove_if_exists(&self.recovery_path())?,
                }
                let _ = remove_if_exists(&self.recovery_bak());
                sync_dir(&self.root)?;
                Err(e.into())
            }
        }
    }

    /// Password dimenticata: con la chiave di recupero scrive un nuovo `vault.meta` con la
    /// nuova password e restituisce le chiavi. Funziona anche se `vault.meta` manca o è
    /// danneggiato. La vecchia password smette di funzionare (anche il suo eventuale `.bak`
    /// viene eliminato); la chiave di recupero resta valida finché non se ne genera una nuova.
    pub fn recover(&self, key: &RecoveryKey, new_password: &str, params: KdfParams) -> Result<Keys> {
        let recovery = match fs::read(self.recovery_path()) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(StorageError::RecoveryMissing),
            Err(e) => return Err(e.into()),
        };
        let (meta, keys) = crypto::recover_vault_with_params(&recovery, key, new_password, params)?;
        let previous = fs::read(self.meta_path()).ok();
        write_new_synced(&self.meta_tmp(), &meta)?;
        fs::rename(self.meta_tmp(), self.meta_path())?;
        sync_dir(&self.root)?;
        if let Err(e) = crypto::unlock_vault(&fs::read(self.meta_path())?, new_password) {
            if let Some(prev) = &previous {
                write_new_synced(&self.meta_tmp(), prev)?;
                fs::rename(self.meta_tmp(), self.meta_path())?;
                sync_dir(&self.root)?;
            }
            return Err(e.into());
        }
        remove_if_exists(&self.meta_bak())?; // conterrebbe la vecchia password
        sync_dir(&self.root)?;
        Ok(keys)
    }
}
