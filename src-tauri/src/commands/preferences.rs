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
    Dark,
    #[default]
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

/// Orario dello studio, in minuti dalla mezzanotte: serve all'agenda per dire quanto tempo è
/// libero. Uguale per tutti i giorni.
#[derive(ts_rs::TS, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct OpeningHours {
    pub open: u16,
    pub close: u16,
    /// Pausa, se c'è: inizio e fine insieme.
    pub break_start: Option<u16>,
    pub break_end: Option<u16>,
}

impl Default for OpeningHours {
    fn default() -> Self {
        Self { open: 9 * 60, close: 19 * 60, break_start: Some(13 * 60), break_end: Some(14 * 60) }
    }
}

impl OpeningHours {
    fn is_valid(&self) -> bool {
        let break_ok = match (self.break_start, self.break_end) {
            (None, None) => true,
            (Some(a), Some(b)) => self.open < a && a < b && b < self.close,
            _ => false,
        };
        self.open < self.close && self.close <= 24 * 60 && break_ok
    }
}

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[ts(export)]
#[serde(rename_all = "camelCase", default)]
pub struct Preferences {
    pub idle_timeout_minutes: u32,
    pub font_scale: FontScale,
    /// Controllo degli aggiornamenti all'avvio (una richiesta a GitHub, senza dati dello studio).
    pub check_updates_on_start: bool,
    /// Sfondo chiaro (di serie) o scuro.
    pub theme: Theme,
    /// Nome dello studio, mostrato nella schermata iniziale e in alto. Vuoto = solo "MedNagement".
    pub studio_name: String,
    /// Tab della scheda del paziente aperta all'ingresso.
    pub patient_tab: PatientTab,
    /// Blocco con Win+L, blocco dello schermo e sospensione (di serie sì). Se no, l'archivio
    /// si chiude solo a mano, per inattività (se impostata) o allo spegnimento.
    pub lock_on_session_events: bool,
    /// Animazioni dell'interfaccia (di serie sì). Se no, tutto compare e cambia senza movimento.
    pub animations: bool,
    /// Barra in alto a scomparsa (di serie sì): sparisce scorrendo e torna con il mouse in cima.
    /// Se no, resta sempre visibile.
    pub auto_hide_bar: bool,
    /// Agenda in uso (di serie sì). Se no, non compare da nessuna parte, telefono compreso; gli
    /// appuntamenti già scritti restano nell'archivio.
    pub agenda: bool,
    /// Orario dello studio per l'agenda.
    pub opening_hours: OpeningHours,
}

impl Default for Preferences {
    fn default() -> Self {
        Self { idle_timeout_minutes: DEFAULT_IDLE_MINUTES, font_scale: FontScale::Normal, check_updates_on_start: true, theme: Theme::Light, studio_name: String::new(), patient_tab: PatientTab::Overview, lock_on_session_events: true, animations: true, auto_hide_bar: true, agenda: true, opening_hours: OpeningHours::default() }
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
        if p.idle_timeout_minutes != 0 {
            p.idle_timeout_minutes = p.idle_timeout_minutes.clamp(IDLE_MIN, IDLE_MAX);
        }
        if !p.opening_hours.is_valid() {
            p.opening_hours = OpeningHours::default();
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
        if !p.opening_hours.is_valid() {
            return Err(CommandError::invalid("Orario non valido: la chiusura dev'essere dopo l'apertura e la pausa compresa tra le due."));
        }
        let p = Preferences { studio_name: clean_studio_name(&p.studio_name), ..p };
        let json = serde_json::to_vec_pretty(&p).map_err(|_| CommandError::new(ErrorCode::Internal, "Preferenze non salvate."))?;
        write_replace_synced(&self.preferences_path(), &json)
            .map_err(|_| CommandError::new(ErrorCode::IoError, "Non è stato possibile salvare le preferenze."))?;
        self.keystore.set_idle_timeout(p.idle_timeout());
        self.lock_on_session.store(p.lock_on_session_events, Ordering::SeqCst);
        self.phone.set_agenda(p.agenda); // un telefono già collegato la mostra o la nasconde subito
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
