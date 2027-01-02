//! Chiavi in RAM con blocco per inattività.

use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

pub(super) struct Session {
    /// `None`: scaduta, chiavi già azzerate, ma `expire_if_idle` non l'ha ancora annunciato.
    keys: Option<Keys>,
    last_activity: Instant,
}

/// Tiene le chiavi solo in RAM. Va messo nello stato di Tauri (`app.manage`).
/// A tempo scaduto chiunque chieda le chiavi le azzera e trova `Locked`, ma solo `expire_if_idle()`,
/// chiamato ogni pochi secondi da un thread di fondo, toglie la sessione: è lui che fa comparire la
/// schermata della password, e deve saperlo anche se un altro (il telefono chiede ogni 100 ms) se ne
/// è accorto prima.
/// Quando l'archivio si blocca, chiudi anche la connessione SQLCipher.
pub struct KeyStore {
    inner: Mutex<Option<Session>>,
    /// Millisecondi; atomico così si cambia dalle impostazioni senza bloccare nessuno.
    idle_timeout_ms: AtomicU64,
}

impl KeyStore {
    pub fn new(idle_timeout: Duration) -> Self {
        Self { inner: Mutex::new(None), idle_timeout_ms: AtomicU64::new(millis(idle_timeout)) }
    }

    /// Nuovo timeout di inattività, valido da subito (anche per la sessione in corso).
    pub fn set_idle_timeout(&self, d: Duration) {
        self.idle_timeout_ms.store(millis(d), Ordering::Relaxed);
    }

    pub fn idle_timeout(&self) -> Duration {
        Duration::from_millis(self.idle_timeout_ms.load(Ordering::Relaxed))
    }

    pub(super) fn guard(&self) -> MutexGuard<'_, Option<Session>> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn unlock(&self, keys: Keys) {
        *self.guard() = Some(Session { keys: Some(keys), last_activity: Instant::now() });
    }

    /// Chiavi nuove per la sessione in corso (cambio della chiave principale). Se nel frattempo è stata
    /// bloccata resta bloccata.
    pub fn replace(&self, keys: Keys) {
        if let Some(live) = self.live(&mut self.guard()) {
            live.keys = Some(keys);
        }
    }

    /// La sessione, se non è scaduta; se lo è, azzera le chiavi (e non torna valida allungando il tempo).
    fn live<'a>(&self, g: &'a mut Option<Session>) -> Option<&'a mut Session> {
        let s = g.as_mut()?;
        if s.last_activity.elapsed() >= self.idle_timeout() {
            s.keys = None;
        }
        s.keys.is_some().then_some(s)
    }

    /// Azzera subito le chiavi (Zeroize alla drop).
    pub fn lock(&self) {
        *self.guard() = None;
    }

    /// Copia delle chiavi per una singola operazione (la copia si azzera alla drop).
    /// Ogni chiamata conta come attività e rinvia il blocco.
    pub fn keys(&self) -> Result<Keys> {
        let mut g = self.guard();
        let s = self.live(&mut g).ok_or(CryptoError::Locked)?;
        s.last_activity = Instant::now();
        s.keys.clone().ok_or(CryptoError::Locked)
    }

    /// Come `keys`, ma NON conta come attività: per le richieste che arrivano da fuori (dal
    /// telefono). Solo un salvataggio riuscito la segna, con `keys`.
    pub fn keys_quiet(&self) -> Result<Keys> {
        self.live(&mut self.guard()).and_then(|s| s.keys.clone()).ok_or(CryptoError::Locked)
    }

    /// Non conta come attività.
    pub fn is_unlocked(&self) -> bool {
        self.live(&mut self.guard()).is_some()
    }

    /// Quanto manca al blocco per inattività; `None` se è già bloccato. Non conta come attività.
    pub fn idle_left(&self) -> Option<Duration> {
        self.guard().as_ref().map(|s| self.idle_timeout().saturating_sub(s.last_activity.elapsed()))
    }

    /// Da chiamare periodicamente. Restituisce true, una volta sola, per una sessione scaduta.
    pub fn expire_if_idle(&self) -> bool {
        let mut g = self.guard();
        let expired = g.is_some() && self.live(&mut g).is_none();
        if expired {
            *g = None;
        }
        expired
    }
}

fn millis(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX).max(1)
}
