//! `vault.recovery`: la chiave di recupero su disco (vedi `crypto::recovery`).

use super::*;
use crate::crypto::RecoveryKey;

/// Master key già avvolta con una chiave di recupero non ancora confermata. Sta solo in memoria.
pub struct SealedRecovery(Vec<u8>);

impl Storage {
    pub fn has_recovery(&self) -> bool {
        self.recovery_path().is_file()
    }

    /// Genera una nuova chiave di recupero SENZA scrivere nulla: restituisce la chiave, da mostrare
    /// una volta, e il contenuto di `vault.recovery` da passare a `commit_recovery` quando chi la
    /// legge conferma di averla al sicuro. Fino ad allora vale quella di prima. Serve la password.
    pub fn prepare_recovery(&self, password: &str) -> Result<(RecoveryKey, SealedRecovery)> {
        let meta = match fs::read(self.meta_path()) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(StorageError::VaultMissing),
            Err(e) => return Err(e.into()),
        };
        let key = RecoveryKey::generate();
        let sealed = crypto::seal_recovery(&meta, password, &key)?;
        crypto::check_recovery(&sealed, &key)?; // la chiave mostrata apre davvero l'archivio
        Ok((key, SealedRecovery(sealed)))
    }

    /// Rende valida la chiave preparata e, con lo stesso `rename`, toglie la precedente: in ogni
    /// istante `vault.recovery` è tutto il vecchio o tutto il nuovo. Il `.tmp` si rilegge prima, così
    /// un disco che scrive male si scopre quando la chiave vecchia è ancora al suo posto. Si può
    /// ripetere dopo un errore.
    pub fn commit_recovery(&self, sealed: &SealedRecovery) -> Result<()> {
        write_new_synced(&self.recovery_tmp(), &sealed.0)?;
        if fs::read(self.recovery_tmp())? != sealed.0 {
            let _ = remove_if_exists(&self.recovery_tmp());
            return Err(io::Error::other("vault.recovery.tmp riletto diverso da come è stato scritto").into());
        }
        fs::rename(self.recovery_tmp(), self.recovery_path())?;
        // da qui la chiave nuova è quella valida: un errore direbbe il contrario
        if let Err(e) = sync_dir(&self.root) {
            tracing::warn!(error = %e, "cartella dell'archivio non sincronizzata dopo la nuova chiave di recupero");
        }
        Ok(())
    }

    /// Password dimenticata: con la chiave di recupero scrive un nuovo `vault.meta` con la
    /// nuova password e restituisce le chiavi. Funziona anche se `vault.meta` manca o è
    /// danneggiato. La vecchia password smette di funzionare (anche il suo eventuale `.bak`
    /// viene eliminato); la chiave di recupero resta valida finché non se ne genera una nuova.
    /// `check` riceve le chiavi PRIMA che cambi qualcosa: se fallisce (il database non si apre)
    /// la vecchia password resta valida.
    pub fn recover_checked<T, E: From<StorageError>>(
        &self, key: &RecoveryKey, new_password: &str, params: KdfParams, check: impl FnOnce(&Keys) -> std::result::Result<T, E>,
    ) -> std::result::Result<(Keys, T), E> {
        let (meta, keys) = self.open_recovery(key, new_password, params)?;
        let checked = check(&keys)?;
        self.replace_meta(&meta, new_password)?;
        Ok((keys, checked))
    }

    #[cfg(test)]
    pub fn recover(&self, key: &RecoveryKey, new_password: &str, params: KdfParams) -> Result<Keys> {
        self.recover_checked(key, new_password, params, |_| Ok::<_, StorageError>(())).map(|(keys, ())| keys)
    }

    fn open_recovery(&self, key: &RecoveryKey, new_password: &str, params: KdfParams) -> Result<(Vec<u8>, Keys)> {
        let recovery = match fs::read(self.recovery_path()) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(StorageError::RecoveryMissing),
            Err(e) => return Err(e.into()),
        };
        Ok(crypto::recover_vault_with_params(&recovery, key, new_password, params)?)
    }

    fn replace_meta(&self, meta: &[u8], new_password: &str) -> Result<()> {
        let previous = fs::read(self.meta_path()).ok();
        write_new_synced(&self.meta_tmp(), meta)?;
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
        Ok(())
    }
}
