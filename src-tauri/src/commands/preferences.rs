//! Preferenze dell'interfaccia in `preferences.json`, in chiaro nella cartella dati: solo
//! cose innocue (timeout di inattività, dimensione del testo). Tutto si valida anche qui:
//! modificare il file a mano non può disattivare il blocco.

use super::*;
use serde::Deserialize;

pub const PREFERENCES_FILE: &str = "preferences.json";
/// Scelte offerte; `0` = mai (resta il blocco con Win+L, cambio utente e sospensione).
/// Un valore fuori elenco nel file si riporta tra 5 e 30 (0 resta 0).
pub const IDLE_TIMEOUT_CHOICES: [u32; 5] = [5, 10, 15, 30, 0];
const IDLE_MIN: u32 = 5;
const IDLE_MAX: u32 = 30;
pub const DEFAULT_IDLE_MINUTES: u32 = 15;
/// Lunghezza massima del nome dello studio (caratteri).
pub const MAX_STUDIO_NAME_CHARS: usize = 80;
/// Lunghezza massima di un indirizzo email (RFC 5321).
pub const MAX_EMAIL_CHARS: usize = 254;

#[derive(ts_rs::TS, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum FontScale {
    #[default]
    Normal,
    Large,
}

#[derive(ts_rs::TS, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

/// Scheda del paziente: tab aperta all'ingresso (l'ultima consultata).
#[derive(ts_rs::TS, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum PatientTab {
    #[default]
    Overview,
    Chart,
    Diary,
    Documents,
}

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[ts(export)]
#[serde(rename_all = "camelCase", default)]
pub struct Preferences {
    pub idle_timeout_minutes: u32,
    pub font_scale: FontScale,
    /// Controllo degli aggiornamenti all'avvio (una richiesta a GitHub, senza dati dello studio).
    pub check_updates_on_start: bool,
    /// Sfondo scuro (di serie) o chiaro.
    pub theme: Theme,
    /// Nome dello studio, mostrato nella schermata iniziale e in alto. Vuoto = solo "MedNagement".
    pub studio_name: String,
    /// Tab della scheda del paziente aperta all'ingresso.
    pub patient_tab: PatientTab,
    /// Blocco con Win+L, blocco dello schermo e sospensione (di serie sì). Se no, l'archivio
    /// si chiude solo a mano, per inattività (se impostata) o allo spegnimento.
    pub lock_on_session_events: bool,
    /// Email di chi fa assistenza, per "Segnala un problema". Vuota = non indicata.
    pub support_email: String,
}

impl Default for Preferences {
    fn default() -> Self {
        Self { idle_timeout_minutes: DEFAULT_IDLE_MINUTES, font_scale: FontScale::Normal, check_updates_on_start: true, theme: Theme::Dark, studio_name: String::new(), patient_tab: PatientTab::Overview, lock_on_session_events: true, support_email: String::new() }
    }
}

impl Preferences {
    /// File assente o illeggibile: valori di serie. Timeout sempre tra 5 e 30 minuti.
    pub fn load(path: &Path) -> Preferences {
        let mut p = fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Preferences>(&b).ok())
            .unwrap_or_default();
        p.studio_name = clean_studio_name(&p.studio_name);
        // un valore modificato a mano e non valido non arriva mai in un link mailto:
        p.support_email = clean_support_email(&p.support_email).unwrap_or_default();
        if p.idle_timeout_minutes != 0 {
            p.idle_timeout_minutes = p.idle_timeout_minutes.clamp(IDLE_MIN, IDLE_MAX);
        }
        p
    }

    /// `0` (mai) diventa un tempo che non scade.
    pub fn idle_timeout(&self) -> Duration {
        match self.idle_timeout_minutes {
            0 => Duration::from_millis(u64::MAX),
            m => Duration::from_secs(u64::from(m) * 60),
        }
    }
}

impl AppCore {
    fn preferences_path(&self) -> PathBuf {
        self.db_path.parent().unwrap_or(Path::new(".")).join(PREFERENCES_FILE)
    }

    /// Applica le preferenze salvate (il timeout di inattività). Da chiamare all'avvio.
    pub fn with_saved_preferences(self) -> Self {
        let p = Preferences::load(&self.preferences_path());
        self.keystore.set_idle_timeout(p.idle_timeout());
        self.lock_on_session.store(p.lock_on_session_events, Ordering::SeqCst);
        self
    }

    /// Win+L, blocco dello schermo e sospensione chiudono l'archivio? (preferenza)
    pub fn locks_on_session_events(&self) -> bool {
        self.lock_on_session.load(Ordering::SeqCst)
    }

    /// Leggibili anche ad archivio bloccato: la dimensione del testo vale anche per la
    /// schermata della password.
    pub fn get_preferences(&self) -> Preferences {
        Preferences::load(&self.preferences_path())
    }

    /// Salva e applica subito. Solo ad archivio aperto.
    pub fn set_preferences(&self, p: Preferences) -> Res<Preferences> {
        self.auth()?;
        if !IDLE_TIMEOUT_CHOICES.contains(&p.idle_timeout_minutes) {
            return Err(CommandError::invalid("Tempo di blocco non valido."));
        }
        if p.studio_name.trim().chars().count() > MAX_STUDIO_NAME_CHARS {
            return Err(CommandError::invalid("Il nome dello studio è troppo lungo (massimo 80 caratteri)."));
        }
        let support_email = clean_support_email(&p.support_email)
            .ok_or_else(|| CommandError::invalid("L'email dell'assistenza non sembra valida: controlla di averla scritta tutta."))?;
        let p = Preferences { studio_name: clean_studio_name(&p.studio_name), support_email, ..p };
        let json = serde_json::to_vec_pretty(&p).map_err(|_| CommandError::new(ErrorCode::Internal, "Preferenze non salvate."))?;
        write_replace_synced(&self.preferences_path(), &json)
            .map_err(|_| CommandError::new(ErrorCode::IoError, "Non è stato possibile salvare le preferenze."))?;
        self.keystore.set_idle_timeout(p.idle_timeout());
        self.lock_on_session.store(p.lock_on_session_events, Ordering::SeqCst);
        Ok(p)
    }
}

/// Una riga, spazi ridotti, niente caratteri di controllo, al massimo 80 caratteri.
fn clean_studio_name(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_STUDIO_NAME_CHARS)
        .collect()
}

/// Email dell'assistenza ripulita: `Some("")` se vuota, `None` se non valida. Solo caratteri
/// semplici (lettere, cifre, `. _ + -`), così nel link `mailto:` non c'è nulla da interpretare.
pub(super) fn clean_support_email(email: &str) -> Option<String> {
    let e = email.trim().to_ascii_lowercase();
    if e.is_empty() {
        return Some(e);
    }
    if e.len() > MAX_EMAIL_CHARS {
        return None;
    }
    let (local, domain) = e.split_once('@')?;
    let local_ok = !local.is_empty()
        && local.chars().all(|c| c.is_ascii_alphanumeric() || "._+-".contains(c))
        && !local.starts_with('.')
        && !local.ends_with('.');
    let domain_ok = domain.contains('.')
        && domain.split('.').all(|l| {
            !l.is_empty() && !l.starts_with('-') && !l.ends_with('-') && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        });
    (local_ok && domain_ok && !e.contains("..")).then_some(e)
}
