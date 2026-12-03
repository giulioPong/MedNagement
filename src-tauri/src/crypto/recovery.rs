//! Chiave di recupero: una seconda copia della master key, avvolta con una chiave casuale
//! da stampare e conservare in cassaforte, per quando la password viene dimenticata.
//!
//! Il file `vault.recovery` ha lo stesso formato di `vault.meta` (`DVLT`, Argon2id +
//! AES-256-GCM): cambia solo il segreto, che invece della password è la chiave di recupero
//! (20 byte casuali = 160 bit, quindi nessun attacco a dizionario possibile; Argon2id resta
//! come protezione in più). La master key non cambia mai: recuperare l'accesso o cambiare
//! la password non tocca né il database né i file `.enc`.

use super::*;

/// Byte casuali della chiave di recupero: 160 bit, 32 simboli Base32.
pub const RECOVERY_KEY_BYTES: usize = 20;
const RECOVERY_KEY_CHARS: usize = RECOVERY_KEY_BYTES * 8 / 5;
/// Base32 di Crockford: niente I, L, O, U, che si confondono scrivendo a mano.
const CROCKFORD: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Chiave di recupero in forma canonica (32 simboli, senza trattini). Azzerata alla drop.
pub struct RecoveryKey(Zeroizing<String>);

impl RecoveryKey {
    pub fn generate() -> RecoveryKey {
        let mut bytes = Zeroizing::new([0u8; RECOVERY_KEY_BYTES]);
        OsRng.fill_bytes(&mut bytes[..]);
        RecoveryKey(encode(&bytes[..]))
    }

    /// Legge la chiave scritta a mano: maiuscole o minuscole, con o senza trattini e spazi;
    /// O vale 0, I e L valgono 1 (Crockford).
    pub fn parse(text: &str) -> Result<RecoveryKey> {
        let mut canonical = Zeroizing::new(String::with_capacity(RECOVERY_KEY_CHARS));
        for c in text.chars() {
            let c = match c.to_ascii_uppercase() {
                '-' | ' ' | '\t' => continue,
                'O' => '0',
                'I' | 'L' => '1',
                c => c,
            };
            if !CROCKFORD.contains(&(c as u8)) || !c.is_ascii() {
                return Err(CryptoError::InvalidRecoveryKey);
            }
            canonical.push(c);
        }
        if canonical.len() != RECOVERY_KEY_CHARS {
            return Err(CryptoError::InvalidRecoveryKey);
        }
        Ok(RecoveryKey(canonical))
    }

    /// `XXXX-XXXX-XXXX-XXXX-XXXX-XXXX-XXXX-XXXX`, da stampare o trascrivere.
    pub fn formatted(&self) -> Zeroizing<String> {
        let mut out = Zeroizing::new(String::with_capacity(RECOVERY_KEY_CHARS + 7));
        for (i, c) in self.0.chars().enumerate() {
            if i > 0 && i % 4 == 0 {
                out.push('-');
            }
            out.push(c);
        }
        out
    }

    fn secret(&self) -> &str {
        &self.0
    }
}

fn encode(bytes: &[u8]) -> Zeroizing<String> {
    let mut out = Zeroizing::new(String::with_capacity(RECOVERY_KEY_CHARS));
    let (mut buf, mut bits) = (0u32, 0u32);
    for &b in bytes {
        buf = (buf << 8) | u32::from(b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(CROCKFORD[((buf >> bits) & 31) as usize] as char);
        }
        buf &= (1 << bits) - 1; // tiene solo i bit non ancora usati
    }
    debug_assert_eq!(bits, 0); // 160 bit = 32 simboli esatti
    out
}

/// Contenuto di `vault.recovery`: la master key aperta con la password (che quindi serve:
/// solo chi è già dentro può creare una chiave di recupero) e avvolta con la chiave di
/// recupero. Stessi parametri Argon2 di `vault.meta`.
pub fn seal_recovery(meta_bytes: &[u8], password: &str, key: &RecoveryKey) -> Result<Vec<u8>> {
    let params = parse_vault_meta(meta_bytes)?.params;
    let master = open_master(meta_bytes, password)?;
    seal_master(&master, key.secret(), params)
}

/// La chiave apre davvero questo `vault.recovery` (verifica dopo la scrittura).
pub fn check_recovery(recovery_bytes: &[u8], key: &RecoveryKey) -> Result<()> {
    open_master(recovery_bytes, key.secret()).map(|_| ())
}

/// Password dimenticata: apre la master key con la chiave di recupero e la sigilla con la
/// nuova password. Restituisce il nuovo `vault.meta` e le chiavi per aprire subito la
/// sessione. Chiave errata → `WrongPasswordOrCorrupted`.
#[cfg(test)]
pub fn recover_vault(recovery_bytes: &[u8], key: &RecoveryKey, new_password: &str) -> Result<(Vec<u8>, Keys)> {
    let params = parse_vault_meta(recovery_bytes)?.params;
    recover_vault_with_params(recovery_bytes, key, new_password, params)
}

/// Come `recover_vault`, con i parametri Argon2 attuali dell'app per il nuovo `vault.meta`.
pub fn recover_vault_with_params(recovery_bytes: &[u8], key: &RecoveryKey, new_password: &str, params: KdfParams) -> Result<(Vec<u8>, Keys)> {
    check_password(new_password)?;
    params.validate()?;
    let master = open_master(recovery_bytes, key.secret())?;
    let meta = seal_master(&master, new_password, params)?;
    Ok((meta, Keys::derive(&master)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TP: KdfParams = KdfParams { m_kib: 8, t: 2, p: 1 };

    #[test]
    fn formato_e_lettura_tollerante() {
        let k = RecoveryKey::generate();
        let f = k.formatted();
        assert_eq!(f.len(), 39);
        assert_eq!(f.split('-').count(), 8);
        assert!(f.split('-').all(|g| g.len() == 4));
        // minuscole, spazi, senza trattini: è la stessa chiave
        let messy = f.to_lowercase().replace('-', " ");
        assert_eq!(RecoveryKey::parse(&messy).unwrap().secret(), k.secret());
        // O/I/L come 0/1
        assert_eq!(RecoveryKey::parse("OIL0-1111-0000-0000-0000-0000-0000-0000").unwrap().secret(), "01101111000000000000000000000000");
        for bad in ["", "ABCD", "UUUU-UUUU-UUUU-UUUU-UUUU-UUUU-UUUU-UUUU", &format!("{}X", f.as_str()), "àèìò-0000-0000-0000-0000-0000-0000-0000"] {
            assert!(matches!(RecoveryKey::parse(bad), Err(CryptoError::InvalidRecoveryKey)), "{bad}");
        }
        assert_ne!(RecoveryKey::generate().secret(), k.secret());
    }

    #[test]
    fn codifica_esatta_dei_bit() {
        assert_eq!(encode(&[0u8; 20]).as_str(), "00000000000000000000000000000000");
        assert_eq!(encode(&[0xFF; 20]).as_str(), "ZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZ");
        // 0x08 0x42 ... : i primi simboli sono 00001 00001 00001 ...
        let mut b = [0u8; 20];
        b[0] = 0b0000_1000;
        b[1] = 0b0100_0010;
        assert!(encode(&b).starts_with("111"));
    }

    #[test]
    fn recupero_mantiene_la_master_key() {
        let nv = create_vault_with_params("password originale", TP).unwrap();
        let key = RecoveryKey::generate();
        let rec = seal_recovery(&nv.meta_bytes, "password originale", &key).unwrap();
        assert!(seal_recovery(&nv.meta_bytes, "password sbagliata", &key).is_err());
        check_recovery(&rec, &key).unwrap();

        let (meta, keys) = recover_vault(&rec, &RecoveryKey::parse(&key.formatted()).unwrap(), "nuova password lunga").unwrap();
        // stesse chiavi derivate: DB e file .enc restano leggibili
        assert_eq!(keys.files_key(), nv.keys.files_key());
        assert_eq!(unlock_vault(&meta, "nuova password lunga").unwrap().files_key(), nv.keys.files_key());
        assert!(unlock_vault(&meta, "password originale").is_err());

        // chiave sbagliata, password nuova troppo corta
        assert!(matches!(recover_vault(&rec, &RecoveryKey::generate(), "nuova password lunga"), Err(CryptoError::WrongPasswordOrCorrupted)));
        assert!(matches!(recover_vault(&rec, &key, "corta"), Err(CryptoError::PasswordTooShort)));
        // il cambio password non tocca il file di recupero: la chiave resta valida
        let changed = change_password(&nv.meta_bytes, "password originale", "altra password lunga").unwrap();
        assert!(unlock_vault(&changed, "altra password lunga").is_ok());
        check_recovery(&rec, &key).unwrap();
    }
}
