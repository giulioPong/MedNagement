//! Nuova chiave principale: una master key nuova al posto di quella in uso, per quando la password
//! (o il foglio di recupero) è finita in mano a qualcuno che può avere anche una copia dell'archivio.
//! Cambiare la sola password non basta: la master key resterebbe la stessa.
//!
//! Dalla master key nuova nascono la chiave del database e quella dei documenti. Quelle che servono
//! ancora dell'archivio di prima stanno nel database, cifrate con la chiave nuova (`KeyRing`):
//! - le vecchie chiavi dei documenti, per i file non ancora ricifrati e per le copie rimaste nel backup;
//! - la chiave del registro e l'identificativo dell'archivio, che non cambiano mai: la catena del
//!   registro resta quella originale e il backup riconosce che è sempre lo stesso archivio.

use super::*;

/// Cosa resta dell'archivio prima dell'ultimo cambio della chiave principale.
#[derive(Clone)]
pub struct KeyRing {
    pub audit: Zeroizing<[u8; KEY_LEN]>,
    pub archive_id: [u8; 16],
    /// Dalla più recente.
    pub old_files: Vec<Zeroizing<[u8; KEY_LEN]>>,
}

impl Keys {
    /// Il `KeyRing` da lasciare alle chiavi che prendono il posto di queste.
    pub fn retire(&self) -> KeyRing {
        let mut old_files = vec![self.files.clone()];
        old_files.extend(self.old_files.iter().cloned());
        KeyRing { audit: self.audit.clone(), archive_id: self.archive_id, old_files }
    }

    /// Quello che queste chiavi hanno preso da quelle di prima, da salvare nel database.
    pub fn retire_previous(&self) -> KeyRing {
        KeyRing { audit: self.audit.clone(), archive_id: self.archive_id, old_files: self.old_files.clone() }
    }

    pub fn adopt(&mut self, ring: KeyRing) {
        self.audit = ring.audit;
        self.archive_id = ring.archive_id;
        self.old_files = ring.old_files;
    }
}

pub struct Rotation {
    /// Nuovi `vault.meta` e `vault.recovery`.
    pub meta: Vec<u8>,
    pub recovery: Vec<u8>,
    pub recovery_key: RecoveryKey,
    /// Con il `KeyRing` di quelle attuali.
    pub keys: Keys,
}

/// Master key nuova, sigillata con `new_password` e con una nuova chiave di recupero. Serve la
/// password attuale. Non scrive nulla.
pub fn rotate_vault(meta_bytes: &[u8], password: &str, new_password: &str, current: &Keys, params: KdfParams) -> Result<Rotation> {
    open_master(meta_bytes, password)?;
    let NewVault { meta_bytes: meta, mut keys } = create_vault_with_params(new_password, params)?;
    let recovery_key = RecoveryKey::generate();
    let recovery = seal_recovery(&meta, new_password, &recovery_key)?;
    check_recovery(&recovery, &recovery_key)?; // la chiave mostrata apre davvero l'archivio nuovo
    keys.adopt(current.retire());
    Ok(Rotation { meta, recovery, recovery_key, keys })
}

/// Chiave con cui è cifrato un `.enc`: quella attuale o una di quelle vecchie, provando il primo
/// blocco. Se nessuna lo apre (file rovinato) torna quella attuale: l'errore lo dà chi decifra.
/// `input` torna all'inizio.
pub fn key_for_file<R: Read + io::Seek>(keys: &Keys, doc_id: &str, input: &mut R) -> Result<Zeroizing<[u8; KEY_LEN]>> {
    if keys.old_files.is_empty() {
        return Ok(keys.files.clone());
    }
    Ok(which_key(keys, doc_id, input)?.map_or_else(|| keys.files.clone(), |(k, _)| k))
}

/// Come `key_for_file`, ma dice anche se è quella attuale; `None` se non lo apre nessuna.
pub fn which_key<R: Read + io::Seek>(keys: &Keys, doc_id: &str, input: &mut R) -> Result<Option<(Zeroizing<[u8; KEY_LEN]>, bool)>> {
    let found = (|| {
        let header = read_header(input)?;
        let h = parse_file_header(&header)?;
        let mut block = vec![0u8; h.chunk_size + TAG_LEN];
        let n = read_full(input, &mut block)?;
        let last = read_full(input, &mut [0u8; 1])? == 0;
        let aad = file_aad(&header, doc_id);
        for (i, key) in std::iter::once(&keys.files).chain(&keys.old_files).enumerate() {
            let mut dec = DecryptorBE32::from_aead(file_cipher(key, &h.salt)?, GenericArray::from_slice(&h.prefix));
            let payload = Payload { msg: &block[..n], aad: &aad };
            let plain = if last { dec.decrypt_last(payload) } else { dec.decrypt_next(payload) };
            if let Ok(p) = plain {
                drop(Zeroizing::new(p));
                return Ok(Some((key.clone(), i == 0)));
            }
        }
        Ok(None)
    })();
    input.seek(io::SeekFrom::Start(0))?;
    match found {
        Err(CryptoError::InvalidFormat(_)) => Ok(None),
        r => r,
    }
}

/// Decifra con `old` e ricifra con `new` un blocco alla volta, senza mai scrivere nulla in chiaro.
/// Stessa dimensione dei blocchi, quindi stessa lunghezza del file. Restituisce l'intestazione del
/// file nuovo, la dimensione e lo SHA-256 del contenuto. Se fallisce, `output` va scartato.
pub fn reencrypt_stream<R: Read, W: Write>(
    old: &[u8; KEY_LEN], new: &[u8; KEY_LEN], doc_id: &str, mut input: R, mut output: W,
) -> Result<([u8; FH_LEN], EncryptedInfo)> {
    let header = read_header(&mut input)?;
    let FileHeader { chunk_size, salt, prefix } = parse_file_header(&header)?;
    let aad = file_aad(&header, doc_id);
    let mut dec = DecryptorBE32::from_aead(file_cipher(old, &salt)?, GenericArray::from_slice(&prefix));

    let new_header = new_file_header(chunk_size);
    let FileHeader { salt, prefix, .. } = parse_file_header(&new_header)?;
    let new_aad = file_aad(&new_header, doc_id);
    let mut enc = EncryptorBE32::from_aead(file_cipher(new, &salt)?, GenericArray::from_slice(&prefix));
    output.write_all(&new_header)?;

    let mut hasher = Sha256::new();
    let mut total = 0u64;
    let mut cur = vec![0u8; chunk_size + TAG_LEN];
    let mut next = vec![0u8; chunk_size + TAG_LEN];
    let mut cur_len = read_full(&mut input, &mut cur)?;
    loop {
        let next_len = read_full(&mut input, &mut next)?;
        let payload = Payload { msg: &cur[..cur_len], aad: &aad };
        if next_len == 0 {
            let pt = Zeroizing::new(dec.decrypt_last(payload).map_err(|_| CryptoError::FileCorrupted)?);
            hasher.update(&pt[..]);
            total += pt.len() as u64;
            let ct = enc.encrypt_last(Payload { msg: &pt, aad: &new_aad }).map_err(|_| CryptoError::Internal)?;
            output.write_all(&ct)?;
            break;
        }
        let pt = Zeroizing::new(dec.decrypt_next(payload).map_err(|_| CryptoError::FileCorrupted)?);
        hasher.update(&pt[..]);
        total += pt.len() as u64;
        let ct = enc.encrypt_next(Payload { msg: &pt, aad: &new_aad }).map_err(|_| CryptoError::Internal)?;
        output.write_all(&ct)?;
        std::mem::swap(&mut cur, &mut next);
        cur_len = next_len;
    }
    output.flush()?;
    Ok((new_header, EncryptedInfo { size_bytes: total, sha256: hasher.finalize().into() }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    const P: KdfParams = KdfParams { m_kib: 8, t: 2, p: 1 };

    fn rotated() -> (Keys, Rotation) {
        let v = create_vault_with_params("vecchia", P).unwrap();
        let r = rotate_vault(&v.meta_bytes, "vecchia", "nuova", &v.keys, P).unwrap();
        (v.keys, r)
    }

    #[test]
    fn la_master_key_cambia_ma_registro_e_identificativo_restano() {
        let (old, r) = rotated();
        assert_ne!(old.files_key(), r.keys.files_key());
        assert_ne!(*old.sqlcipher_key_pragma_value(), *r.keys.sqlcipher_key_pragma_value());
        assert_eq!(old.audit_key(), r.keys.audit_key());
        assert_eq!(old.archive_id(), r.keys.archive_id());
        assert!(matches!(unlock_vault(&r.meta, "vecchia"), Err(CryptoError::WrongPasswordOrCorrupted)));
        assert_eq!(unlock_vault(&r.meta, "nuova").unwrap().files_key(), r.keys.files_key());
        let (_, k) = recover_vault_with_params(&r.recovery, &r.recovery_key, "altra", P).unwrap();
        assert_eq!(k.files_key(), r.keys.files_key());
    }

    #[test]
    fn senza_la_password_attuale_niente_chiave_nuova() {
        let v = create_vault_with_params("vecchia", P).unwrap();
        assert!(matches!(rotate_vault(&v.meta_bytes, "sbagliata", "nuova", &v.keys, P), Err(CryptoError::WrongPasswordOrCorrupted)));
    }

    #[test]
    fn ricifrare_conserva_contenuto_e_lunghezza() {
        let (old, r) = rotated();
        for len in [0usize, 1, 4095, 4096, 4097, 3 * 4096, 10_000] {
            let plain: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
            let mut enc = Vec::new();
            encrypt_stream_with_chunk_size(old.files_key(), "doc", &plain[..], &mut enc, 4096).unwrap();
            assert!(!which_key(&r.keys, "doc", &mut Cursor::new(&enc)).unwrap().unwrap().1, "{len}: chiave vecchia");
            let k = key_for_file(&r.keys, "doc", &mut Cursor::new(&enc)).unwrap();
            let mut out = Vec::new();
            let (header, info) = reencrypt_stream(&k, r.keys.files_key(), "doc", &enc[..], &mut out).unwrap();
            assert_eq!((out.len(), info.size_bytes), (enc.len(), len as u64));
            assert_eq!(out[..FH_LEN], header);
            assert!(which_key(&r.keys, "doc", &mut Cursor::new(&out)).unwrap().unwrap().1, "{len}: chiave nuova");
            assert_eq!(&decrypt_to_vec(r.keys.files_key(), "doc", &out[..], 1 << 20, 0).unwrap()[..], &plain[..]);
            assert!(decrypt_to_vec(old.files_key(), "doc", &out[..], 1 << 20, 0).is_err(), "la chiave vecchia non apre più");
        }
    }

    #[test]
    fn un_file_rovinato_non_ha_chiave_e_non_si_ricifra() {
        let (old, r) = rotated();
        let mut enc = Vec::new();
        encrypt_stream_with_chunk_size(old.files_key(), "doc", &[7u8; 9000][..], &mut enc, 4096).unwrap();
        let mut first = enc.clone();
        first[FH_LEN + 10] ^= 1;
        assert!(which_key(&r.keys, "doc", &mut Cursor::new(&first)).unwrap().is_none());
        let mut tail = enc.clone();
        *tail.last_mut().unwrap() ^= 1;
        assert!(reencrypt_stream(old.files_key(), r.keys.files_key(), "doc", &tail[..], io::sink()).is_err());
        assert!(which_key(&r.keys, "doc", &mut Cursor::new(b"corto")).unwrap().is_none());
    }
}
