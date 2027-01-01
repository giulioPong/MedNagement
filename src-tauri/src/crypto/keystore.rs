//! Chiavi in RAM con blocco per inattività.

use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

pub(super) struct Session {
    keys: Keys,
    last_activity: Instant,
}

/// Tiene le chiavi solo in RAM. Va messo nello stato di Tauri (`app.manage`).
/// Un thread di fondo deve chiamare `expire_if_idle()` ogni pochi secondi, così
/// le chiavi vengono azzerate anche se l'interfaccia non fa più richieste.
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
        *self.guard() = Some(Session { keys, last_activity: Instant::now() });
    }

    /// Chiavi nuove per la sessione in corso (cambio della chiave principale). Se nel frattempo è stata
    /// bloccata resta bloccata.
    pub fn replace(&self, keys: Keys) {
        if let Some(s) = self.guard().as_mut() {
            s.keys = keys;
        }
    }

    /// Azzera subito le chiavi (Zeroize alla drop).
    pub fn lock(&self) {
        *self.guard() = None;
    }

    /// Copia delle chiavi per una singola operazione (la copia si azzera alla drop).
    /// Ogni chiamata conta come attività e rinvia il blocco.
    pub fn keys(&self) -> Result<Keys> {
        let mut g = self.guard();
        let expired = match g.as_ref() {
            Some(s) => s.last_activity.elapsed() >= self.idle_timeout(),
            None => return Err(CryptoError::Locked),
        };
        if expired {
            *g = None;
            return Err(CryptoError::Locked);
        }
        let s = g.as_mut().expect("controllato sopra");
        s.last_activity = Instant::now();
        Ok(s.keys.clone())
    }

    /// Come `keys`, ma NON conta come attività: per le richieste che arrivano da fuori (dal
    /// telefono). Solo un salvataggio riuscito la segna, con `keys`.
    pub fn keys_quiet(&self) -> Result<Keys> {
        let mut g = self.guard();
        match g.as_ref() {
            Some(s) if s.last_activity.elapsed() < self.idle_timeout() => Ok(s.keys.clone()),
            Some(_) => {
                *g = None;
                Err(CryptoError::Locked)
            }
            None => Err(CryptoError::Locked),
        }
    }

    /// Non conta come attività.
    pub fn is_unlocked(&self) -> bool {
        let mut g = self.guard();
        let expired = matches!(g.as_ref(), Some(s) if s.last_activity.elapsed() >= self.idle_timeout());
        if expired {
            *g = None;
        }
        g.is_some()
    }

    /// Quanto manca al blocco per inattività; `None` se è già bloccato. Non conta come attività.
    pub fn idle_left(&self) -> Option<Duration> {
        self.guard().as_ref().map(|s| self.idle_timeout().saturating_sub(s.last_activity.elapsed()))
    }

    /// Da chiamare periodicamente. Restituisce true se ha appena bloccato la sessione.
    pub fn expire_if_idle(&self) -> bool {
        let mut g = self.guard();
        let expired = matches!(g.as_ref(), Some(s) if s.last_activity.elapsed() >= self.idle_timeout());
        if expired {
            *g = None;
        }
        expired
    }
}

fn millis(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX).max(1)
}
