//! Limite ai tentativi di sblocco con attesa crescente, persistente su disco.
//!
//! Lo stato (`tentativi falliti:fine del blocco in secondi Unix`) sta in `vault/unlock.throttle`,
//! così chiudere e riaprire l'app non azzera l'attesa. Ad archivio bloccato il registro non si può
//! scrivere: gli errori ancora da annotare stanno in coda allo stesso file (`:quanti:ultimo in
//! secondi Unix`) fino allo sblocco. Chi può modificare il file può cancellarli. Non è un segreto né una difesa contro
//! chi attacca una COPIA del vault: lì contano solo la password e Argon2id.

use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) const THROTTLE_FILE: &str = "unlock.throttle";

pub(super) struct Throttle {
    failures: u32,
    blocked_until: Option<SystemTime>,
    /// Errori non ancora nel registro degli accessi, e quando è stato l'ultimo.
    unlogged: u32,
    last_failure: u64,
    path: PathBuf,
}

fn unix(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

impl Throttle {
    /// Stato salvato, oppure nessun blocco se il file manca o è illeggibile.
    pub(super) fn load(path: PathBuf) -> Self {
        let mut t = Throttle { failures: 0, blocked_until: None, unlogged: 0, last_failure: 0, path };
        let Ok(s) = fs::read_to_string(&t.path) else { return t };
        let n: Vec<Option<u64>> = s.trim().split(':').map(|v| v.parse().ok()).collect();
        let small = |v: u64| u32::try_from(v).unwrap_or(u32::MAX);
        if let [Some(failures), Some(until), rest @ ..] = n.as_slice() {
            t.failures = small(*failures);
            t.blocked_until = (*until > 0).then(|| UNIX_EPOCH.checked_add(Duration::from_secs(*until))).flatten();
            if let [Some(unlogged), Some(last)] = rest {
                (t.unlogged, t.last_failure) = (small(*unlogged), *last);
            }
        }
        t
    }

    pub(super) fn check(&self) -> Res<()> {
        if let Some(t) = self.blocked_until
            && let Ok(left) = t.duration_since(SystemTime::now())
        {
            // tetto all'attesa: un orologio spostato indietro non blocca per giorni
            let secs = left.as_secs().min(THROTTLE_MAX_SECS) + 1;
            return Err(CommandError::new(ErrorCode::TooManyAttempts, &format!("Troppi tentativi: riprova tra {secs} secondi."))
                .with_detail(secs.to_string()));
        }
        Ok(())
    }

    /// `logged`: questo errore è già nel registro degli accessi.
    pub(super) fn fail(&mut self, logged: bool) {
        if !logged {
            self.unlogged = self.unlogged.saturating_add(1);
            self.last_failure = unix(SystemTime::now());
        }
        self.failures = self.failures.saturating_add(1);
        if self.failures >= THROTTLE_FREE_ATTEMPTS {
            let exp = (self.failures - THROTTLE_FREE_ATTEMPTS).min(8);
            let secs = (THROTTLE_BASE_SECS << exp).min(THROTTLE_MAX_SECS);
            self.blocked_until = Some(SystemTime::now() + Duration::from_secs(secs));
        }
        self.save();
    }

    pub(super) fn reset(&mut self) {
        if self.failures == 0 && self.blocked_until.is_none() {
            return;
        }
        self.failures = 0;
        self.blocked_until = None;
        self.save();
    }

    /// Errori da annotare nel registro: quanti e quando l'ultimo.
    pub(super) fn unlogged(&self) -> Option<(u32, u64)> {
        (self.unlogged > 0).then_some((self.unlogged, self.last_failure))
    }

    pub(super) fn clear_unlogged(&mut self) {
        self.unlogged = 0;
        self.save();
    }

    /// Best effort: se il disco non è scrivibile il limite resta comunque in memoria.
    pub(super) fn save(&self) {
        let mut line = format!("{}:{}", self.failures, self.blocked_until.map(unix).unwrap_or(0));
        if let Some((n, last)) = self.unlogged() {
            line.push_str(&format!(":{n}:{last}"));
        }
        if let Err(e) = write_replace_synced(&self.path, line.as_bytes()) {
            tracing::warn!(kind = ?e.kind(), "impossibile salvare lo stato dei tentativi di sblocco");
        }
    }
}
