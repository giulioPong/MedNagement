//! Requisiti di una password NUOVA (creazione, cambio, recupero): lunghezza minima e niente
//! password che si indovinano ai primi tentativi. Chi ruba il disco può provarne quante ne vuole,
//! e Argon2 rallenta ma non salva `1234567890`. Le password già in uso continuano ad aprire.
//!
//! Non è una misura della robustezza: si rifiutano solo i casi evidenti.

use super::*;

/// Password comuni e parole legate allo studio: da sole, in coppia o con cifre e simboli attorno
/// sono tra le prime che si provano. Minuscole, senza accenti.
const COMMON: &[&str] = &[
    "password", "passw", "parola", "segreta", "segreto", "chiave", "admin", "administrator", "amministratore",
    "amministrazione", "utente", "user", "login", "accesso", "welcome", "letmein", "changeme", "default", "test",
    "prova", "computer", "windows", "iloveyou", "football", "dragon", "princess", "benvenuto", "benvenuti", "ciao",
    "buongiorno", "amore", "tiamo", "forza", "calcio", "juventus", "inter", "milan", "italia", "roma", "milano",
    "napoli", "torino", "mednagement", "gestionale", "archivio", "studio", "dentista", "dentisti", "dentale",
    "dentistico", "odontoiatra", "odontoiatrico", "ambulatorio", "clinica", "medico", "dottore", "dottoressa",
    "paziente", "pazienti", "segreteria", "qwerty", "qwertyuiop", "asdfgh", "asdfghjkl", "zxcvbn", "zxcvbnm",
];
/// Parole comuni di fila oltre le quali è una frase.
const MAX_COMMON_WORDS: usize = 2;
const MIN_DISTINCT_CHARS: usize = 5;
/// Solo cifre (date, telefoni, codici): servono molte più cifre che lettere.
const MIN_DIGITS_ONLY: usize = 20;
const KEYBOARD_ROWS: &[&str] = &["1234567890", "qwertyuiop", "asdfghjkl", "zxcvbnm"];

pub(super) fn check_password(password: &str) -> Result<()> {
    if password.chars().count() < MIN_PASSWORD_CHARS {
        return Err(CryptoError::PasswordTooShort);
    }
    if is_predictable(password) { Err(CryptoError::PasswordTooCommon) } else { Ok(()) }
}

fn is_predictable(password: &str) -> bool {
    let chars: Zeroizing<Vec<char>> = Zeroizing::new(password.to_lowercase().chars().collect());
    let n = chars.len();
    let distinct = (0..n).filter(|&i| !chars[..i].contains(&chars[i])).count();
    if distinct < MIN_DISTINCT_CHARS || (n < MIN_DIGITS_ONLY && !chars.iter().any(|c| c.is_alphabetic())) {
        return true;
    }
    // un pezzo corto ripetuto: "casacasacasa"
    if (1..MIN_PASSWORD_CHARS).any(|unit| unit * 2 <= n && (unit..n).all(|i| chars[i] == chars[i - unit])) {
        return true;
    }
    // quasi tutta in sequenza, nell'alfabeto o sulla tastiera: "qwerty12345"
    let steps = chars.windows(2).filter(|w| follows(w[0], w[1]) || follows(w[1], w[0])).count();
    steps * 10 >= (n - 1) * 6 || only_common_words(&chars)
}

fn follows(a: char, b: char) -> bool {
    (a.is_ascii_alphanumeric() && b.is_ascii_alphanumeric() && a as u32 + 1 == b as u32)
        || KEYBOARD_ROWS.iter().any(|row| row.find(a).is_some_and(|i| row[i + 1..].starts_with(b)))
}

/// Tolti cifre e simboli attorno, e lette come lettere le cifre in mezzo ("p@ssw0rd"), restano
/// solo una o due parole comuni?
fn only_common_words(chars: &[char]) -> bool {
    let Some(start) = chars.iter().position(|c| c.is_alphabetic()) else { return false };
    let end = chars.iter().rposition(|c| c.is_alphabetic()).unwrap_or(start);
    let core: Zeroizing<String> = Zeroizing::new(
        chars[start..=end]
            .iter()
            .map(|c| match c {
                '0' => 'o',
                '1' | '!' => 'i',
                '3' => 'e',
                '4' | '@' => 'a',
                '5' | '$' => 's',
                '7' => 't',
                c => *c,
            })
            .filter(|c| c.is_alphabetic())
            .collect(),
    );
    fn split(rest: &str, words: usize) -> bool {
        rest.is_empty() || (words > 0 && COMMON.iter().any(|w| rest.strip_prefix(w).is_some_and(|r| split(r, words - 1))))
    }
    split(&core, MAX_COMMON_WORDS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_facili_rifiutate() {
        for p in [
            "1234567890", "0987654321", "aaaaaaaaaa", "1212121212", "12/05/1980!", "3331234567", "qwertyuiop",
            "qwerty12345", "abcdefghij", "casacasacasa", "Password123", "P@ssw0rd2026!", "password password",
            "StudioDentistico1", "studio dentista", "MedNagement2026", "benvenuto!!", "Amministratore",
        ] {
            assert!(matches!(check_password(p), Err(CryptoError::PasswordTooCommon)), "{p}");
        }
        assert!(matches!(check_password("corta"), Err(CryptoError::PasswordTooShort)));
    }

    #[test]
    fn frasi_e_password_casuali_accettate() {
        for p in [
            "correct horse battery", "tutt'altra password 42", "la mia password lunga", "il gatto di Anna dorme",
            "k7#mPq9!xZ", "caffè amaro al mattino", "studio dentistico in riva al mare", "vX3tRw8LqN",
            "48213907561094738265", // venti cifre a caso
        ] {
            assert!(check_password(p).is_ok(), "{p}");
        }
    }
}
