//! Utilità condivise: nomi e tipi MIME, scritture sincronizzate, snapshot del DB.

use super::*;

/// Destinazione di un export in chiaro: estensione attesa, cartella esistente, fuori dalla
/// cartella dei dati (vedi `check_plain_dest`).
pub(super) fn check_export_dest(data_dir: &Path, dest: &Path, ext: &str) -> Res<()> {
    let ok_ext = dest.extension().map(|e| e.eq_ignore_ascii_case(ext)).unwrap_or(false);
    if !ok_ext {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            &format!("Il file di destinazione deve avere estensione .{ext}."),
        ));
    }
    check_plain_dest(data_dir, dest)
}

/// Destinazione di un file in chiaro con qualsiasi estensione: cartella esistente e FUORI
/// dall'intera cartella dei dati di MedNagement (non solo `vault/`): `backup-staging/`,
/// `logs/` e il resto finiscono nel backup notturno, che non deve mai contenere dati in chiaro.
/// Fuori anche da ogni cartella `MedNagement-backup` (il backup notturno, attuale o di prima,
/// su questo disco o su un altro): lì un file in chiaro starebbe accanto alle copie cifrate,
/// spesso su un disco esterno.
pub(super) fn check_plain_dest(data_dir: &Path, dest: &Path) -> Res<()> {
    if dest.file_name().is_none() {
        return Err(CommandError::invalid("Scegli un nome per il file."));
    }
    let parent = match dest.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let parent_canon = fs::canonicalize(&parent).map_err(|_| CommandError::invalid("La cartella di destinazione non esiste."))?;
    let inside_data = match fs::canonicalize(data_dir) {
        Ok(data) => parent_canon.starts_with(&data) || same_dir_among_ancestors(&data, &parent_canon),
        Err(_) => false,
    };
    if inside_data {
        return Err(CommandError::invalid(
            "Scegli una cartella fuori da quella dei dati di MedNagement: un file in chiaro lì finirebbe nei backup.",
        ));
    }
    if inside_backup_folder(&parent_canon) {
        return Err(CommandError::invalid(
            "Scegli una cartella fuori da quella del backup (MedNagement-backup): il backup contiene solo copie cifrate.",
        ));
    }
    Ok(())
}

/// `dir` o una cartella che la contiene è `target` raggiunta per un'altra strada: una
/// condivisione (`\\localhost\C$\…`, `\\NOME-PC\…`), un'unità di rete o `subst`. Il confronto
/// dei percorsi non lo vede; il volume e l'indice della cartella sì.
fn same_dir_among_ancestors(target: &Path, dir: &Path) -> bool {
    match dir_identity(target) {
        Some(id) => dir.ancestors().any(|a| dir_identity(a) == Some(id)),
        None => false,
    }
}

#[cfg(windows)]
fn dir_identity(dir: &Path) -> Option<(u32, u64)> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS,
    };
    // una cartella si apre solo con FILE_FLAG_BACKUP_SEMANTICS; nessun diritto oltre la lettura
    let f = fs::OpenOptions::new().read(true).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(dir).ok()?;
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: handle valido finché `f` vive; `info` è un buffer della dimensione giusta.
    let ok = unsafe { GetFileInformationByHandle(f.as_raw_handle() as _, &mut info) };
    (ok != 0).then(|| (info.dwVolumeSerialNumber, (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow)))
}

#[cfg(not(windows))]
fn dir_identity(_dir: &Path) -> Option<(u32, u64)> {
    None
}

/// `dir` (già risolta) è una cartella `MedNagement-backup` o sta dentro una di esse.
fn inside_backup_folder(dir: &Path) -> bool {
    dir.ancestors()
        .filter_map(Path::file_name)
        .any(|n| n.to_string_lossy().eq_ignore_ascii_case(crate::backup::BACKUP_FOLDER))
}

pub(super) fn display_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.to_string_lossy().into_owned())
}

/// Data e ora del computer: anno, mese, giorno, ore, minuti, secondi. `None` fuori da Windows.
#[cfg(windows)]
pub(super) fn local_time() -> Option<[u16; 6]> {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    // SAFETY: GetLocalTime scrive solo nella struttura passata.
    let t = unsafe {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    Some([t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond])
}

#[cfg(not(windows))]
pub(super) fn local_time() -> Option<[u16; 6]> {
    None
}

pub(super) fn mime_for(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "pdf" => "application/pdf",
        "dcm" => "application/dicom",
        "stl" => "model/stl",
        "txt" => "text/plain",
        _ => "application/octet-stream",
    }
}

/// Tipo dai primi byte del file, per i formati da anteprima che arrivano senza estensione
/// (DICOM con "DICM" dopo 128 byte, TIFF). `None` se non riconosciuto o non leggibile.
pub(super) fn sniff_mime(path: &Path) -> Option<&'static str> {
    use std::io::Read;
    let mut head = [0u8; 132];
    let mut f = File::open(path).ok()?;
    let mut n = 0;
    while n < head.len() {
        match f.read(&mut head[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(_) => return None,
        }
    }
    match crate::preview::sniff_ext(&head[..n])? {
        "dcm" => Some("application/dicom"),
        "tif" => Some("image/tiff"),
        _ => None,
    }
}

/// File di sistema che non vanno importati quando si trascina una cartella.
pub(super) fn is_ignored_child(name: &str) -> bool {
    name.starts_with('.') || name.eq_ignore_ascii_case("thumbs.db") || name.eq_ignore_ascii_case("desktop.ini")
}

pub(super) fn check_len(s: &str, max: usize) -> Res<()> {
    if s.chars().count() > max { Err(CommandError::invalid("Testo troppo lungo.")) } else { Ok(()) }
}

pub(super) fn write_replace_synced(dest: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut tmp = dest.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let mut f = File::create(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    fs::rename(&tmp, dest)
}

/// Snapshot cifrato del DB in `dir/gestionale.db` più il suo checkpoint in
/// `dir/audit.checkpoint`. Il checkpoint si legge PRIMA della copia e si scrive DOPO: lo
/// snapshot contiene sempre almeno le righe del checkpoint accanto, anche se un'operazione
/// pesante scrive nel frattempo su un'altra connessione o se il processo si interrompe tra i
/// due passi. Per ripristinare si usano i due file di questa cartella insieme.
pub(super) fn write_snapshot(db: &Db, keys: &Keys, dir: &Path) -> Res<()> {
    fs::create_dir_all(dir).map_err(|_| CommandError::new(ErrorCode::IoError, "Cartella di backup non accessibile."))?;
    let cp = db.audit_checkpoint()?;
    let tmp = dir.join("gestionale.db.new");
    let _ = fs::remove_file(&tmp);
    db.backup_to(&tmp, keys)?;
    fs::rename(&tmp, dir.join(SNAPSHOT_DB)).map_err(|_| CommandError::new(ErrorCode::IoError, "Impossibile salvare lo snapshot del database."))?;
    write_replace_synced(&dir.join(SNAPSHOT_CHECKPOINT), cp.to_line().as_bytes())
        .map_err(|_| CommandError::new(ErrorCode::IoError, "Impossibile salvare il checkpoint dello snapshot."))
}

pub(super) const SNAPSHOT_DB: &str = crate::backup::DB_FILE;
pub(super) const SNAPSHOT_CHECKPOINT: &str = crate::backup::CHECKPOINT_FILE;
