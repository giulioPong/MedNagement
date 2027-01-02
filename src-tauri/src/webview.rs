//! La finestra: ciò che il browser integrato (WebView2) può fare oltre a mostrare l'interfaccia.
//! - Niente completamento automatico (`generalAutofillEnabled` in `tauri.conf.json`): salverebbe
//!   in chiaro nel suo profilo cognomi, nomi e motivi delle visite scritti nei moduli.
//! - La finestra resta sulle pagine dell'app, e nessun download. Un link verso un sito (per esempio
//!   dentro un PDF) si ferma e l'interfaccia chiede: con "Prosegui" si apre nel browser del computer.
//! - Niente rete (`browser_args`): fermare la navigazione non basta, perché WebView2 contatta il
//!   sito appena si preme il link, prima dell'avviso, e ne tiene la pagina nella cache.
//! - Niente Salva e Stampa nella barra dei PDF: un documento in chiaro esce solo dai pulsanti del
//!   programma, che lo scrivono nel registro degli accessi.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use tauri::webview::NewWindowResponse;
use tauri::{App, AppHandle, Emitter, Manager, Url, WebviewWindowBuilder};

const EXTERNAL_LINK_EVENT: &str = "external-link";

/// Le opzioni di Chromium: quelle che Tauri usa da solo (impostandone altre si perdono), più nessun
/// indirizzo raggiungibile, nemmeno per numero. Le pagine dell'app non passano dalla rete: le dà Tauri
/// al browser integrato. Aggiornamenti e telefono li gestisce Rust, che non passa da qui.
fn browser_args() -> String {
    let dev = if cfg!(debug_assertions) { " , EXCLUDE localhost" } else { "" }; // il server di Vite
    format!(
        "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --no-proxy-server \
         --host-resolver-rules=\"MAP * ~NOTFOUND , EXCLUDE tauri.localhost , EXCLUDE ipc.localhost{dev}\""
    )
}

/// Crea la finestra di `tauri.conf.json` (che ha `create: false`), dopo aver tolto ciò che le
/// versioni precedenti hanno lasciato salvare al completamento automatico e nella cache.
pub fn open_window(app: &App) -> tauri::Result<()> {
    // la finestra non c'è ancora, quindi nessuno tiene aperti i file del profilo
    if let Ok(dir) = app.path().app_local_data_dir() {
        forget_browsing(&dir);
        if let Some(base) = dir.parent() {
            forget_browsing(&base.join(crate::backup::LEGACY_APP_IDENTIFIER));
        }
    }
    let config = app.config().app.windows.first().ok_or(tauri::Error::WindowNotFound)?;
    app.manage(PendingLink::default());
    let (navigation, new_window) = (app.handle().clone(), app.handle().clone());
    let window = WebviewWindowBuilder::from_config(app, config)?
        .additional_browser_args(&browser_args())
        .on_navigation(move |url| {
            let own = is_own_page(url);
            if !own {
                ask_before_leaving(&navigation, url);
            }
            own
        })
        .on_new_window(move |url, _| {
            ask_before_leaving(&new_window, &url);
            NewWindowResponse::Deny
        })
        .on_download(|_, _| false)
        .build()?;
    #[cfg(windows)]
    let frames = app.handle().clone();
    #[cfg(windows)]
    window.with_webview(move |w| {
        if watch_frames(&w.controller(), frames).is_err() {
            tracing::warn!("link dentro i riquadri non controllati");
        }
        if hide_pdf_export(&w.controller()).is_err() {
            tracing::warn!("Salva e Stampa restano nella barra dei PDF: WebView2 troppo vecchio?");
        }
    })?;
    #[cfg(not(windows))]
    let _ = window;
    Ok(())
}

/// Le pagine dell'app: `http://tauri.localhost` su Windows, `tauri://localhost` altrove, il server
/// di Vite in sviluppo.
fn is_own_page(url: &Url) -> bool {
    match (url.scheme(), url.host_str()) {
        ("tauri", Some("localhost")) | ("http" | "https", Some("tauri.localhost")) => true,
        ("http", Some("localhost")) => cfg!(debug_assertions) && url.port() == Some(1420),
        _ => url.as_str() == "about:blank",
    }
}

/// Il link fermato per ultimo, in attesa della risposta. Il comando che lo apre accetta solo questo:
/// l'interfaccia non può far aprire al computer un indirizzo qualsiasi.
#[derive(Default)]
pub struct PendingLink(Mutex<Option<String>>);

impl PendingLink {
    fn set(&self, url: &Url) -> bool {
        let ok = is_web_link(url);
        if ok {
            *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(url.to_string());
        }
        ok
    }

    pub fn take(&self, url: &str) -> Option<String> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take_if(|u| u == url)
    }
}

/// Solo siti e indirizzi email: un file o il protocollo di un altro programma non si aprono mai.
fn is_web_link(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https" | "mailto") && !is_own_page(url)
}

/// Il link non va nei log: dentro un documento può dire qualcosa del paziente.
fn ask_before_leaving(app: &AppHandle, url: &Url) {
    if app.state::<PendingLink>().set(url) {
        let _ = app.emit(EXTERNAL_LINK_EVENT, url.as_str());
    }
}

/// Apre il link con il programma predefinito di Windows. `false` se non ce n'è uno.
#[cfg(windows)]
pub fn open_in_browser(url: &str) -> bool {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (verb, file) = (wide("open"), wide(url));
    // SAFETY: stringhe terminate da zero, valide per tutta la chiamata; gli altri puntatori nulli
    let r = unsafe {
        ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL)
    };
    r as isize > 32 // fino a 32 sono codici d'errore
}

#[cfg(not(windows))]
pub fn open_in_browser(_url: &str) -> bool {
    false
}

/// Cancella ciò che le versioni precedenti hanno lasciato nel profilo (`EBWebView\<profilo>`): il
/// completamento automatico e, di un link premuto in un documento, l'indirizzo e la pagina del sito.
/// WebView2 ricrea tutto vuoto; le scelte dell'interfaccia (`Local Storage`) restano. Prima si sovrascrive.
fn forget_browsing(local_data: &Path) {
    let Ok(profiles) = fs::read_dir(local_data.join("EBWebView")) else { return };
    for profile in profiles.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())) {
        for db in ["Web Data", "History"] {
            for suffix in ["", "-journal", "-wal", "-shm"] {
                forget_file(&profile.path().join(format!("{db}{suffix}")));
            }
        }
        for dir in ["Cache/Cache_Data", "Cache"] {
            let dir = profile.path().join(dir);
            for f in fs::read_dir(&dir).into_iter().flatten().flatten() {
                forget_file(&f.path());
            }
            let _ = fs::remove_dir(&dir); // solo se è rimasta vuota
        }
    }
}

fn forget_file(file: &Path) {
    if !fs::symlink_metadata(file).is_ok_and(|m| m.is_file()) {
        return;
    }
    let _ = overwrite(file);
    if let Err(e) = fs::remove_file(file) {
        tracing::warn!(kind = ?e.kind(), "dati del browser integrato non cancellati: riprovo al prossimo avvio");
    }
}

fn overwrite(file: &Path) -> std::io::Result<()> {
    let mut f = OpenOptions::new().write(true).open(file)?;
    let mut left = f.metadata()?.len();
    let zeros = [0u8; 64 * 1024];
    while left > 0 {
        let n = left.min(zeros.len() as u64);
        f.write_all(&zeros[..n as usize])?;
        left -= n;
    }
    f.sync_all()
}

/// I PDF stanno in un riquadro della pagina: se un link prova a cambiare solo quello, `on_navigation`
/// non lo vede.
#[cfg(windows)]
fn watch_frames(controller: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller, app: AppHandle) -> windows_core::Result<()> {
    use webview2_com::NavigationStartingEventHandler;
    let handler = NavigationStartingEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let mut uri = windows_core::PWSTR::null();
        // SAFETY: chiamate COM dentro l'evento; `take_pwstr` libera la stringa ricevuta
        unsafe { args.Uri(&mut uri)? };
        if let Ok(url) = Url::parse(&webview2_com::take_pwstr(uri))
            && is_web_link(&url)
        {
            // SAFETY: come sopra
            unsafe { args.SetCancel(true)? };
            ask_before_leaving(&app, &url);
        }
        Ok(())
    }));
    let mut token = 0;
    // SAFETY: chiamata COM sul thread della finestra (`with_webview`), con il controller vivo
    unsafe { controller.CoreWebView2()?.add_FrameNavigationStarting(&handler, &mut token) }
}

#[cfg(windows)]
fn hide_pdf_export(controller: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller) -> windows_core::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PDF_TOOLBAR_ITEMS_MORE_SETTINGS, COREWEBVIEW2_PDF_TOOLBAR_ITEMS_PRINT, COREWEBVIEW2_PDF_TOOLBAR_ITEMS_SAVE,
        COREWEBVIEW2_PDF_TOOLBAR_ITEMS_SAVE_AS, ICoreWebView2Settings7,
    };
    use windows_core::Interface;
    // SAFETY: chiamate COM sul thread della finestra (`with_webview`), con il controller vivo
    unsafe {
        controller.CoreWebView2()?.Settings()?.cast::<ICoreWebView2Settings7>()?.SetHiddenPdfToolbarItems(
            COREWEBVIEW2_PDF_TOOLBAR_ITEMS_SAVE
                | COREWEBVIEW2_PDF_TOOLBAR_ITEMS_SAVE_AS
                | COREWEBVIEW2_PDF_TOOLBAR_ITEMS_PRINT
                | COREWEBVIEW2_PDF_TOOLBAR_ITEMS_MORE_SETTINGS,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_le_pagine_del_programma() {
        let ok = |u: &str| is_own_page(&Url::parse(u).unwrap());
        for u in ["http://tauri.localhost/", "https://tauri.localhost/index.html#contenuto", "tauri://localhost/", "about:blank"] {
            assert!(ok(u), "{u}");
        }
        for u in [
            "https://example.com/", "http://tauri.localhost.example.com/", "http://example.com/tauri.localhost", "file:///C:/Windows/win.ini",
            "http://localhost:8080/", "javascript:alert(1)", "data:text/html,ciao", "http://tauri.localhost@example.com/",
        ] {
            assert!(!ok(u), "{u}");
        }
    }

    #[test]
    fn si_apre_solo_il_link_fermato() {
        let link = PendingLink::default();
        let set = |u: &str| link.set(&Url::parse(u).unwrap());
        for u in ["file:///C:/Windows/System32/calc.exe", "ms-settings:privacy", "javascript:alert(1)", "http://tauri.localhost/"] {
            assert!(!set(u), "{u}");
        }
        assert_eq!(link.take("https://example.com/"), None, "nessun link fermato");
        assert!(set("https://example.com/a?b=1"));
        assert_eq!(link.take("https://altro.example/"), None, "un altro indirizzo non passa");
        assert_eq!(link.take("https://example.com/a?b=1").as_deref(), Some("https://example.com/a?b=1"));
        assert_eq!(link.take("https://example.com/a?b=1"), None, "una volta sola");
        assert!(set("mailto:studio@example.com"));
    }

    #[test]
    fn tracce_del_browser_cancellate_e_il_resto_no() {
        let dir = std::env::temp_dir().join(format!("webview-{}", uuid::Uuid::new_v4()));
        let profile = dir.join("EBWebView").join("Default");
        fs::create_dir_all(profile.join("Cache").join("Cache_Data")).unwrap();
        for n in ["Web Data", "Web Data-journal", "History", "Cache/Cache_Data/data_1", "Preferences"] {
            fs::write(profile.join(n), "Rossi Mario").unwrap();
        }
        forget_browsing(&dir);
        assert!(!profile.join("Web Data").exists() && !profile.join("Web Data-journal").exists());
        assert!(!profile.join("History").exists() && !profile.join("Cache").exists());
        assert!(profile.join("Preferences").exists());
        forget_browsing(&dir); // niente da togliere: nessun errore
        fs::remove_dir_all(&dir).unwrap();
        forget_browsing(&dir);
    }

    #[test]
    fn il_browser_integrato_non_usa_la_rete() {
        let args = browser_args();
        assert!(args.contains("MAP * ~NOTFOUND") && args.contains("--no-proxy-server"));
        // senza, WebView2 mostrerebbe la sua barra dei PDF e i suoi menu
        assert!(args.contains("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection"));
    }

    #[test]
    fn configurazione_della_finestra() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let window = &conf["app"]["windows"][0];
        assert_eq!(window["create"], false, "la crea open_window, con le sue regole");
        assert_eq!(window["generalAutofillEnabled"], false);
    }
}
