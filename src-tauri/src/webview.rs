//! La finestra: ciò che il browser integrato (WebView2) può fare oltre a mostrare l'interfaccia.
//! - Niente completamento automatico (`generalAutofillEnabled` in `tauri.conf.json`): salverebbe
//!   in chiaro nel suo profilo cognomi, nomi e motivi delle visite scritti nei moduli.
//! - Nessuna pagina esterna, nemmeno da un link dentro un PDF, e nessun download.
//! - Niente Salva e Stampa nella barra dei PDF: un documento in chiaro esce solo dai comandi del
//!   programma, che lo scrivono nel registro degli accessi.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use tauri::webview::NewWindowResponse;
use tauri::{App, Manager, Url, WebviewWindowBuilder};

/// Crea la finestra di `tauri.conf.json` (che ha `create: false`), dopo aver tolto ciò che le
/// versioni precedenti hanno lasciato salvare al completamento automatico.
pub fn open_window(app: &App) -> tauri::Result<()> {
    // la finestra non c'è ancora, quindi nessuno tiene aperti i file del profilo
    if let Ok(dir) = app.path().app_local_data_dir() {
        forget_autofill(&dir);
        if let Some(base) = dir.parent() {
            forget_autofill(&base.join(crate::backup::LEGACY_APP_IDENTIFIER));
        }
    }
    let config = app.config().app.windows.first().ok_or(tauri::Error::WindowNotFound)?;
    let window = WebviewWindowBuilder::from_config(app, config)?
        .on_navigation(is_own_page)
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_download(|_, _| false)
        .build()?;
    #[cfg(windows)]
    window.with_webview(|w| {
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

/// Cancella il completamento automatico già salvato (`EBWebView\<profilo>\Web Data`): contiene
/// solo quello e WebView2 lo ricrea vuoto. Prima lo si sovrascrive.
fn forget_autofill(local_data: &Path) {
    let Ok(profiles) = fs::read_dir(local_data.join("EBWebView")) else { return };
    for profile in profiles.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())) {
        for name in ["Web Data", "Web Data-journal", "Web Data-wal", "Web Data-shm"] {
            let file = profile.path().join(name);
            if !file.is_file() {
                continue;
            }
            let _ = overwrite(&file);
            if let Err(e) = fs::remove_file(&file) {
                tracing::warn!(kind = ?e.kind(), "completamento automatico non cancellato: riprovo al prossimo avvio");
            }
        }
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
    fn completamento_automatico_cancellato_e_il_resto_no() {
        let dir = std::env::temp_dir().join(format!("webview-{}", uuid::Uuid::new_v4()));
        let profile = dir.join("EBWebView").join("Default");
        fs::create_dir_all(&profile).unwrap();
        for n in ["Web Data", "Web Data-journal", "Preferences"] {
            fs::write(profile.join(n), "Rossi Mario").unwrap();
        }
        forget_autofill(&dir);
        assert!(!profile.join("Web Data").exists() && !profile.join("Web Data-journal").exists());
        assert!(profile.join("Preferences").exists());
        forget_autofill(&dir); // niente da togliere: nessun errore
        fs::remove_dir_all(&dir).unwrap();
        forget_autofill(&dir);
    }

    #[test]
    fn configurazione_della_finestra() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let window = &conf["app"]["windows"][0];
        assert_eq!(window["create"], false, "la crea open_window, con le sue regole");
        assert_eq!(window["generalAutofillEnabled"], false);
    }
}
