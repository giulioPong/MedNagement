//! "Segnala un problema": il testo dell'email per chi fa assistenza e l'apertura del programma
//! di posta.
//!
//! Il testo lo scrive Rust: la descrizione di chi segnala, il nome del file dei log (solo il
//! nome, mai il percorso) e i dati tecnici (versioni, Windows, ora). Il link `mailto:` lo
//! costruisce e lo apre solo Rust, verso l'indirizzo salvato nelle preferenze: dall'interfaccia
//! non arriva nessun indirizzo né link da aprire. Niente va su internet: l'email la manda chi
//! segnala, dal suo programma di posta, se e quando vuole.

use super::*;

/// Lunghezza massima della descrizione (caratteri).
/// Unico destinatario delle segnalazioni: chi sviluppa MedNagement. Non si cambia dall'app,
/// così una segnalazione (con i dati tecnici) non può finire a un indirizzo sbagliato.
pub const SUPPORT_EMAIL: &str = "giuliopongetti@gmail.com";
pub const MAX_PROBLEM_CHARS: usize = 1500;
/// Oltre questa lunghezza alcuni programmi di posta (Outlook) troncano o rifiutano il link:
/// allora nell'email resta il resto e la descrizione si incolla dagli appunti.
const MAX_MAILTO_CHARS: usize = 2000;
const MAX_LOGS_NAME_CHARS: usize = 120;

#[derive(ts_rs::TS, Debug, Clone, PartialEq, Eq, Serialize)]
#[ts(export, rename = "ProblemReport")]
#[serde(rename_all = "camelCase")]
pub struct ProblemReportDto {
    /// Sempre `SUPPORT_EMAIL`: le segnalazioni arrivano solo a chi sviluppa MedNagement.
    pub to: String,
    pub subject: String,
    /// Testo completo, da copiare negli appunti.
    pub body: String,
}

/// Esito dell'apertura del programma di posta.
#[derive(ts_rs::TS, Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[ts(export, rename = "ProblemEmail")]
#[serde(rename_all = "camelCase")]
pub struct ProblemEmailDto {
    /// `false`: il testo era troppo lungo per il link e nell'email manca la descrizione, che
    /// si incolla dagli appunti.
    pub complete: bool,
}

/// Descrizione: niente caratteri di controllo (tranne l'a capo), spazi in fondo tolti.
fn clean_description(text: &str) -> Res<String> {
    let t: String = text.replace("\r\n", "\n").chars().filter(|c| !c.is_control() || *c == '\n').collect();
    let t = t.trim().to_string();
    if t.chars().count() > MAX_PROBLEM_CHARS {
        return Err(CommandError::invalid("La descrizione è troppo lunga (massimo 1500 caratteri)."));
    }
    Ok(t)
}

/// Del file dei log solo il nome: un percorso direbbe il nome dell'utente di Windows.
fn logs_name(file: Option<&str>) -> Option<String> {
    let name = Path::new(file?.trim()).file_name()?.to_string_lossy().into_owned();
    let name: String = name.chars().filter(|c| !c.is_control()).take(MAX_LOGS_NAME_CHARS).collect();
    (!name.is_empty()).then_some(name)
}

/// `%XX` per tutto tranne le lettere, le cifre e `- . _ ~`; gli a capo diventano `%0D%0A`.
fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for b in text.replace('\n', "\r\n").bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `mailto:` con oggetto e testo. Se è troppo lungo, il testo perde la descrizione (che sta
/// negli appunti): l'esito dice se il testo è completo.
fn mailto(to: &str, subject: &str, full: &str, short: &str) -> (String, bool) {
    let base = format!("mailto:{to}?subject={}&body=", percent_encode(subject));
    let url = format!("{base}{}", percent_encode(full));
    if url.chars().count() <= MAX_MAILTO_CHARS {
        return (url, true);
    }
    (format!("{base}{}", percent_encode(short)), false)
}

impl AppCore {
    /// Testo della segnalazione. Funziona anche ad archivio bloccato (la schermata d'errore può
    /// comparire ovunque): allora manca solo la versione dell'archivio.
    pub fn problem_report(&self, description: &str, logs_file: Option<&str>, webview: Option<&str>) -> Res<ProblemReportDto> {
        let (report, _) = self.problem_texts(description, logs_file, webview)?;
        Ok(report)
    }

    /// Apre il programma di posta con la segnalazione già scritta.
    pub fn open_problem_email(&self, description: &str, logs_file: Option<&str>, webview: Option<&str>) -> Res<ProblemEmailDto> {
        let (report, short) = self.problem_texts(description, logs_file, webview)?;
        let (url, complete) = mailto(&report.to, &report.subject, &report.body, &short);
        open_mailto(&url)?;
        tracing::info!(complete, "segnalazione: programma di posta aperto");
        Ok(ProblemEmailDto { complete })
    }

    /// Segnalazione completa e versione corta (senza descrizione) per un link troppo lungo.
    fn problem_texts(&self, description: &str, logs_file: Option<&str>, webview: Option<&str>) -> Res<(ProblemReportDto, String)> {
        let description = clean_description(description)?;
        let to = SUPPORT_EMAIL.to_string();
        let version = env!("CARGO_PKG_VERSION");
        let archive = match self.with_db(|db| db.schema_version()) {
            Ok(v) => format!("archivio versione {v}"),
            Err(_) => "archivio bloccato".to_string(),
        };
        let logs = match logs_name(logs_file) {
            Some(name) => format!("Allego i log dell'app: {name} (senza dati dei pazienti)."),
            None => "Non ho allegato i log dell'app.".to_string(),
        };
        let tech = format!(
            "—\nDati tecnici (senza dati dei pazienti)\nMedNagement {version}, {archive}\n{}\nWebView2 {}\nData e ora: {}",
            windows_version(),
            webview.map(|w| w.chars().filter(|c| c.is_ascii_graphic()).take(40).collect::<String>()).unwrap_or_else(|| "non nota".into()),
            local_now(),
        );
        let head = "Buongiorno,\nho un problema con MedNagement.\n\nCosa stavo facendo e cosa è successo:\n";
        let what = if description.is_empty() { "(da scrivere)".to_string() } else { description };
        let body = format!("{head}{what}\n\n{logs}\n\n{tech}\n");
        let short = format!("{head}(il testo è negli appunti: incollalo qui con Ctrl+V)\n\n{logs}\n\n{tech}\n");
        let subject = format!("MedNagement {version}: segnalazione di un problema");
        Ok((ProblemReportDto { to, subject, body }, short))
    }
}

/// Apre il link `mailto:` con il programma di posta predefinito di Windows.
#[cfg(windows)]
fn open_mailto(url: &str) -> Res<()> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    debug_assert!(url.starts_with("mailto:"));
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (verb, file) = (wide("open"), wide(url));
    // SAFETY: stringhe terminate da zero, valide per tutta la chiamata; gli altri puntatori nulli.
    let r = unsafe {
        ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL)
    };
    // valori fino a 32 sono codici d'errore (nessun programma associato a mailto, ...)
    if r as isize > 32 {
        Ok(())
    } else {
        Err(CommandError::new(
            ErrorCode::NotFound,
            "Su questo computer non c'è un programma di posta da aprire. Copia il testo e mandalo dalla tua email.",
        ))
    }
}

#[cfg(not(windows))]
fn open_mailto(_url: &str) -> Res<()> {
    Err(CommandError::new(ErrorCode::NotFound, "Programma di posta non disponibile: copia il testo."))
}

/// `Windows 11 24H2 (build 26100.2605)`, dal registro.
#[cfg(windows)]
fn windows_version() -> String {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ};
    let key: Vec<u16> = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\0".encode_utf16().collect();
    let text = |name: &str| -> Option<String> {
        let name: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        let mut buf = [0u16; 64];
        let mut size = (buf.len() * 2) as u32;
        // SAFETY: buffer e dimensione coerenti; stringhe terminate da zero.
        let r = unsafe {
            RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut size)
        };
        (r == 0).then(|| String::from_utf16_lossy(&buf[..(size as usize / 2).saturating_sub(1)]))
    };
    let number = |name: &str| -> Option<u32> {
        let name: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        let mut v: u32 = 0;
        let mut size = 4u32;
        // SAFETY: come sopra, con un DWORD.
        let r = unsafe {
            RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&mut v as *mut u32).cast(), &mut size)
        };
        (r == 0).then_some(v)
    };
    let Some(build) = text("CurrentBuild") else { return "Windows (versione non nota)".into() };
    // il nome nel registro dice "Windows 10" anche su Windows 11: conta la build
    let name = if build.parse::<u32>().unwrap_or(0) >= 22000 { "Windows 11" } else { "Windows 10" };
    let release = text("DisplayVersion").map(|d| format!(" {d}")).unwrap_or_default();
    let ubr = number("UBR").map(|u| format!(".{u}")).unwrap_or_default();
    format!("{name}{release} (build {build}{ubr})")
}

#[cfg(not(windows))]
fn windows_version() -> String {
    std::env::consts::OS.to_string()
}

/// `2026-12-14 09:30`, ora del computer.
#[cfg(windows)]
fn local_now() -> String {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    // SAFETY: GetLocalTime scrive solo nella struttura passata.
    let t = unsafe {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    format!("{:04}-{:02}-{:02} {:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute)
}

#[cfg(not(windows))]
fn local_now() -> String {
    "non nota".into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codifica_per_mailto() {
        assert_eq!(percent_encode("a b&c?d=è\n#"), "a%20b%26c%3Fd%3D%C3%A8%0D%0A%23");
        assert_eq!(percent_encode("A-z_0.9~"), "A-z_0.9~");
    }

    #[test]
    fn del_file_dei_log_solo_il_nome() {
        assert_eq!(logs_name(Some(r"C:\Users\Mario Rossi\Downloads\log.zip")).as_deref(), Some("log.zip"));
        assert_eq!(logs_name(Some("log\u{7}.zip")).as_deref(), Some("log.zip"));
        assert_eq!(logs_name(Some("  ")), None);
        assert_eq!(logs_name(None), None);
    }

    #[test]
    fn descrizione_ripulita_e_limitata() {
        assert_eq!(clean_description(" Si chiude\r\nall'avvio\u{0}  ").unwrap(), "Si chiude\nall'avvio");
        assert!(clean_description(&"x".repeat(MAX_PROBLEM_CHARS)).is_ok());
        assert_eq!(clean_description(&"x".repeat(MAX_PROBLEM_CHARS + 1)).unwrap_err().code, ErrorCode::InvalidInput);
    }

    #[test]
    fn link_troppo_lungo_senza_descrizione() {
        // il destinatario fisso va nel link così com'è: deve essere un indirizzo semplice
        assert!(SUPPORT_EMAIL.bytes().all(|b| b.is_ascii_alphanumeric() || b".@_+-".contains(&b)));
        let (url, complete) = mailto("a@b.it", "Oggetto", "breve", "corto");
        assert!(complete);
        assert_eq!(url, "mailto:a@b.it?subject=Oggetto&body=breve");
        let (url, complete) = mailto("a@b.it", "Oggetto", &"è".repeat(600), "corto");
        assert!(!complete);
        assert_eq!(url, "mailto:a@b.it?subject=Oggetto&body=corto");
    }

    #[test]
    fn versione_di_windows_e_ora_leggibili() {
        let w = windows_version();
        assert!(!w.is_empty());
        #[cfg(windows)]
        {
            assert!(w.starts_with("Windows 1"), "{w}");
            assert!(w.contains("build "), "{w}");
            let now = local_now();
            assert_eq!(now.len(), 16, "{now}");
        }
    }
}
