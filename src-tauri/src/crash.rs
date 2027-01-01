//! Una caduta del programma non deve lasciare su disco una copia della memoria: conterrebbe le
//! chiavi dell'archivio aperto e i dati dei pazienti.

/// Da chiamare per prima cosa, in ogni processo del programma.
/// - `SetErrorMode`: una caduta non passa da Segnalazione errori di Windows (né finestra né dump).
///   Vale anche per i processi avviati da questo.
/// - `WerSetFlags`: le uscite immediate (`abort`, che è anche la fine di un panic) ci passano lo
///   stesso; in quel caso il dump non contiene l'heap.
///
/// Non copre il file di paging, l'ibernazione e i dump del browser integrato: per quelli serve il
/// disco cifrato (BitLocker).
#[cfg(windows)]
pub fn no_memory_dumps() {
    use windows_sys::Win32::System::Diagnostics::Debug::{GetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SetErrorMode};
    use windows_sys::Win32::System::ErrorReporting::{WER_FAULT_REPORTING_FLAG_NOHEAP, WerSetFlags};
    // SAFETY: impostano solo dei flag di questo processo
    unsafe {
        SetErrorMode(GetErrorMode() | SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
        WerSetFlags(WER_FAULT_REPORTING_FLAG_NOHEAP);
    }
}

#[cfg(not(windows))]
pub fn no_memory_dumps() {}

#[cfg(all(test, windows))]
mod tests {
    use windows_sys::Win32::System::Diagnostics::Debug::{GetErrorMode, SEM_NOGPFAULTERRORBOX};
    use windows_sys::Win32::System::ErrorReporting::{WER_FAULT_REPORTING_FLAG_NOHEAP, WerGetFlags};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    #[test]
    fn niente_memoria_nei_dump() {
        super::no_memory_dumps();
        let mut flags = 0;
        // SAFETY: legge i flag di questo processo in una variabile locale
        let (mode, r) = unsafe { (GetErrorMode(), WerGetFlags(GetCurrentProcess(), &mut flags)) };
        assert_ne!(mode & SEM_NOGPFAULTERRORBOX, 0);
        assert_eq!(r, 0);
        assert_ne!(flags & WER_FAULT_REPORTING_FLAG_NOHEAP, 0);
    }
}
