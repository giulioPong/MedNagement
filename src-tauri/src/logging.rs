//! Log diagnostici in `<cartella dati>\logs\`, un file al giorno, tenuti 30 giorni.
//!
//! Regola: nei log NON finiscono mai dati dei pazienti né percorsi. Si scrivono solo campi
//! fissi: nome del comando, codice d'errore (`ErrorCode`), durata, conteggi, motivi del
//! blocco. Mai `CommandError::message`, mai il `Display` di `StorageError` o di `io::Error`
//! (possono contenere un percorso, e un percorso può contenere un nome: `Rossi_Mario.zip`).
//! Per gli errori di sistema si registra solo `io::ErrorKind`. Unica eccezione gli errori
//! dell'interfaccia (`log_frontend_error`): tipo, posizione e, solo per quelli scritti dal motore
//! JavaScript, il testo ripulito.
//!
//! La cartella `logs` sta fuori da `vault/`: non entra nel perimetro dell'archivio cifrato
//! e si può mandare a chi fa assistenza così com'è.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{fmt, EnvFilter, Layer};

pub const LOGS_DIR: &str = "logs";
const FILE_PREFIX: &str = "mednagement";
const FILE_SUFFIX: &str = "log";
/// Un file al giorno: 30 file = 30 giorni. I più vecchi li cancella l'appender stesso.
const MAX_FILES: usize = 30;
/// Scritto in modo sincrono: con `panic = "abort"` il buffer dei log non fa in tempo a svuotarsi.
const CRASH_FILE: &str = "crash.log";
/// Solo i nostri moduli a `info`; le librerie (Tauri, WebView, rusqlite) solo se gridano.
const DEFAULT_FILTER: &str = "warn,mednagement_lib=info,mednagement=info";

static CRASH_PATH: OnceLock<PathBuf> = OnceLock::new();

/// Avvia i log. Il `WorkerGuard` va tenuto vivo fino all'uscita: quando viene rilasciato
/// svuota il buffer; se lo si butta subito, su disco non arriva nulla. `None` se la
/// cartella non è scrivibile: l'app funziona lo stesso, senza log.
pub fn init(data_dir: &Path) -> Option<WorkerGuard> {
    let dir = data_dir.join(LOGS_DIR);
    std::fs::create_dir_all(&dir).ok()?;
    let appender = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix(FILE_PREFIX)
        .filename_suffix(FILE_SUFFIX)
        .max_log_files(MAX_FILES)
        .build(&dir)
        .ok()?;
    let (writer, guard) = tracing_appender::non_blocking(appender);
    let filter = EnvFilter::try_from_env("MEDNAGEMENT_LOG").unwrap_or_else(|_| EnvFilter::new(DEFAULT_FILTER));
    let file_layer = fmt::layer().with_writer(writer).with_ansi(false).with_target(false);
    // in sviluppo anche sulla console di `tauri dev`
    let console = cfg!(debug_assertions).then(|| fmt::layer().with_writer(std::io::stderr).with_target(false));
    tracing_subscriber::registry()
        .with(file_layer.and_then(console).with_filter(filter))
        .try_init()
        .ok()?;
    prune_crash_log(&dir.join(CRASH_FILE), unix_now());
    let _ = CRASH_PATH.set(dir.join(CRASH_FILE));
    install_panic_hook();
    Some(guard)
}

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Anche `crash.log` tiene solo gli ultimi 30 giorni: all'avvio si tolgono le righe più vecchie.
/// Best effort: se non riesce, ci riprova l'avvio dopo.
fn prune_crash_log(path: &Path, now: u64) {
    let Ok(text) = std::fs::read_to_string(path) else { return };
    let since = now.saturating_sub(MAX_FILES as u64 * 86_400);
    let recent = |l: &&str| {
        let secs = l.strip_prefix("unix=").and_then(|r| r.split(' ').next()).and_then(|n| n.parse::<u64>().ok());
        secs.is_some_and(|s| s >= since)
    };
    let kept: String = text.lines().filter(recent).flat_map(|l| [l, "\n"]).collect();
    if kept.is_empty() {
        let _ = std::fs::remove_file(path);
    } else if kept.len() != text.len() {
        let _ = std::fs::write(path, kept);
    }
}

/// Al panic si registra solo DOVE è successo (`file:riga` del nostro sorgente), mai il
/// messaggio: un `expect` su un dato potrebbe riportarlo. Poi parte l'hook di default.
fn install_panic_hook() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_else(|| "?".into());
        let thread = std::thread::current().name().unwrap_or("senza nome").to_string();
        tracing::error!(%location, %thread, "panic");
        if let Some(path) = CRASH_PATH.get()
            && let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path)
        {
            let secs = unix_now();
            let _ = writeln!(f, "unix={secs} panic thread={thread} at {location}");
            let _ = f.sync_all();
        }
        if cfg!(debug_assertions) {
            default(info); // in sviluppo il messaggio completo serve, e resta sulla console
        }
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crash_log_tiene_trenta_giorni() {
        let path = std::env::temp_dir().join(format!("dms-crash-{}.log", uuid::Uuid::new_v4()));
        let (now, day) = (1_800_000_000u64, 86_400u64);
        let line = |t: u64| format!("unix={t} panic thread=main at src/x.rs:1\n");
        std::fs::write(&path, line(now - 31 * day) + "riga rovinata\n" + &line(now - 29 * day)).unwrap();
        prune_crash_log(&path, now);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), line(now - 29 * day));
        prune_crash_log(&path, now + 2 * day);
        assert!(!path.exists());
    }

    #[test]
    fn crea_la_cartella_e_scrive_su_file() {
        let dir = std::env::temp_dir().join(format!("dms-log-{}", uuid::Uuid::new_v4()));
        let guard = init(&dir).expect("log avviati");
        tracing::info!(command = "status", duration_ms = 3u64, "ok");
        drop(guard); // svuota il buffer
        let logs = dir.join(LOGS_DIR);
        let files: Vec<_> = std::fs::read_dir(&logs).unwrap().flatten().collect();
        assert_eq!(files.len(), 1, "un solo file del giorno");
        let name = files[0].file_name().to_string_lossy().to_string();
        assert!(name.starts_with("mednagement.") && name.ends_with(".log"), "{name}");
        let text = std::fs::read_to_string(files[0].path()).unwrap();
        assert!(text.contains("command=\"status\"") && text.contains("duration_ms=3"), "{text}");
        assert!(!text.contains('\u{1b}'), "niente colori ANSI nel file");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
