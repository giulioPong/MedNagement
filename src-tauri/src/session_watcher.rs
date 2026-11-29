//! Blocco dell'archivio quando Windows blocca la sessione (Win+L, cambio utente, disconnessione
//! remota) o va in sospensione/ibernazione.
//!
//! Una finestra top-level invisibile, creata su un thread dedicato con il suo message loop,
//! riceve `WM_WTSSESSION_CHANGE` (dopo `WTSRegisterSessionNotification`) e
//! `WM_POWERBROADCAST`. Non `HWND_MESSAGE`: le finestre solo-messaggi non ricevono i
//! broadcast di alimentazione. Non tocca la finestra di Tauri (niente subclassing).
//!
//! Il modulo non conosce `AppCore` né Tauri: chiama una callback con il motivo, e chi la
//! fornisce decide cosa fare (bloccare ed emettere `vault-locked`). La callback gira sul
//! thread della finestra, in modo sincrono: alla sospensione Windows concede circa due
//! secondi, e il blocco azzera per prime le chiavi, quindi l'essenziale avviene subito.
//!
//! Se la finestra o la registrazione falliscono si scrive un avviso nel log e si va avanti: il
//! blocco per inattività resta comunque attivo.

/// Perché la sessione di Windows non è più dell'utente davanti al PC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    /// Win+L, blocco automatico dello schermo, cambio utente.
    SessionLocked,
    /// Sessione scollegata dalla console o da Desktop remoto, oppure logoff.
    SessionDisconnected,
    /// Sospensione o ibernazione.
    Suspend,
    /// Ripresa dalla sospensione: rete di sicurezza se la notifica di sospensione è andata persa.
    Resume,
}

impl Trigger {
    pub fn as_str(self) -> &'static str {
        match self {
            Trigger::SessionLocked => "sessione bloccata",
            Trigger::SessionDisconnected => "sessione scollegata",
            Trigger::Suspend => "sospensione",
            Trigger::Resume => "ripresa dalla sospensione",
        }
    }
}

pub type Callback = Box<dyn Fn(Trigger) + Send + 'static>;

// Valori dalla documentazione Win32 (stabili da decenni): definirli qui evita feature
// aggiuntive di `windows-sys` e permette di testare `classify` su ogni piattaforma.
const WM_WTSSESSION_CHANGE: u32 = 0x02B1;
const WM_POWERBROADCAST: u32 = 0x0218;
const WTS_CONSOLE_DISCONNECT: usize = 0x2;
const WTS_REMOTE_DISCONNECT: usize = 0x4;
const WTS_SESSION_LOGOFF: usize = 0x6;
const WTS_SESSION_LOCK: usize = 0x7;
const PBT_APMSUSPEND: usize = 0x4;
const PBT_APMRESUMESUSPEND: usize = 0x7;
const PBT_APMRESUMEAUTOMATIC: usize = 0x12;

/// Traduce un messaggio di finestra nel motivo di blocco, se ce n'è uno. Lo sblocco della
/// sessione di Windows (`WTS_SESSION_UNLOCK`) non sblocca l'archivio: serve la password.
pub fn classify(msg: u32, wparam: usize) -> Option<Trigger> {
    match (msg, wparam) {
        (WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK) => Some(Trigger::SessionLocked),
        (WM_WTSSESSION_CHANGE, WTS_CONSOLE_DISCONNECT | WTS_REMOTE_DISCONNECT | WTS_SESSION_LOGOFF) => {
            Some(Trigger::SessionDisconnected)
        }
        (WM_POWERBROADCAST, PBT_APMSUSPEND) => Some(Trigger::Suspend),
        (WM_POWERBROADCAST, PBT_APMRESUMESUSPEND | PBT_APMRESUMEAUTOMATIC) => Some(Trigger::Resume),
        _ => None,
    }
}

#[cfg(windows)]
pub use imp::SessionWatcher;

#[cfg(not(windows))]
pub struct SessionWatcher;

#[cfg(not(windows))]
impl SessionWatcher {
    /// Fuori da Windows non c'è nulla da ascoltare: resta il blocco per inattività.
    pub fn start(_on_trigger: Callback) -> Option<Self> {
        None
    }
    pub fn stop(self) {}
}

#[cfg(windows)]
mod imp {
    use super::{classify, Callback};
    use std::cell::RefCell;
    use std::ptr::{null, null_mut};
    use std::sync::mpsc;
    use std::thread::JoinHandle;
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{GetLastError, HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::RemoteDesktop::{
        WTSRegisterSessionNotification, WTSUnRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, PostMessageW,
        PostQuitMessage, RegisterClassW, TranslateMessage, UnregisterClassW, MSG, WM_CLOSE, WM_DESTROY,
        WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
    };

    /// Quanto aspettare il thread alla chiusura: il loop esce appena riceve `WM_CLOSE`, ma se
    /// la callback è ferma su un blocco lento non si trattiene l'uscita dell'app.
    const STOP_WAIT: Duration = Duration::from_secs(2);

    thread_local! {
        // La finestra vive solo su questo thread: la callback sta qui, nessun puntatore grezzo
        // in GWLP_USERDATA da gestire.
        static CALLBACK: RefCell<Option<Callback>> = const { RefCell::new(None) };
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if let Some(trigger) = classify(msg, wparam) {
            CALLBACK.with(|c| {
                if let Some(cb) = c.borrow().as_ref() {
                    // un panic non deve attraversare il confine FFI
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cb(trigger)));
                }
            });
            // WM_POWERBROADCAST: TRUE = gestito; WM_WTSSESSION_CHANGE: valore ignorato
            return 1;
        }
        match msg {
            WM_CLOSE => {
                unsafe {
                    WTSUnRegisterSessionNotification(hwnd);
                    DestroyWindow(hwnd);
                }
                0
            }
            WM_DESTROY => {
                unsafe { PostQuitMessage(0) };
                0
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    pub struct SessionWatcher {
        hwnd: isize,
        thread: JoinHandle<()>,
    }

    impl SessionWatcher {
        /// Avvia il thread e aspetta che la finestra esista. `None` (con un avviso) se non si
        /// riesce a crearla: l'app continua con il solo blocco per inattività.
        pub fn start(on_trigger: Callback) -> Option<Self> {
            let (tx, rx) = mpsc::channel::<Option<isize>>();
            let thread = std::thread::Builder::new()
                .name("session-watcher".into())
                .spawn(move || run(on_trigger, tx))
                .ok()?;
            match rx.recv() {
                Ok(Some(hwnd)) => Some(SessionWatcher { hwnd, thread }),
                _ => {
                    let _ = thread.join();
                    None
                }
            }
        }

        /// Chiude la finestra (deregistra le notifiche) e aspetta il thread per poco.
        pub fn stop(self) {
            unsafe { PostMessageW(self.hwnd as HWND, WM_CLOSE, 0, 0) };
            let deadline = std::time::Instant::now() + STOP_WAIT;
            while !self.thread.is_finished() && std::time::Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
            if self.thread.is_finished() {
                let _ = self.thread.join();
            } else {
                tracing::warn!("blocco con Win+L: il thread non si è chiuso in tempo");
            }
        }

        #[cfg(test)]
        pub(super) fn post(&self, msg: u32, wparam: usize) {
            unsafe { PostMessageW(self.hwnd as HWND, msg, wparam, 0) };
        }
    }

    fn run(on_trigger: Callback, ready: mpsc::Sender<Option<isize>>) {
        CALLBACK.with(|c| *c.borrow_mut() = Some(on_trigger));
        // nome per processo: due watcher nello stesso processo (i test) non si pestano
        let class = wide(&format!("MedNagementSessionWatcher-{}", std::process::id()));
        let hwnd = unsafe {
            let hinstance = GetModuleHandleW(null());
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: hinstance,
                lpszClassName: class.as_ptr(),
                ..std::mem::zeroed()
            };
            // fallisce se la classe esiste già (secondo watcher nello stesso processo): va bene
            RegisterClassW(&wc);
            // top-level (niente HWND_MESSAGE), mai mostrata; TOOLWINDOW + NOACTIVATE la tengono
            // fuori da Alt+Tab e dalla barra delle applicazioni anche se qualcuno la mostrasse
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class.as_ptr(),
                class.as_ptr(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                hinstance,
                null(),
            );
            if hwnd.is_null() {
                tracing::warn!(win32_error = GetLastError(), "blocco con Win+L non disponibile: finestra non creata");
                let _ = ready.send(None);
                return;
            }
            if WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) == 0 {
                // la sospensione arriva comunque (WM_POWERBROADCAST non richiede registrazione)
                tracing::warn!(win32_error = GetLastError(), "blocco con Win+L non disponibile: registrazione fallita");
            }
            hwnd
        };
        let _ = ready.send(Some(hwnd as isize));

        let mut msg: MSG = unsafe { std::mem::zeroed() };
        unsafe {
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            UnregisterClassW(class.as_ptr(), GetModuleHandleW(null()));
        }
        CALLBACK.with(|c| *c.borrow_mut() = None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifica_i_messaggi_di_windows() {
        assert_eq!(classify(WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK), Some(Trigger::SessionLocked));
        assert_eq!(classify(WM_WTSSESSION_CHANGE, WTS_CONSOLE_DISCONNECT), Some(Trigger::SessionDisconnected));
        assert_eq!(classify(WM_WTSSESSION_CHANGE, WTS_REMOTE_DISCONNECT), Some(Trigger::SessionDisconnected));
        assert_eq!(classify(WM_WTSSESSION_CHANGE, WTS_SESSION_LOGOFF), Some(Trigger::SessionDisconnected));
        assert_eq!(classify(WM_POWERBROADCAST, PBT_APMSUSPEND), Some(Trigger::Suspend));
        assert_eq!(classify(WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC), Some(Trigger::Resume));
        assert_eq!(classify(WM_POWERBROADCAST, PBT_APMRESUMESUSPEND), Some(Trigger::Resume));
        // lo sblocco di Windows (0x8) e il logon (0x5) non toccano l'archivio
        assert_eq!(classify(WM_WTSSESSION_CHANGE, 0x8), None);
        assert_eq!(classify(WM_WTSSESSION_CHANGE, 0x5), None);
        // PBT_POWERSETTINGCHANGE e messaggi qualsiasi
        assert_eq!(classify(WM_POWERBROADCAST, 0x8013), None);
        assert_eq!(classify(0x0010, WTS_SESSION_LOCK), None);
    }

    #[cfg(windows)]
    #[test]
    fn la_finestra_riceve_i_messaggi_e_si_chiude() {
        use std::sync::mpsc;
        use std::time::Duration;
        let (tx, rx) = mpsc::channel();
        let w = SessionWatcher::start(Box::new(move |t| {
            let _ = tx.send(t);
        }))
        .expect("finestra creata");
        w.post(WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK);
        w.post(WM_WTSSESSION_CHANGE, 0x8); // sblocco: ignorato
        w.post(WM_POWERBROADCAST, PBT_APMSUSPEND);
        let wait = Duration::from_secs(5);
        assert_eq!(rx.recv_timeout(wait).unwrap(), Trigger::SessionLocked);
        assert_eq!(rx.recv_timeout(wait).unwrap(), Trigger::Suspend);
        let started = std::time::Instant::now();
        w.stop();
        assert!(started.elapsed() < Duration::from_secs(1), "stop deve essere rapido");
        // dopo lo stop la callback è stata rilasciata: il canale si chiude
        assert!(rx.recv_timeout(wait).is_err());
    }
}
