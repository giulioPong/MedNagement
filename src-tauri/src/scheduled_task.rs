//! Attività pianificata di Windows per il backup notturno (`--backup <cartella>`).
//!
//! Si crea con `schtasks /Create /XML`: l'XML permette `StartWhenAvailable`, cioè "se a
//! quell'ora il computer era spento, falla appena si riaccende", che `schtasks` da riga di
//! comando non sa impostare. L'attività gira con l'utente attuale, solo quando è collegato,
//! senza privilegi di amministratore e senza password salvate: il backup copia file già
//! cifrati e non ha bisogno della chiave.

use std::path::Path;

/// Nome dell'attività nell'Utilità di pianificazione (nella cartella principale: crearne
/// una propria può richiedere i privilegi di amministratore).
#[cfg_attr(test, allow(dead_code))]
pub const TASK_NAME: &str = "MedNagement - backup notturno";

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

/// XML dell'attività: ogni giorno alle `hour:minute`, recuperata all'accensione se persa.
pub fn task_xml(exe: &Path, dest: &Path, hour: u8, minute: u8, user: &str) -> String {
    let command = xml_escape(&exe.to_string_lossy());
    // tra virgolette (la cartella può contenere spazi) e mai con "\" prima della virgoletta di
    // chiusura, che per Windows la renderebbe parte del testo: `E:\Backup\` → `E:\Backup`,
    // la radice `E:\` → `E:\.`
    let mut folder = dest.to_string_lossy().into_owned();
    while folder.len() > 3 && folder.ends_with('\\') {
        folder.pop();
    }
    if folder.ends_with('\\') {
        folder.push('.');
    }
    let args = xml_escape(&format!("--backup \"{folder}\""));
    let user = xml_escape(user);
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Copia di sicurezza notturna dell'archivio di MedNagement (file cifrati).</Description>
  </RegistrationInfo>
  <Triggers>
    <CalendarTrigger>
      <StartBoundary>2026-01-01T{hour:02}:{minute:02}:00</StartBoundary>
      <Enabled>true</Enabled>
      <ScheduleByDay>
        <DaysInterval>1</DaysInterval>
      </ScheduleByDay>
    </CalendarTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>true</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <IdleSettings>
      <StopOnIdleEnd>false</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <WakeToRun>false</WakeToRun>
    <ExecutionTimeLimit>PT4H</ExecutionTimeLimit>
    <Priority>7</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{command}</Command>
      <Arguments>{args}</Arguments>
    </Exec>
  </Actions>
</Task>
"#
    )
}

#[cfg(all(windows, not(test)))]
mod imp {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    fn schtasks(args: &[&str]) -> std::io::Result<std::process::Output> {
        Command::new(crate::system32("schtasks.exe")).args(args).creation_flags(CREATE_NO_WINDOW).output()
    }

    fn current_user() -> String {
        let user = std::env::var("USERNAME").unwrap_or_default();
        match std::env::var("USERDOMAIN") {
            Ok(d) if !d.is_empty() => format!("{d}\\{user}"),
            _ => user,
        }
    }

    pub fn create(exe: &Path, dest: &Path, hour: u8, minute: u8) -> Result<(), String> {
        let xml = task_xml(exe, dest, hour, minute, &current_user());
        // schtasks vuole l'XML in UTF-16 con BOM
        let mut bytes = vec![0xFF, 0xFE];
        for u in xml.encode_utf16() {
            bytes.extend_from_slice(&u.to_le_bytes());
        }
        let file = std::env::temp_dir().join(format!("mednagement-task-{}.xml", std::process::id()));
        std::fs::write(&file, bytes).map_err(|_| "file temporaneo dell'attività non scrivibile".to_string())?;
        let out = schtasks(&["/Create", "/TN", TASK_NAME, "/XML", &file.to_string_lossy(), "/F"]);
        let _ = std::fs::remove_file(&file);
        match out {
            Ok(o) if o.status.success() => Ok(()),
            Ok(o) => Err(format!("schtasks ha rifiutato l'attività (codice {})", o.status.code().unwrap_or(-1))),
            Err(_) => Err("schtasks non avviabile".into()),
        }
    }

    pub fn delete() -> Result<(), String> {
        if !exists() {
            return Ok(());
        }
        match schtasks(&["/Delete", "/TN", TASK_NAME, "/F"]) {
            Ok(o) if o.status.success() => Ok(()),
            _ => Err("attività pianificata non rimossa".into()),
        }
    }

    pub fn exists() -> bool {
        schtasks(&["/Query", "/TN", TASK_NAME]).is_ok_and(|o| o.status.success())
    }
}

#[cfg(all(not(windows), not(test)))]
mod imp {
    use super::*;
    pub fn create(_exe: &Path, _dest: &Path, _hour: u8, _minute: u8) -> Result<(), String> {
        Err("il backup pianificato è disponibile solo su Windows".into())
    }
    pub fn delete() -> Result<(), String> {
        Ok(())
    }
    pub fn exists() -> bool {
        false
    }
}

/// Nei test nessuna attività vera: si ricorda solo, per thread, cosa sarebbe stato creato.
#[cfg(test)]
pub(crate) mod imp {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        pub static TASK: RefCell<Option<String>> = const { RefCell::new(None) };
    }

    pub fn create(exe: &Path, dest: &Path, hour: u8, minute: u8) -> Result<(), String> {
        TASK.with(|t| *t.borrow_mut() = Some(task_xml(exe, dest, hour, minute, "test")));
        Ok(())
    }
    pub fn delete() -> Result<(), String> {
        TASK.with(|t| *t.borrow_mut() = None);
        Ok(())
    }
    pub fn exists() -> bool {
        TASK.with(|t| t.borrow().is_some())
    }
}

pub use imp::{create, delete, exists};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn il_disinstallatore_toglie_la_stessa_attivita() {
        let nsh = include_str!("../windows/installer-hooks.nsh");
        assert!(nsh.contains(&format!("/Delete /TN \"{TASK_NAME}\" /F")), "nome dell'attività diverso in installer-hooks.nsh");
    }

    #[test]
    fn xml_dell_attivita() {
        let xml = task_xml(
            Path::new(r"C:\Users\Studio\AppData\Local\MedNagement\mednagement.exe"),
            Path::new(r"E:\Backup & copie\"),
            20,
            5,
            "STUDIO\\Mario",
        );
        assert!(xml.contains("<StartBoundary>2026-01-01T20:05:00</StartBoundary>"));
        assert!(xml.contains("<StartWhenAvailable>true</StartWhenAvailable>"));
        assert!(xml.contains("<Command>C:\\Users\\Studio\\AppData\\Local\\MedNagement\\mednagement.exe</Command>"));
        // cartella tra virgolette, caratteri speciali dell'XML protetti, niente "\" finale
        assert!(xml.contains("<Arguments>--backup &quot;E:\\Backup &amp; copie&quot;</Arguments>"), "{xml}");
        assert!(xml.contains("<UserId>STUDIO\\Mario</UserId>"));
        assert!(xml.contains("<LogonType>InteractiveToken</LogonType>"));
        assert!(!xml.contains("<Password>"));
        // la radice del disco esterno
        let root = task_xml(Path::new(r"C:\m.exe"), Path::new(r"E:\"), 21, 0, "u");
        assert!(root.contains("<Arguments>--backup &quot;E:\\.&quot;</Arguments>"), "{root}");
    }
}
