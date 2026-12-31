//! Copia negli appunti di un recapito del paziente, fuori dalla cronologia di Windows (Win+V) e
//! dalla sincronizzazione con altri dispositivi: gli appunti del browser non lo permettono.

#[cfg(windows)]
pub fn copy_private(owner: windows_sys::Win32::Foundation::HWND, text: &str) -> std::io::Result<()> {
    use std::io::Error;
    use windows_sys::Win32::Foundation::{GlobalFree, HANDLE};
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData};
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

    const CF_UNICODETEXT: u32 = 13;
    /// Per ognuno il valore `0` (o la sola presenza, per il primo) dice di no.
    const PRIVATE: [&str; 3] =
        ["ExcludeClipboardContentFromMonitorProcessing", "CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"];
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();

    /// Gli appunti restano aperti (e bloccati per tutti) finché non si chiudono.
    struct Opened;
    impl Drop for Opened {
        fn drop(&mut self) {
            // SAFETY: creato solo dopo un `OpenClipboard` riuscito
            unsafe { CloseClipboard() };
        }
    }

    fn put(format: u32, bytes: &[u8]) -> std::io::Result<()> {
        // SAFETY: il blocco è grande `bytes.len()` e si scrive solo mentre è bloccato in memoria;
        // dopo un `SetClipboardData` riuscito appartiene a Windows, altrimenti lo si libera qui
        unsafe {
            let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
            if mem.is_null() {
                return Err(Error::last_os_error());
            }
            let p = GlobalLock(mem).cast::<u8>();
            if p.is_null() {
                let e = Error::last_os_error();
                GlobalFree(mem);
                return Err(e);
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
            GlobalUnlock(mem);
            if SetClipboardData(format, mem as HANDLE).is_null() {
                let e = Error::last_os_error();
                GlobalFree(mem);
                return Err(e);
            }
        }
        Ok(())
    }

    // un altro programma può tenerli aperti per qualche istante
    let mut tries = 0;
    // SAFETY: `owner` è la finestra dell'app
    while unsafe { OpenClipboard(owner) } == 0 {
        tries += 1;
        if tries == 10 {
            return Err(Error::last_os_error());
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let _opened = Opened;
    // SAFETY: gli appunti sono aperti da qui
    if unsafe { EmptyClipboard() } == 0 {
        return Err(Error::last_os_error());
    }
    // prima i divieti: se uno non si può scrivere, il testo non si copia
    for name in PRIVATE {
        // SAFETY: stringa UTF-16 terminata da zero
        let format = unsafe { RegisterClipboardFormatW(wide(name).as_ptr()) };
        if format == 0 {
            return Err(Error::last_os_error());
        }
        put(format, &0u32.to_ne_bytes())?;
    }
    put(CF_UNICODETEXT, &wide(text).iter().flat_map(|c| c.to_ne_bytes()).collect::<Vec<u8>>())
}
