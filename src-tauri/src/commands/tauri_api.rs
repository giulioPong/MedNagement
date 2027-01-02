//! Involucri `#[tauri::command]` e avvio dell'app (Tauri v2). Nessuna logica: ogni comando
//! clona l'`Arc<AppCore>` e delega a `spawn_blocking`, così Argon2, disco e ZIP non
//! bloccano mai il thread principale e nessun `MutexGuard` attraversa un `.await`.
//!
//! In `lib.rs` del progetto Tauri:
//! ```ignore
//! mod commands; mod crypto; mod db; mod storage;
//! #[cfg_attr(mobile, tauri::mobile_entry_point)]
//! pub fn run() { commands::tauri_api::run() }
//! ```
//!
//! Eventi verso il frontend: `vault-locked` (mostra subito la Lock Screen; arriva anche con
//! Win+L, cambio utente e sospensione, vedi `session_watcher`), `idle-warning` (secondi al blocco
//! per inattività, nell'ultimo minuto; `null` se c'è stata attività e l'avviso va tolto),
//! `upload-progress` e `import-progress` `{ done, total }` e `backup-error` `{ message }` (archivio bloccato,
//! ma checkpoint o snapshot non salvati: va mostrato un avviso), `maintenance-report`
//! (esito della manutenzione dopo lo sblocco) e
//! `maintenance-error` `{ message }`, `phone-status` (`PhoneStatus`, "Collega telefono").
//!
//! Upload: il frontend NON legge i file in JavaScript. Ottiene i percorsi dal drag-and-drop
//! nativo (`getCurrentWebview().onDragDropEvent`) o da `open()` di `@tauri-apps/plugin-dialog`
//! e li passa qui; per l'export il percorso di destinazione arriva da `save()`. Le
//! capabilities concedono solo `dialog:allow-open` e `dialog:allow-save`. Rust apre i file
//! e li cifra in streaming. Limite di sicurezza: una WebView compromessa potrebbe passare
//! percorsi arbitrari, quindi il frontend non deve mai caricare contenuti remoti (CSP
//! restrittiva, nessuna navigazione esterna).
//!
//! Viewer: `open_document` risponde con byte grezzi (`tauri::ipc::Response`), non con un array
//! JSON. Lato React: `new Blob([buf], { type: mime })`, `URL.createObjectURL`, e
//! `URL.revokeObjectURL` alla chiusura dell'anteprima. Rust azzera il proprio buffer, ma le
//! copie nella WebView non sono controllabili da qui.

use super::*;
use crate::backup::{default_data_dir, InstanceLock, DB_FILE, STAGING_DIR, VAULT_DIR};
use crate::session_watcher::SessionWatcher;
use std::sync::{Arc, Mutex};
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};
use serde::Deserialize;
use tauri_plugin_updater::UpdaterExt;

type Core<'a> = State<'a, Arc<AppCore>>;

/// Buffer dei log, svuotato per ultimo su `RunEvent::Exit`.
struct LogGuard(Mutex<Option<tracing_appender::non_blocking::WorkerGuard>>);

/// Il watcher di sessione, fermato su `RunEvent::Exit`.
struct WatcherSlot(Mutex<Option<SessionWatcher>>);

const IDLE_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const WATCH_INTERVAL: Duration = Duration::from_secs(5);
const SNAPSHOT_EVERY_TICKS: u32 = 360; // 30 minuti
/// All'avvio: attesa massima del lock di istanza (il backup notturno lo tiene pochi istanti).
const INSTANCE_LOCK_WAIT: Duration = Duration::from_secs(30);
/// Alla chiusura: attesa massima delle operazioni pesanti prima dello snapshot finale.
const SHUTDOWN_WAIT: Duration = Duration::from_secs(30);

#[derive(Clone, Serialize)]
struct BackupErrorPayload {
    message: String,
}

fn emit_backup_error(app: &AppHandle, e: &CommandError) {
    tracing::warn!(code = ?e.code, "checkpoint o snapshot non salvati");
    let _ = app.emit("backup-error", BackupErrorPayload { message: e.message.clone() });
}

#[derive(ts_rs::TS, Clone, Serialize)]
#[ts(export, rename = "Progress")]
struct ProgressPayload {
    done: usize,
    total: usize,
}

async fn blocking<T, F>(command: &'static str, f: F) -> Res<T>
where
    F: FnOnce() -> Res<T> + Send + 'static,
    T: Send + 'static,
{
    let started = Instant::now();
    let r = tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|_| CommandError::new(ErrorCode::Internal, "Operazione interrotta."))?;
    log_command(command, started.elapsed(), r.as_ref().err());
    r
}

/// Comandi chiamati di continuo (ricerca mentre si scrive, keep-alive, liste): l'esito
/// positivo va a `debug`, altrimenti 30 giorni di log sarebbero quasi solo questi.
const FREQUENT: &[&str] =
    &["status", "keep_alive", "key_rotation_status", "search_patients", "list_patients", "get_patient", "list_documents", "list_notes", "list_trash", "list_recalls", "list_appointments"];

/// Una riga per comando: nome, durata e, se fallito, solo il codice. Mai il messaggio
/// (vedi `logging`), mai argomenti o id.
fn log_command(command: &'static str, elapsed: Duration, err: Option<&CommandError>) {
    let duration_ms = elapsed.as_millis() as u64;
    match err {
        None if FREQUENT.contains(&command) => tracing::debug!(command, duration_ms, "ok"),
        None => tracing::info!(command, duration_ms, "ok"),
        // atteso: la UI chiede ancora qualcosa dopo il blocco
        Some(e) if e.code == ErrorCode::Locked => tracing::debug!(command, code = ?e.code, duration_ms, "failed"),
        Some(e) => tracing::warn!(command, code = ?e.code, duration_ms, "failed"),
    }
}

/// Dopo ogni sblocco: se il backup notturno non è mai stato configurato lo attiva con cartella
/// e ora predefinite e fa subito il primo backup; se la sua attività di Windows è sparita la
/// ricrea. Solo nell'app installata (in sviluppo creerebbe un'attività che avvia l'eseguibile
/// di prova). In sottofondo: lo sblocco non aspetta.
fn spawn_backup_setup(core: Arc<AppCore>) {
    if cfg!(debug_assertions) {
        return;
    }
    tauri::async_runtime::spawn_blocking(move || {
        let Ok(exe) = std::env::current_exe() else { return };
        match core.ensure_backup_configured(&exe) {
            Ok(true) => match core.run_backup_now() {
                Ok(_) => tracing::info!("primo backup completato"),
                Err(e) => tracing::warn!(code = ?e.code, "primo backup non riuscito"),
            },
            Ok(false) => {}
            Err(e) => tracing::warn!(code = ?e.code, "backup notturno non configurato"),
        }
    });
}

/// Dopo ogni sblocco: quarantena degli orfani, senza bloccare nessuno.
/// L'esito arriva al frontend come evento; un blocco nel frattempo non è un errore.
fn spawn_maintenance(app: AppHandle, core: Arc<AppCore>) {
    tauri::async_runtime::spawn_blocking(move || match core.maintenance() {
        Ok(report) => {
            tracing::info!(
                quarantined = report.quarantined_files,
                interrupted = report.interrupted,
                already_running = report.already_running,
                "manutenzione"
            );
            let _ = app.emit("maintenance-report", report);
        }
        Err(e) if e.code == ErrorCode::Locked => {}
        Err(e) => {
            tracing::warn!(code = ?e.code, "manutenzione non riuscita");
            let _ = app.emit("maintenance-error", BackupErrorPayload { message: e.message });
        }
    });
}

/// Dopo lo sblocco: il registro per intero e il confronto con il backup, senza far aspettare nessuno.
/// Solo un problema arriva al frontend, che mostra lo stesso avviso dello sblocco.
fn spawn_audit_check(app: AppHandle, core: Arc<AppCore>) {
    tauri::async_runtime::spawn_blocking(move || match core.audit_background_check() {
        Ok(None) => {}
        Ok(Some(info)) => {
            let _ = app.emit("audit-warning", info);
        }
        Err(e) if e.code == ErrorCode::Locked => {}
        Err(e) => tracing::warn!(code = ?e.code, "controllo del registro in sottofondo non riuscito"),
    });
}

/// Documenti da ricifrare dopo un cambio della chiave principale: in sottofondo, da dove era rimasta.
fn spawn_key_rotation(core: Arc<AppCore>) {
    tauri::async_runtime::spawn_blocking(move || match core.run_key_rotation() {
        Ok(()) => {}
        Err(e) if e.code == ErrorCode::Locked => {}
        Err(e) => tracing::warn!(code = ?e.code, "ricifratura dei documenti"),
    });
}

// ───────── ciclo di vita ─────────

#[tauri::command]
pub async fn status(core: Core<'_>) -> Res<Status> {
    let core = core.inner().clone();
    blocking("status", move || Ok(core.status())).await
}

#[tauri::command]
pub async fn setup_vault(core: Core<'_>, password: String) -> Res<UnlockInfo> {
    let core = core.inner().clone();
    let c2 = core.clone();
    let info = blocking("setup_vault", move || core.setup_vault(&password)).await?;
    spawn_backup_setup(c2); // archivio nuovo: backup notturno subito attivo
    Ok(info)
}

#[tauri::command]
pub async fn unlock(app: AppHandle, core: Core<'_>, password: String) -> Res<UnlockInfo> {
    let core = core.inner().clone();
    let c2 = core.clone();
    let info = blocking("unlock", move || core.unlock(&password)).await?;
    spawn_backup_setup(c2.clone());
    spawn_maintenance(app.clone(), c2.clone());
    spawn_audit_check(app, c2.clone());
    spawn_key_rotation(c2);
    Ok(info)
}

/// Password dimenticata: nuova password con la chiave di recupero. Apre la sessione.
#[tauri::command]
pub async fn recover_vault(app: AppHandle, core: Core<'_>, recovery_key: String, new_password: String) -> Res<UnlockInfo> {
    let core = core.inner().clone();
    let c2 = core.clone();
    let info = blocking("recover_vault", move || core.recover_vault(&recovery_key, &new_password)).await?;
    spawn_backup_setup(c2.clone());
    spawn_maintenance(app.clone(), c2.clone());
    spawn_audit_check(app, c2.clone());
    spawn_key_rotation(c2);
    Ok(info)
}

/// Nuova chiave di recupero, da mostrare: vale dopo `confirm_recovery_key`. Serve la password attuale.
#[tauri::command]
pub async fn regenerate_recovery_key(core: Core<'_>, password: String) -> Res<String> {
    let core = core.inner().clone();
    blocking("regenerate_recovery_key", move || core.regenerate_recovery_key(&password)).await
}

/// La chiave mostrata è al sicuro: diventa valida e la precedente smette di valere.
#[tauri::command]
pub async fn confirm_recovery_key(core: Core<'_>) -> Res<()> {
    let core = core.inner().clone();
    blocking("confirm_recovery_key", move || core.confirm_recovery_key()).await
}

/// Documenti, tempo e spazio per la nuova chiave principale, misurati su questo computer.
#[tauri::command]
pub async fn estimate_key_rotation(core: Core<'_>) -> Res<KeyRotationEstimateDto> {
    let core = core.inner().clone();
    blocking("estimate_key_rotation", move || core.estimate_key_rotation()).await
}

/// Nuova chiave principale con una nuova password: restituisce la chiave di recupero da stampare.
/// Vale dopo `confirm_key_rotation`.
#[tauri::command]
pub async fn prepare_key_rotation(core: Core<'_>, password: String, new_password: String) -> Res<String> {
    let core = core.inner().clone();
    blocking("prepare_key_rotation", move || core.prepare_key_rotation(&password, &new_password)).await
}

#[tauri::command]
pub async fn confirm_key_rotation(app: AppHandle, core: Core<'_>) -> Res<()> {
    let core = core.inner().clone();
    let c2 = core.clone();
    let r = blocking("confirm_key_rotation", move || core.confirm_key_rotation()).await;
    match &r {
        Ok(()) => spawn_key_rotation(c2),
        Err(e) if e.code == ErrorCode::Locked => {
            let _ = app.emit("vault-locked", ());
        }
        Err(_) => {}
    }
    r
}

#[tauri::command]
pub async fn pause_key_rotation(core: Core<'_>) -> Res<()> {
    let core = core.inner().clone();
    blocking("pause_key_rotation", move || core.pause_key_rotation()).await
}

#[tauri::command]
pub async fn resume_key_rotation(core: Core<'_>) -> Res<()> {
    let core = core.inner().clone();
    let c2 = core.clone();
    blocking("resume_key_rotation", move || core.resume_key_rotation()).await?;
    spawn_key_rotation(c2);
    Ok(())
}

#[tauri::command]
pub async fn key_rotation_status(core: Core<'_>) -> Res<KeyRotationStatusDto> {
    let core = core.inner().clone();
    blocking("key_rotation_status", move || core.key_rotation_status()).await
}

#[tauri::command]
pub async fn lock_vault(app: AppHandle, core: Core<'_>) -> Res<()> {
    let core = core.inner().clone();
    let r = blocking("lock_vault", move || core.lock()).await;
    // la sessione è chiusa anche se il salvataggio è fallito: la Lock Screen va mostrata
    let _ = app.emit("vault-locked", ());
    r.map(|_| ())
}

/// Rinvia il blocco per inattività: da chiamare (al più una volta al minuto) quando il
/// frontend rileva mouse o tastiera. Errore `LOCKED` se la sessione è già scaduta.
#[tauri::command]
pub async fn keep_alive(core: Core<'_>) -> Res<()> {
    let core = core.inner().clone();
    blocking("keep_alive", move || core.keep_alive()).await
}

#[tauri::command]
pub async fn change_password(core: Core<'_>, old_password: String, new_password: String) -> Res<()> {
    let core = core.inner().clone();
    blocking("change_password", move || core.change_password(&old_password, &new_password)).await
}

// ───────── pazienti ─────────

#[tauri::command]
pub async fn search_patients(core: Core<'_>, query: String, limit: Option<u32>) -> Res<Vec<PatientHitDto>> {
    let core = core.inner().clone();
    blocking("search_patients", move || core.search_patients(&query, limit.unwrap_or(20))).await
}

// I parametri sono il contratto IPC con l'interfaccia (un campo per argomento): raggrupparli
// in una struct cambierebbe la chiamata da TypeScript.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn create_patient(
    core: Core<'_>,
    first_name: String,
    last_name: String,
    birth_date: String,
    fiscal_code: Option<String>,
    phone: Option<String>,
    email: Option<String>,
    address: Option<String>,
    sex: Option<String>,
    birth_place: Option<String>,
    birth_place_code: Option<String>,
    guardian: Option<GuardianInput>,
) -> Res<String> {
    let core = core.inner().clone();
    blocking("create_patient", move || {
        core.create_patient(&PatientFields {
            phone: phone.as_deref(),
            email: email.as_deref(),
            address: address.as_deref(),
            sex: sex.as_deref(),
            birth_place: birth_place.as_deref(),
            birth_place_code: birth_place_code.as_deref(),
            guardian: guardian.as_ref().map(GuardianInput::fields),
            ..PatientFields::new(&first_name, &last_name, &birth_date, fiscal_code.as_deref())
        })
    })
    .await
}

// I parametri sono il contratto IPC con l'interfaccia (un campo per argomento): raggrupparli
// in una struct cambierebbe la chiamata da TypeScript.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn update_patient(
    core: Core<'_>,
    id: String,
    data_version: Option<String>,
    first_name: String,
    last_name: String,
    birth_date: String,
    fiscal_code: Option<String>,
    phone: Option<String>,
    email: Option<String>,
    address: Option<String>,
    sex: Option<String>,
    birth_place: Option<String>,
    birth_place_code: Option<String>,
    guardian: Option<GuardianInput>,
) -> Res<()> {
    let core = core.inner().clone();
    blocking("update_patient", move || {
        core.update_patient(
            &id,
            data_version.as_deref(),
            &PatientFields {
                phone: phone.as_deref(),
                email: email.as_deref(),
                address: address.as_deref(),
                sex: sex.as_deref(),
                birth_place: birth_place.as_deref(),
                birth_place_code: birth_place_code.as_deref(),
                guardian: guardian.as_ref().map(GuardianInput::fields),
                ..PatientFields::new(&first_name, &last_name, &birth_date, fiscal_code.as_deref())
            },
        )
    })
    .await
}

#[tauri::command]
pub async fn get_patient(core: Core<'_>, id: String) -> Res<PatientDto> {
    let core = core.inner().clone();
    blocking("get_patient", move || core.get_patient(&id)).await
}

#[tauri::command]
pub async fn delete_patient(core: Core<'_>, id: String) -> Res<()> {
    let core = core.inner().clone();
    blocking("delete_patient", move || core.delete_patient(&id)).await
}

#[tauri::command]
/// `clearFiscalCode: true` dopo un DUPLICATE_FISCAL_CODE: ripristina togliendo il codice
/// fiscale, ora assegnato a un'altra scheda attiva.
pub async fn restore_patient(core: Core<'_>, id: String, clear_fiscal_code: Option<bool>) -> Res<()> {
    let core = core.inner().clone();
    blocking("restore_patient", move || {
        if clear_fiscal_code.unwrap_or(false) {
            core.restore_patient_without_fiscal_code(&id)
        } else {
            core.restore_patient(&id)
        }
    })
    .await
}

// ───────── documenti ─────────

#[tauri::command]
pub async fn list_documents(core: Core<'_>, patient_id: String, tag: Option<String>) -> Res<Vec<DocumentDto>> {
    let core = core.inner().clone();
    blocking("list_documents", move || core.list_documents(&patient_id, tag.as_deref())).await
}

#[tauri::command]
pub async fn delete_document(core: Core<'_>, id: String) -> Res<()> {
    let core = core.inner().clone();
    blocking("delete_document", move || core.delete_document(&id)).await
}

#[tauri::command]
pub async fn restore_document(core: Core<'_>, id: String) -> Res<()> {
    let core = core.inner().clone();
    blocking("restore_document", move || core.restore_document(&id)).await
}

/// Cambia la categoria di un documento (es. dopo un caricamento di file misti).
#[tauri::command]
pub async fn update_document_category(core: Core<'_>, doc_id: String, category: String) -> Res<()> {
    let core = core.inner().clone();
    blocking("update_document_category", move || core.update_document_category(&doc_id, &category)).await
}

#[tauri::command]
pub async fn reassign_document(core: Core<'_>, doc_id: String, new_patient_id: String) -> Res<()> {
    let core = core.inner().clone();
    blocking("reassign_document", move || core.reassign_document(&doc_id, &new_patient_id)).await
}

#[tauri::command]
pub async fn list_trash(core: Core<'_>) -> Res<TrashDto> {
    let core = core.inner().clone();
    blocking("list_trash", move || core.list_trash()).await
}

#[tauri::command]
pub async fn upload_documents(
    app: AppHandle,
    core: Core<'_>,
    patient_id: String,
    items: Vec<UploadItem>,
) -> Res<UploadReport> {
    let core = core.inner().clone();
    blocking("upload_documents", move || {
        core.upload_documents(&patient_id, &items, |done, total| {
            let _ = app.emit("upload-progress", ProgressPayload { done, total });
        })
    })
    .await
}

/// Risponde con i byte grezzi del documento. Nome, tipo e dimensione li ha già la lista documenti.
#[tauri::command]
pub async fn open_document(core: Core<'_>, id: String) -> Res<Response> {
    let core = core.inner().clone();
    blocking("open_document", move || {
        let (_meta, mut bytes) = core.open_document(&id)?;
        // si sposta il Vec nella risposta invece di copiarlo (fino a 50 MB): il buffer
        // dentro `Zeroizing` resta vuoto, e il Vec passato a Tauri non viene azzerato
        Ok(Response::new(std::mem::take(&mut *bytes)))
    })
    .await
}

/// "Collega telefono": apre il collegamento; lo stato arriva con l'evento
/// `phone-status` fino alla chiusura.
#[tauri::command]
pub async fn phone_start(app: AppHandle, core: Core<'_>) -> Res<PhoneLink> {
    let core = core.inner().clone();
    blocking("phone_start", move || {
        let status = app.clone();
        core.phone_start(
            move |s| {
                let _ = status.emit("phone-status", s);
            },
            // "Disconnetti e blocca l'archivio" sul telefono: il PC torna alla password
            move || {
                let _ = app.emit("vault-locked", ());
            },
        )
    })
    .await
}

/// Scheda aperta sul computer, che il telefono segue; restituisce il nome che mostra.
#[tauri::command]
pub async fn phone_patient(core: Core<'_>, patient_id: Option<String>) -> Res<Option<PhonePatientDto>> {
    let core = core.inner().clone();
    blocking("phone_patient", move || core.phone_patient(patient_id.as_deref())).await
}

#[tauri::command]
pub async fn phone_stop(core: Core<'_>, session: u32) -> Res<()> {
    let core = core.inner().clone();
    blocking("phone_stop", move || {
        core.phone_stop(session);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn phone_status(core: Core<'_>) -> Res<PhoneStatus> {
    let core = core.inner().clone();
    blocking("phone_status", move || Ok(core.phone_status())).await
}

#[tauri::command]
pub async fn list_notes(core: Core<'_>, patient_id: String) -> Res<Vec<PatientNoteDto>> {
    let core = core.inner().clone();
    blocking("list_notes", move || core.list_notes(&patient_id)).await
}

/// Genitore o tutore come arriva dal modulo del paziente (`null` = nessuno).
#[derive(ts_rs::TS, Debug, Deserialize)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct GuardianInput {
    #[ts(as = "crate::commands::ts_types::GuardianRole")]
    role: String,
    name: String,
    fiscal_code: Option<String>,
    phone: Option<String>,
    email: Option<String>,
}

impl GuardianInput {
    fn fields(&self) -> crate::db::GuardianFields<'_> {
        crate::db::GuardianFields {
            role: &self.role,
            name: &self.name,
            fiscal_code: self.fiscal_code.as_deref(),
            phone: self.phone.as_deref(),
            email: self.email.as_deref(),
        }
    }
}

/// Annotazione del diario clinico come arriva dal frontend.
#[derive(ts_rs::TS, Debug, Deserialize)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct NoteInput {
    visit_date: String,
    #[serde(default)]
    reason: String,
    #[serde(default)]
    body: String,
    next_visit_date: Option<String>,
    #[serde(default)]
    document_ids: Vec<String>,
    #[serde(default)]
    teeth: Vec<u8>,
}

impl NoteInput {
    fn fields(&self) -> NoteFields<'_> {
        NoteFields {
            visit_date: &self.visit_date,
            reason: &self.reason,
            body: &self.body,
            next_visit_date: self.next_visit_date.as_deref(),
            document_ids: &self.document_ids,
            teeth: &self.teeth,
        }
    }
}

#[tauri::command]
pub async fn add_note(core: Core<'_>, patient_id: String, note: NoteInput) -> Res<PatientNoteDto> {
    let core = core.inner().clone();
    blocking("add_note", move || core.add_note(&patient_id, &note.fields())).await
}

#[tauri::command]
pub async fn update_note(core: Core<'_>, note_id: String, note: NoteInput) -> Res<PatientNoteDto> {
    let core = core.inner().clone();
    blocking("update_note", move || core.update_note(&note_id, &note.fields())).await
}

/// Richiami in scadenza (pagina iniziale).
#[tauri::command]
pub async fn list_recalls(core: Core<'_>) -> Res<Vec<RecallDto>> {
    let core = core.inner().clone();
    blocking("list_recalls", move || core.list_recalls()).await
}

/// Appuntamento come arriva dal frontend: o `patientId` o `label`.
#[derive(ts_rs::TS, Debug, Deserialize)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct AppointmentInput {
    patient_id: Option<String>,
    /// Nome di chi non ha la scheda, o di un impegno. Vuoto se c'è il paziente.
    label: String,
    day: String,
    start_min: u16,
    duration_min: u16,
    reason: String,
}

impl AppointmentInput {
    fn fields(&self) -> crate::db::AppointmentFields<'_> {
        crate::db::AppointmentFields {
            patient_id: self.patient_id.as_deref(),
            label: &self.label,
            day: &self.day,
            start_min: self.start_min,
            duration_min: self.duration_min,
            reason: &self.reason,
        }
    }
}

/// Appuntamenti di un giorno (agenda).
#[tauri::command]
pub async fn list_appointments(core: Core<'_>, day: String) -> Res<Vec<AppointmentDto>> {
    let core = core.inner().clone();
    blocking("list_appointments", move || core.list_appointments(&day)).await
}

#[tauri::command]
pub async fn add_appointment(core: Core<'_>, appointment: AppointmentInput) -> Res<AppointmentDto> {
    let core = core.inner().clone();
    blocking("add_appointment", move || core.add_appointment(&appointment.fields())).await
}

#[tauri::command]
pub async fn update_appointment(core: Core<'_>, id: String, appointment: AppointmentInput) -> Res<AppointmentDto> {
    let core = core.inner().clone();
    blocking("update_appointment", move || core.update_appointment(&id, &appointment.fields())).await
}

#[tauri::command]
pub async fn set_appointment_status(core: Core<'_>, id: String, status: String) -> Res<AppointmentDto> {
    let core = core.inner().clone();
    blocking("set_appointment_status", move || core.set_appointment_status(&id, &status)).await
}

/// Eliminazione definitiva, senza cestino.
#[tauri::command]
pub async fn delete_appointment(core: Core<'_>, id: String) -> Res<()> {
    let core = core.inner().clone();
    blocking("delete_appointment", move || core.delete_appointment(&id)).await
}

/// Testo della segnalazione di un problema (per copiarlo). Anche ad archivio bloccato.
#[tauri::command]
pub async fn problem_report(core: Core<'_>, description: String, logs_file: Option<String>) -> Res<ProblemReportDto> {
    let core = core.inner().clone();
    let webview = tauri::webview_version().ok();
    blocking("problem_report", move || core.problem_report(&description, logs_file.as_deref(), webview.as_deref())).await
}

/// Apre il programma di posta con la segnalazione verso l'assistenza di MedNagement (indirizzo fisso).
#[tauri::command]
pub async fn open_problem_email(core: Core<'_>, description: String, logs_file: Option<String>) -> Res<ProblemEmailDto> {
    let core = core.inner().clone();
    let webview = tauri::webview_version().ok();
    blocking("open_problem_email", move || core.open_problem_email(&description, logs_file.as_deref(), webview.as_deref())).await
}

/// Statistiche dell'archivio (pagina "Statistiche").
#[tauri::command]
pub async fn get_stats(core: Core<'_>) -> Res<StatsReportDto> {
    let core = core.inner().clone();
    blocking("get_stats", move || core.get_stats()).await
}

#[derive(ts_rs::TS, Debug, Deserialize)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct AnamnesisInput {
    #[serde(default)]
    allergies: String,
    #[serde(default)]
    conditions: String,
    #[serde(default)]
    medications: String,
    #[serde(default)]
    clinical_notes: String,
}

#[tauri::command]
pub async fn save_anamnesis(core: Core<'_>, patient_id: String, base: Option<String>, anamnesis: AnamnesisInput) -> Res<AnamnesisDto> {
    let core = core.inner().clone();
    blocking("save_anamnesis", move || {
        core.save_anamnesis(
            &patient_id,
            base.as_deref(),
            &AnamnesisFields {
                allergies: &anamnesis.allergies,
                conditions: &anamnesis.conditions,
                medications: &anamnesis.medications,
                clinical_notes: &anamnesis.clinical_notes,
            },
        )
    })
    .await
}

#[tauri::command]
pub async fn delete_note(core: Core<'_>, note_id: String) -> Res<()> {
    let core = core.inner().clone();
    blocking("delete_note", move || core.delete_note(&note_id)).await
}

/// Elenco dei pazienti, ordinato e a pagine: tutti, o solo quelli che corrispondono a ricerca e filtri.
#[tauri::command]
pub async fn list_patients(
    core: Core<'_>, query: String, filters: crate::db::PatientFilters, sort: String, limit: u32, offset: u32,
) -> Res<PatientListDto> {
    let core = core.inner().clone();
    blocking("list_patients", move || core.filter_patients(&query, &filters, &sort, limit, offset)).await
}

/// Scarica in chiaro un solo documento nel percorso scelto con `save()`.
#[tauri::command]
pub async fn export_document(core: Core<'_>, id: String, dest_path: String) -> Res<u64> {
    let core = core.inner().clone();
    blocking("export_document", move || core.export_document(&id, Path::new(&dest_path))).await
}

#[tauri::command]
pub async fn export_patient_zip(core: Core<'_>, patient_id: String, dest_path: String) -> Res<ExportDto> {
    let core = core.inner().clone();
    blocking("export_patient_zip", move || core.export_patient_zip(&patient_id, Path::new(&dest_path))).await
}

/// Import dello storico: anteprima senza scritture (vedi `commands/import.rs`).
#[tauri::command]
pub async fn preview_import(core: Core<'_>, root_path: String) -> Res<ImportPreviewDto> {
    let core = core.inner().clone();
    blocking("preview_import", move || core.preview_import(Path::new(&root_path))).await
}

/// Import dello storico: crea i pazienti mancanti e carica i file, con avanzamento.
#[tauri::command]
pub async fn import_directory(app: AppHandle, core: Core<'_>, root_path: String) -> Res<ImportReportDto> {
    let core = core.inner().clone();
    blocking("import_directory", move || {
        core.import_directory(Path::new(&root_path), |done, total| {
            let _ = app.emit("import-progress", ProgressPayload { done, total });
        })
    })
    .await
}

/// Registro degli accessi in CSV. Date facoltative `YYYY-MM-DD` (giorni locali), estremi inclusi.
#[tauri::command]
pub async fn export_audit_csv(
    core: Core<'_>,
    dest_path: String,
    date_from: Option<String>,
    date_to: Option<String>,
) -> Res<AuditExportDto> {
    let core = core.inner().clone();
    blocking("export_audit_csv", move || core.export_audit_csv(Path::new(&dest_path), date_from.as_deref(), date_to.as_deref())).await
}

// ───────── aggiornamenti ─────────

/// Oltre questo tempo il controllo rinuncia: offline o GitHub lento non devono pesare.
const UPDATE_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(ts_rs::TS, Clone, Serialize)]
#[ts(export, rename = "UpdateInfo")]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfoDto {
    pub version: String,
    pub current_version: String,
    pub notes: Option<String>,
    /// Data di pubblicazione, `YYYY-MM-DD`.
    pub date: Option<String>,
}

fn update_error(what: &str, e: &tauri_plugin_updater::Error) -> CommandError {
    // nel log solo il tipo di errore: nessun indirizzo, nessun percorso
    tracing::warn!(error = %update_error_kind(e), "{what}");
    CommandError::new(
        ErrorCode::IoError,
        "Non è stato possibile contattare il server degli aggiornamenti: il computer è offline o il server non risponde.",
    )
}

fn update_error_kind(e: &tauri_plugin_updater::Error) -> &'static str {
    use tauri_plugin_updater::Error as E;
    match e {
        E::Reqwest(_) | E::Network(_) => "rete",
        E::Minisign(_) | E::Base64(_) | E::SignatureUtf8(_) | E::SignedVersionMismatch { .. } => "firma",
        E::ReleaseNotFound | E::TargetNotFound(_) | E::TargetsNotFound(..) => "rilascio",
        _ => "altro",
    }
}

/// L'updater, se questa build ha la chiave pubblica per verificare gli aggiornamenti.
fn updater(app: &AppHandle) -> Res<tauri_plugin_updater::UpdaterBuilder> {
    let configured = app
        .config()
        .plugins
        .0
        .get("updater")
        .and_then(|u| u.get("pubkey"))
        .and_then(|k| k.as_str())
        .is_some_and(|k| !k.trim().is_empty());
    if !configured {
        return Err(CommandError::new(ErrorCode::InvalidState, "Gli aggiornamenti non sono configurati in questa versione."));
    }
    Ok(app.updater_builder().timeout(UPDATE_TIMEOUT))
}

/// C'è una versione più nuova? `None` se no. Non scarica nulla.
#[tauri::command]
pub async fn check_update(app: AppHandle) -> Res<Option<UpdateInfoDto>> {
    let started = Instant::now();
    let updater = updater(&app)?.build().map_err(|e| update_error("updater non avviato", &e))?;
    let r = updater.check().await.map_err(|e| update_error("controllo aggiornamenti non riuscito", &e))?;
    log_command("check_update", started.elapsed(), None);
    Ok(r.map(|u| UpdateInfoDto {
        version: u.version.clone(),
        current_version: u.current_version.clone(),
        notes: u.body.clone(),
        date: u.date.map(|d| format!("{:04}-{:02}-{:02}", d.year(), u8::from(d.month()), d.day())),
    }))
}

/// Scarica l'aggiornamento (avanzamento: `update-progress` `{ done, total }`), ne verifica la
/// firma e lo installa. Su Windows l'installer chiude l'app con un'uscita immediata, senza
/// passare da `RunEvent::Exit`: per questo la chiusura pulita (chiavi azzerate, operazioni
/// attese, checkpoint e snapshot, log svuotati) si fa qui, in `on_before_exit`, DOPO la
/// verifica della firma e PRIMA di avviare l'installer.
#[tauri::command]
pub async fn install_update(app: AppHandle, core: Core<'_>) -> Res<()> {
    let core = core.inner().clone();
    if !core.status().unlocked {
        return Err(CommandError::locked());
    }
    let handle = app.clone();
    let shutdown_core = core.clone();
    let updater = updater(&app)?
        .on_before_exit(move || {
            let started = Instant::now();
            match shutdown_core.shutdown(SHUTDOWN_WAIT) {
                Ok(()) => tracing::info!(duration_ms = started.elapsed().as_millis() as u64, "chiusura per aggiornamento"),
                Err(e) => tracing::warn!(code = ?e.code, "chiusura per aggiornamento incompleta"),
            }
            if let Some(slot) = handle.try_state::<LogGuard>() {
                drop(slot.0.lock().unwrap_or_else(|e| e.into_inner()).take());
            }
        })
        .build()
        .map_err(|e| update_error("updater non avviato", &e))?;
    let update = updater
        .check()
        .await
        .map_err(|e| update_error("controllo aggiornamenti non riuscito", &e))?
        .ok_or_else(|| CommandError::new(ErrorCode::NotFound, "Nessun aggiornamento disponibile."))?;
    tracing::info!(from = %update.current_version, to = %update.version, "aggiornamento: download");
    let mut done: usize = 0;
    let progress = app.clone();
    let bytes = update
        .download(
            move |chunk, total| {
                done += chunk;
                let total = total.map(|t| t as usize).unwrap_or(0);
                let _ = progress.emit("update-progress", ProgressPayload { done, total });
            },
            || {},
        )
        .await
        .map_err(|e| update_error("download dell'aggiornamento non riuscito", &e))?;
    // verifica della firma, poi `on_before_exit`, poi l'installer (e l'uscita, su Windows)
    update.install(bytes).map_err(|e| {
        let err = update_error("installazione dell'aggiornamento non riuscita", &e);
        if matches!(update_error_kind(&e), "firma") {
            return CommandError::new(
                ErrorCode::Corrupted,
                "L'aggiornamento scaricato non ha una firma valida ed è stato scartato. Non è stato installato nulla.",
            );
        }
        // se la chiusura era già avvenuta, la Lock Screen va mostrata
        if !core.status().unlocked {
            let _ = app.emit("vault-locked", ());
        }
        err
    })?;
    Ok(())
}

// ───────── impostazioni del cestino ─────────

#[tauri::command]
pub async fn get_trash_settings(core: Core<'_>) -> Res<TrashSettingsDto> {
    let core = core.inner().clone();
    blocking("get_trash_settings", move || core.trash_settings()).await
}

/// Svuotamento automatico (`retentionDays`, `null` = mai) e password per eliminare. Serve la password.
#[tauri::command]
pub async fn set_trash_settings(core: Core<'_>, password: String, retention_days: Option<u32>, require_password: bool) -> Res<TrashSettingsDto> {
    let core = core.inner().clone();
    blocking("set_trash_settings", move || core.set_trash_settings(&password, retention_days, require_password)).await
}

// ───────── odontogramma, privacy, moduli ─────────

/// Condizioni di un dente (vuoto = sano).
#[tauri::command]
pub async fn set_tooth(core: Core<'_>, patient_id: String, tooth: u8, conditions: Vec<String>) -> Res<Vec<String>> {
    let core = core.inner().clone();
    blocking("set_tooth", move || core.set_tooth(&patient_id, tooth, &conditions)).await
}

#[tauri::command]
pub async fn set_document_teeth(core: Core<'_>, doc_id: String, teeth: Vec<u8>) -> Res<Vec<u8>> {
    let core = core.inner().clone();
    blocking("set_document_teeth", move || core.set_document_teeth(&doc_id, &teeth)).await
}

/// Orientamento di un'immagine nel visualizzatore (gradi in senso orario).
#[tauri::command]
pub async fn set_document_rotation(core: Core<'_>, doc_id: String, rotation: u16) -> Res<()> {
    let core = core.inner().clone();
    blocking("set_document_rotation", move || core.set_document_rotation(&doc_id, rotation)).await
}

/// Registra la stampa di un documento, prima di farla.
#[tauri::command]
pub async fn record_document_print(core: Core<'_>, doc_id: String) -> Res<()> {
    let core = core.inner().clone();
    blocking("record_document_print", move || core.record_document_print(&doc_id)).await
}

/// Data della firma dell'informativa privacy e documento firmato (entrambi facoltativi).
#[tauri::command]
pub async fn set_privacy(core: Core<'_>, patient_id: String, signed_on: Option<String>, document_id: Option<String>) -> Res<PrivacyDto> {
    let core = core.inner().clone();
    blocking("set_privacy", move || core.set_privacy(&patient_id, signed_on.as_deref(), document_id.as_deref())).await
}

#[tauri::command]
pub async fn get_print_templates(core: Core<'_>) -> Res<PrintTemplates> {
    let core = core.inner().clone();
    blocking("get_print_templates", move || core.print_templates()).await
}

#[tauri::command]
pub async fn set_print_templates(core: Core<'_>, templates: PrintTemplates) -> Res<PrintTemplates> {
    let core = core.inner().clone();
    blocking("set_print_templates", move || core.set_print_templates(templates)).await
}

// ───────── backup e ripristino ─────────

#[tauri::command]
pub async fn backup_config(core: Core<'_>) -> Res<BackupConfigDto> {
    let core = core.inner().clone();
    blocking("backup_config", move || core.backup_config()).await
}

/// Salva cartella e ora del backup notturno, crea l'attività di Windows e fa il primo backup.
#[tauri::command]
pub async fn configure_backup(core: Core<'_>, folder: String, time: String) -> Res<crate::backup::LastBackup> {
    let core = core.inner().clone();
    let exe = std::env::current_exe().map_err(|_| CommandError::new(ErrorCode::Internal, "Percorso del programma non disponibile."))?;
    blocking("configure_backup", move || core.configure_backup(&folder, &time, &exe)).await
}

#[tauri::command]
pub async fn run_backup_now(core: Core<'_>) -> Res<crate::backup::LastBackup> {
    let core = core.inner().clone();
    blocking("run_backup_now", move || core.run_backup_now()).await
}

#[tauri::command]
pub async fn disable_backup(core: Core<'_>) -> Res<()> {
    let core = core.inner().clone();
    blocking("disable_backup", move || core.disable_backup()).await
}

/// Riapre una copia (cartella del backup o ZIP) senza toccare l'archivio in uso.
#[tauri::command]
pub async fn verify_backup(core: Core<'_>, source: String, password: String) -> Res<RestoreReportDto> {
    let core = core.inner().clone();
    blocking("verify_backup", move || core.verify_backup(Path::new(&source), &password)).await
}

/// Sostituisce l'archivio con una copia (l'attuale resta da parte). Ad archivio bloccato.
#[tauri::command]
pub async fn restore_backup(core: Core<'_>, source: String, password: String) -> Res<RestoreReportDto> {
    let core = core.inner().clone();
    blocking("restore_backup", move || core.restore_backup(Path::new(&source), &password)).await
}

// ───────── disinstallazione ─────────

/// Copia completa dell'archivio cifrato in uno ZIP (prima di disinstallare o da conservare).
#[tauri::command]
pub async fn export_archive_zip(core: Core<'_>, password: String, dest_path: String) -> Res<ArchiveExportDto> {
    let core = core.inner().clone();
    blocking("export_archive_zip", move || core.export_archive_zip(&password, Path::new(&dest_path))).await
}

/// PowerShell di Windows, dal percorso di sistema.
fn windows_powershell() -> PathBuf {
    crate::system32(r"WindowsPowerShell\v1.0\powershell.exe")
}

/// Variabile d'ambiente con il percorso del disinstallatore (vedi `uninstall_app`).
const UNINSTALLER_ENV: &str = "MEDNAGEMENT_UNINSTALLER";
/// Attende la chiusura dell'app, poi avvia il disinstallatore letto da `UNINSTALLER_ENV`.
const UNINSTALL_SCRIPT: &str = "Start-Sleep -Seconds 2; Start-Process -FilePath $env:MEDNAGEMENT_UNINSTALLER";

/// Chiude l'archivio come per un aggiornamento e avvia il disinstallatore di Windows, poi
/// esce. Con `deleteData` (serve la password) il disinstallatore cancella anche la cartella
/// dei dati; altrimenti la lascia dov'è.
#[tauri::command]
pub async fn uninstall_app(app: AppHandle, core: Core<'_>, delete_data: bool, password: Option<String>) -> Res<()> {
    let core = core.inner().clone();
    let uninstaller = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("uninstall.exe")))
        .filter(|p| p.is_file())
        .ok_or_else(|| {
            CommandError::new(
                ErrorCode::InvalidState,
                "Disinstallatore non trovato: funziona solo nell'app installata. Usa Impostazioni di Windows → App.",
            )
        })?;
    {
        let core = core.clone();
        blocking("prepare_uninstall", move || core.prepare_uninstall(delete_data, password.as_deref())).await?;
    }
    tracing::info!(delete_data, "disinstallazione");
    let started = Instant::now();
    match core.shutdown(SHUTDOWN_WAIT) {
        Ok(()) => tracing::info!(duration_ms = started.elapsed().as_millis() as u64, "chiusura per disinstallazione"),
        Err(e) => tracing::warn!(code = ?e.code, "chiusura per disinstallazione incompleta"),
    }
    // il disinstallatore parte un paio di secondi dopo, quando l'app è già chiusa (altrimenti
    // chiederebbe di chiuderla). Il percorso passa in una variabile d'ambiente, mai dentro il
    // testo del comando: niente `cmd.exe`, che espanderebbe i `%…%` anche tra virgolette.
    let mut cmd = std::process::Command::new(windows_powershell());
    cmd.env(UNINSTALLER_ENV, &uninstaller).args([
        "-NoProfile",
        "-NonInteractive",
        "-WindowStyle",
        "Hidden",
        "-Command",
        UNINSTALL_SCRIPT,
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    if cmd.spawn().is_err() {
        let _ = core.prepare_uninstall(false, None);
        let _ = app.emit("vault-locked", ());
        return Err(CommandError::new(ErrorCode::IoError, "Non è stato possibile avviare il disinstallatore."));
    }
    if let Some(slot) = app.try_state::<LogGuard>() {
        drop(slot.0.lock().unwrap_or_else(|e| e.into_inner()).take());
    }
    app.exit(0);
    Ok(())
}

// ───────── appunti ─────────

/// Copia un recapito negli appunti senza che finisca nella cronologia di Windows.
#[tauri::command]
pub async fn copy_private(window: tauri::WebviewWindow, core: Core<'_>, text: String) -> Res<()> {
    let core = core.inner().clone();
    blocking("copy_private", move || {
        core.keep_alive()?; // ad archivio bloccato non si copia nulla
        if text.chars().count() > 300 {
            return Err(CommandError::invalid("Testo troppo lungo da copiare."));
        }
        #[cfg(windows)]
        let copied = window.hwnd().map_err(|_| ()).and_then(|h| crate::clipboard::copy_private(h.0, &text).map_err(|_| ()));
        #[cfg(not(windows))]
        let copied = { let _ = window; Err(()) };
        copied.map_err(|()| CommandError::new(ErrorCode::IoError, "Copia non riuscita."))
    })
    .await
}

// ───────── siti esterni ─────────

/// "Prosegui" nell'avviso: apre nel browser il link fermato per ultimo, e solo quello.
#[tauri::command]
pub async fn open_external_link(link: State<'_, crate::webview::PendingLink>, url: String) -> Res<()> {
    let url = link.take(&url).ok_or_else(|| CommandError::invalid("Link non più valido: premilo di nuovo."))?;
    blocking("open_external_link", move || {
        if crate::webview::open_in_browser(&url) {
            Ok(())
        } else {
            Err(CommandError::new(ErrorCode::NotFound, "Su questo computer non c'è un programma per aprire il link."))
        }
    })
    .await
}

// ───────── licenze ─────────

/// Errori dell'interfaccia (JavaScript) da registrare nei log. È l'unica eccezione alla regola
/// "nei log solo campi fissi" (vedi `logging`): dal frontend (`src/errorReporting.ts`)
/// arrivano tipo e posizione, e il testo, ripulito, solo degli errori scritti dal motore
/// JavaScript; degli errori dei comandi solo il codice. Qui, in più, si limitano lunghezza,
/// caratteri di controllo e numero di righe per avvio, contro un frontend che va in ciclo.
#[tauri::command]
pub fn log_frontend_error(kind: String, message: String, stack: Option<String>) {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNT: AtomicU32 = AtomicU32::new(0);
    if COUNT.fetch_add(1, Ordering::Relaxed) >= MAX_FRONTEND_ERRORS {
        return;
    }
    let kind = clip_log_text(&kind, 60);
    let message = clip_log_text(&message, 600);
    let stack = stack.map(|s| clip_log_text(&s, 1200));
    tracing::error!(target: "frontend", kind = %kind, message = ?message, stack = ?stack, "errore dell'interfaccia");
}

const MAX_FRONTEND_ERRORS: u32 = 50;

/// Al più `max` caratteri, senza caratteri di controllo tranne l'a capo (righe dello stack),
/// che nel log `?` scrive comunque come `\n`: una riga di log resta una riga.
pub(crate) fn clip_log_text(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control() || *c == '\n').take(max).collect()
}

/// Testo della licenza di MedNagement (`license`) o degli avvisi di terze parti (`notices`),
/// installati come risorse accanto all'eseguibile. Nessun dato dell'archivio: leggibile sempre.
#[tauri::command]
pub async fn read_license(app: AppHandle, which: String) -> Res<String> {
    let name = match which.as_str() {
        "license" => "LICENSE.txt",
        "notices" => "THIRD-PARTY-NOTICES.txt",
        _ => return Err(CommandError::invalid("Documento sconosciuto.")),
    };
    let path = app
        .path()
        .resolve(name, tauri::path::BaseDirectory::Resource)
        .map_err(|_| CommandError::new(ErrorCode::NotFound, "Testo della licenza non trovato."))?;
    blocking("read_license", move || {
        fs::read_to_string(&path).map_err(|_| CommandError::new(ErrorCode::NotFound, "Testo della licenza non trovato."))
    })
    .await
}

// ───────── impostazioni ─────────

/// Leggibili anche ad archivio bloccato (dimensione del testo nella schermata della password).
#[tauri::command]
pub async fn get_preferences(core: Core<'_>) -> Res<Preferences> {
    let core = core.inner().clone();
    blocking("get_preferences", move || Ok(core.get_preferences())).await
}

#[tauri::command]
pub async fn set_preferences(core: Core<'_>, preferences: Preferences) -> Res<Preferences> {
    let core = core.inner().clone();
    blocking("set_preferences", move || core.set_preferences(preferences)).await
}

#[tauri::command]
pub async fn backup_status(core: Core<'_>) -> Res<BackupStatusDto> {
    let core = core.inner().clone();
    blocking("backup_status", move || core.backup_status()).await
}

#[tauri::command]
pub async fn audit_status(core: Core<'_>) -> Res<Option<AuditStatusDto>> {
    let core = core.inner().clone();
    blocking("audit_status", move || core.audit_status()).await
}

#[tauri::command]
pub async fn verify_audit_now(core: Core<'_>) -> Res<AuditStatusDto> {
    let core = core.inner().clone();
    blocking("verify_audit_now", move || core.verify_audit_now()).await
}

#[tauri::command]
pub async fn system_info(core: Core<'_>) -> Res<SystemInfoDto> {
    let core = core.inner().clone();
    blocking("system_info", move || core.system_info()).await
}

/// Verifica completa dell'archivio; avanzamento con l'evento `verify-progress` `{ done, total }`.
#[tauri::command]
pub async fn verify_archive(app: AppHandle, core: Core<'_>) -> Res<IntegrityReportDto> {
    let core = core.inner().clone();
    blocking("verify_archive", move || {
        core.verify_archive(|done, total| {
            let _ = app.emit("verify-progress", ProgressPayload { done: done as usize, total: total as usize });
        })
    })
    .await
}

#[tauri::command]
pub async fn list_quarantine(core: Core<'_>) -> Res<Vec<QuarantinedDto>> {
    let core = core.inner().clone();
    blocking("list_quarantine", move || core.list_quarantine()).await
}

/// Byte da mostrare di un file in quarantena (TIFF e DICOM già convertiti in PNG).
#[tauri::command]
pub async fn open_quarantined(core: Core<'_>, name: String) -> Res<Response> {
    let core = core.inner().clone();
    blocking("open_quarantined", move || {
        let mut bytes = core.open_quarantined(&name)?;
        Ok(Response::new(std::mem::take(&mut *bytes)))
    })
    .await
}

#[tauri::command]
pub async fn restore_quarantined(
    core: Core<'_>,
    name: String,
    patient_id: String,
    filename: String,
    category: String,
) -> Res<String> {
    let core = core.inner().clone();
    blocking("restore_quarantined", move || core.restore_quarantined(&name, &patient_id, &filename, &category)).await
}

/// ZIP dei log diagnostici; restituisce quanti file contiene.
#[tauri::command]
pub async fn export_logs(core: Core<'_>, dest_path: String) -> Res<u32> {
    let core = core.inner().clone();
    blocking("export_logs", move || core.export_logs(Path::new(&dest_path))).await
}

/// Eliminazione definitiva dal cestino, scelta dall'utente; serve la password.
#[tauri::command]
pub async fn purge_trash(
    core: Core<'_>,
    password: Option<String>,
    document_ids: Vec<String>,
    patient_ids: Vec<String>,
) -> Res<PurgeResultDto> {
    let core = core.inner().clone();
    blocking("purge_trash", move || core.purge_trash(password.as_deref(), &document_ids, &patient_ids)).await
}

#[tauri::command]
pub async fn run_maintenance(core: Core<'_>) -> Res<MaintenanceReport> {
    let core = core.inner().clone();
    blocking("run_maintenance", move || core.maintenance()).await
}

// ───────── avvio ─────────

pub fn run() {
    // Cartella dati e lock PRIMA di avviare Tauri: una seconda istanza termina subito, senza
    // finestra. È la stessa cartella di `app_data_dir()` (stesso identificativo, vedi il test
    // in `backup`) e quella che usa `--backup-db`.
    let Some(dir) = default_data_dir() else {
        eprintln!("[dms] cartella dati non determinabile");
        std::process::exit(1);
    };
    if let Err(e) = fs::create_dir_all(&dir) {
        eprintln!("[dms] cartella dati non accessibile: {e}");
        std::process::exit(1);
    }
    // svuotato su `RunEvent::Exit`: `app.run` non ritorna, i suoi locali non vengono rilasciati
    let log_guard = crate::logging::init(&dir);
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "avvio");
    if dir.file_name().is_some_and(|n| n == crate::backup::LEGACY_APP_IDENTIFIER) {
        tracing::warn!("uso la cartella dati col nome precedente (migrazione non completata)");
    }
    let lock = match InstanceLock::acquire_for_app(&dir, INSTANCE_LOCK_WAIT) {
        Ok(Some(l)) => l,
        Ok(None) => {
            tracing::info!("l'applicazione è già aperta: esco");
            return;
        }
        Err(e) => {
            tracing::error!(kind = ?e.kind(), "lock di istanza non accessibile");
            eprintln!("[dms] lock di istanza non accessibile: {e}");
            std::process::exit(1);
        }
    };

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            // tenuto per tutta la vita dell'app: `--backup-db` sa che il DB è in uso
            app.manage(lock);
            app.manage(LogGuard(Mutex::new(log_guard)));
            // prima di aprire: un ripristino interrotto da un blackout lascerebbe l'archivio da parte
            match super::recover_interrupted_restore(&dir) {
                Ok(true) => tracing::warn!("ripristino interrotto annullato: rimesso al suo posto l'archivio di prima"),
                Ok(false) => {}
                Err(e) => {
                    tracing::error!(kind = ?e.kind(), "ripristino interrotto non annullato");
                    return Err(e.into());
                }
            }
            // lo sblocco ci riprova e, se non riesce, lo dice
            if let Err(e) = super::finish_key_switch(&dir) {
                tracing::error!(kind = ?e.kind(), "cambio della chiave principale non completato");
            }
            let core = Arc::new(
                AppCore::new(&dir.join(VAULT_DIR), &dir.join(DB_FILE), IDLE_TIMEOUT)?
                    .with_snapshot_dir(&dir.join(STAGING_DIR))
                    .with_saved_preferences(),
            );
            // l'app riparte: una disinstallazione con "elimina i dati" non è avvenuta
            core.clear_uninstall_marker();
            app.manage(core.clone());

            // Win+L, cambio utente, sospensione: si blocca subito, senza aspettare l'inattività.
            // Con la preferenza "solo allo spegnimento" Win+L e la sospensione non bloccano;
            // la disconnessione della sessione (logoff, Desktop remoto) sì, sempre.
            let watcher = {
                let core = core.clone();
                let handle = app.handle().clone();
                SessionWatcher::start(Box::new(move |trigger| {
                    let optional = !matches!(trigger, crate::session_watcher::Trigger::SessionDisconnected);
                    if optional && !core.locks_on_session_events() {
                        tracing::info!(reason = trigger.as_str(), "blocco non richiesto dalle preferenze");
                        return;
                    }
                    match core.lock() {
                        Ok(true) => {
                            tracing::info!(reason = trigger.as_str(), "archivio bloccato");
                            let _ = handle.emit("vault-locked", ());
                        }
                        Ok(false) => {} // già bloccato (es. Win+L e poi sospensione)
                        Err(e) => {
                            let _ = handle.emit("vault-locked", ());
                            emit_backup_error(&handle, &e);
                        }
                    }
                }))
            };
            app.manage(WatcherSlot(Mutex::new(watcher)));
            crate::webview::open_window(app)?; // dopo `core`: l'interfaccia lo chiede subito

            // Blocco per inattività e snapshot periodico: il thread non tocca l'interfaccia,
            // si limita a chiudere la sessione ed emettere un evento.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let mut ticks: u32 = 0;
                let mut warned = false;
                loop {
                    std::thread::sleep(WATCH_INTERVAL);
                    match core.expire_if_idle() {
                        Ok(true) => {
                            tracing::info!(reason = "inattività", "archivio bloccato");
                            let _ = handle.emit("vault-locked", ());
                        }
                        Ok(false) => {}
                        Err(e) => {
                            let _ = handle.emit("vault-locked", ());
                            emit_backup_error(&handle, &e);
                        }
                    }
                    let warning = core.idle_warning();
                    if warning.is_some() || warned {
                        let _ = handle.emit("idle-warning", warning);
                    }
                    warned = warning.is_some();
                    ticks = ticks.wrapping_add(1);
                    if ticks.is_multiple_of(SNAPSHOT_EVERY_TICKS) {
                        match core.snapshot_db() {
                            Ok(()) => {}
                            Err(e) if e.code == ErrorCode::Locked => {} // nulla da salvare
                            Err(e) => emit_backup_error(&handle, &e),
                        }
                    }
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            status,
            setup_vault,
            unlock,
            lock_vault,
            recover_vault,
            regenerate_recovery_key,
            confirm_recovery_key,
            estimate_key_rotation,
            prepare_key_rotation,
            confirm_key_rotation,
            pause_key_rotation,
            resume_key_rotation,
            key_rotation_status,
            keep_alive,
            change_password,
            search_patients,
            create_patient,
            update_patient,
            get_patient,
            delete_patient,
            restore_patient,
            list_documents,
            delete_document,
            restore_document,
            reassign_document,
            update_document_category,
            list_trash,
            upload_documents,
            phone_start,
            phone_patient,
            phone_stop,
            phone_status,
            open_document,
            export_patient_zip,
            list_patients,
            list_notes,
            add_note,
            update_note,
            delete_note,
            list_recalls,
            list_appointments,
            add_appointment,
            update_appointment,
            set_appointment_status,
            delete_appointment,
            get_stats,
            problem_report,
            open_problem_email,
            save_anamnesis,
            export_archive_zip,
            uninstall_app,
            backup_config,
            configure_backup,
            run_backup_now,
            disable_backup,
            verify_backup,
            restore_backup,
            set_tooth,
            set_document_teeth,
            set_document_rotation,
            record_document_print,
            set_privacy,
            get_print_templates,
            set_print_templates,
            get_trash_settings,
            set_trash_settings,
            export_document,
            export_audit_csv,
            preview_import,
            import_directory,
            run_maintenance,
            purge_trash,
            get_preferences,
            set_preferences,
            backup_status,
            audit_status,
            verify_audit_now,
            system_info,
            verify_archive,
            list_quarantine,
            open_quarantined,
            restore_quarantined,
            export_logs,
            check_update,
            read_license,
            log_frontend_error,
            install_update,
            copy_private,
            open_external_link,
        ])
        .build(tauri::generate_context!())
        .expect("errore durante l'avvio dell'applicazione");

    app.run(|handle, event| {
        // Chiusura pulita: chiavi azzerate, operazioni pesanti attese, checkpoint e snapshot
        // scritti. Si fa su `ExitRequested`, che arriva PRIMA che il loop termini; il
        // gestore è sincrono, quindi l'uscita aspetta la fine del salvataggio. `Exit` resta
        // come rete di sicurezza (es. uscita senza richiesta): se la sessione è già chiusa
        // `shutdown` non fa nulla.
        let phase = match event {
            RunEvent::ExitRequested { .. } => "ExitRequested",
            RunEvent::Exit => "Exit",
            _ => return,
        };
        if let RunEvent::Exit = event
            && let Some(slot) = handle.try_state::<WatcherSlot>()
            && let Some(w) = slot.0.lock().unwrap_or_else(|e| e.into_inner()).take()
        {
            w.stop();
        }
        if let Some(core) = handle.try_state::<Arc<AppCore>>() {
            let started = std::time::Instant::now();
            let r = core.shutdown(SHUTDOWN_WAIT);
            let duration_ms = started.elapsed().as_millis() as u64;
            match &r {
                Ok(()) => tracing::info!(phase, duration_ms, "chiusura"),
                Err(e) => tracing::warn!(phase, code = ?e.code, duration_ms, "chiusura incompleta"),
            }
        }
        if let RunEvent::Exit = event {
            // ultimo passo: svuota su disco le righe ancora nel buffer
            if let Some(slot) = handle.try_state::<LogGuard>() {
                drop(slot.0.lock().unwrap_or_else(|e| e.into_inner()).take());
            }
        }
    });
}
#[cfg(all(test, windows))]
mod tests {
    /// Il disinstallatore parte da qui: un percorso sbagliato lo rende inutilizzabile.
    #[test]
    fn powershell_di_windows_esiste() {
        assert!(super::windows_powershell().is_file(), "{:?}", super::windows_powershell());
        assert!(crate::system32("schtasks.exe").is_file(), "schtasks.exe non trovato");
    }
}
