use super::*;
#[allow(unused_imports)]
use crate::db::PatientFields;
use crate::commands::AppCore;
use crate::crypto::KdfParams;

const PW: &str = "correct horse battery";

fn tmpdir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("gestionale-bk-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&d).unwrap();
    d
}

/// AppCore con la stessa struttura di cartelle dell'app vera.
fn app_core(data: &Path) -> AppCore {
    AppCore::new(&data.join(VAULT_DIR), &data.join(DB_FILE), Duration::from_secs(600))
        .unwrap()
        .with_kdf_params(KdfParams { m_kib: 8, t: 2, p: 1 })
        .with_snapshot_dir(&data.join(STAGING_DIR))
}

/// Archivio con un paziente, sessione chiusa (come dopo la chiusura dell'app).
fn archive_closed(data: &Path) {
    let c = app_core(data);
    c.setup_vault(PW).unwrap();
    c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    c.lock().unwrap();
}

/// Ripristino come da procedura: vault/ dal backup, DB e checkpoint dallo staging.
fn restore_and_check(data: &Path, staging: &Path, expect_patients: usize) {
    let r = tmpdir();
    fs::create_dir_all(r.join(VAULT_DIR)).unwrap();
    for e in fs::read_dir(data.join(VAULT_DIR)).unwrap() {
        let e = e.unwrap();
        if e.file_type().unwrap().is_file() && e.file_name() != CHECKPOINT_FILE {
            fs::copy(e.path(), r.join(VAULT_DIR).join(e.file_name())).unwrap();
        }
    }
    fs::copy(staging.join(DB_FILE), r.join(DB_FILE)).unwrap();
    fs::copy(staging.join(CHECKPOINT_FILE), r.join(VAULT_DIR).join(CHECKPOINT_FILE)).unwrap();
    let c = app_core(&r);
    let info = c.unlock(PW).unwrap();
    assert!(info.audit_ok, "{:?}", info.audit_message);
    assert_eq!(c.search_patients("ross", 10).unwrap().len() + c.search_patients("verd", 10).unwrap().len(), expect_patients);
    c.lock().unwrap();
    drop(c);
    fs::remove_dir_all(r).ok();
}

#[test]
fn app_chiusa_copia_db_e_checkpoint_attuali() {
    let data = tmpdir();
    archive_closed(&data);
    let staging = tmpdir().join("staging");
    let o = backup_db(&data, &staging).unwrap();
    assert_eq!(o.source, BackupSource::LiveDatabase);
    assert_eq!(fs::read(staging.join(DB_FILE)).unwrap(), fs::read(data.join(DB_FILE)).unwrap());
    assert_eq!(
        fs::read(staging.join(CHECKPOINT_FILE)).unwrap(),
        fs::read(data.join(VAULT_DIR).join(CHECKPOINT_FILE)).unwrap()
    );
    assert!(fs::read_dir(&staging).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().ends_with(".tmp")));
    restore_and_check(&data, &staging, 1);
    // il lock è stato rilasciato: l'app può ripartire
    assert!(InstanceLock::try_acquire(&data).unwrap().is_some());
    fs::remove_dir_all(data).ok();
    fs::remove_dir_all(staging.parent().unwrap()).ok();
}

#[test]
fn app_aperta_copia_lo_snapshot_dell_app() {
    let data = tmpdir();
    let staging = tmpdir().join("staging");
    let _app = InstanceLock::try_acquire(&data).unwrap().expect("lock libero");
    let c = app_core(&data);
    c.setup_vault(PW).unwrap();
    // nessuno snapshot ancora: il backup lo dice e non copia nulla
    let e = backup_db(&data, &staging).unwrap_err();
    assert!(e.contains("nessuno snapshot"), "{e}");
    assert!(!staging.join(DB_FILE).exists());

    c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    c.snapshot_db().unwrap(); // snapshot periodico
    c.create_patient(&PatientFields::new("Luigi", "Verdi", "1970-01-01", None)).unwrap(); // dopo lo snapshot
    let o = backup_db(&data, &staging).unwrap();
    assert_eq!(o.source, BackupSource::AppSnapshot);
    assert!(o.snapshot_age.is_some());
    assert_eq!(fs::read(staging.join(DB_FILE)).unwrap(), fs::read(data.join(STAGING_DIR).join(DB_FILE)).unwrap());
    // lo snapshot non contiene ancora Verdi, ma è coerente con il suo checkpoint
    restore_and_check(&data, &staging, 1);

    // staging coincidente con quello dell'app: niente da copiare
    let o = backup_db(&data, &data.join(STAGING_DIR)).unwrap();
    assert_eq!(o.source, BackupSource::AppSnapshot);
    c.lock().unwrap();
    drop(c);
    fs::remove_dir_all(data).ok();
    fs::remove_dir_all(staging.parent().unwrap()).ok();
}

#[test]
fn una_sola_istanza_alla_volta() {
    let data = tmpdir();
    let first = InstanceLock::try_acquire(&data).unwrap();
    assert!(first.is_some());
    assert!(InstanceLock::try_acquire(&data).unwrap().is_none());
    assert!(InstanceLock::acquire_waiting(&data, Duration::from_millis(300)).unwrap().is_none());
    drop(first);
    assert!(InstanceLock::acquire_waiting(&data, Duration::from_millis(300)).unwrap().is_some());
    fs::remove_dir_all(data).ok();
}

#[test]
fn rifiuta_wal_pendente_e_staging_pericolosi() {
    let data = tmpdir();
    archive_closed(&data);
    let staging = tmpdir().join("staging");

    let mut wal = data.join(DB_FILE).into_os_string();
    wal.push("-wal");
    fs::write(&wal, b"pagine non ancora nel database").unwrap();
    // chiusa male: si copia l'ultimo snapshot dell'app (mai il -wal), con un avviso
    let snapshot = data.join(STAGING_DIR).join(DB_FILE);
    assert!(snapshot.is_file(), "la chiusura della sessione scrive lo snapshot");
    let o = backup_db(&data, &staging).unwrap();
    assert_eq!(o.source, BackupSource::SnapshotAfterUncleanShutdown);
    assert!(o.needs_attention());
    assert!(o.describe().starts_with("ATTENZIONE"), "{}", o.describe());
    assert_eq!(fs::read(staging.join(DB_FILE)).unwrap(), fs::read(&snapshot).unwrap());
    assert!(fs::read_dir(&staging).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().ends_with("-wal")));
    restore_and_check(&data, &staging, 1);
    // e senza snapshot: errore, nessuna copia
    fs::remove_dir_all(data.join(STAGING_DIR)).unwrap();
    let staging2 = tmpdir().join("staging");
    assert!(backup_db(&data, &staging2).unwrap_err().contains("WAL"));
    assert!(!staging2.join(DB_FILE).exists());
    fs::write(&wal, b"").unwrap(); // WAL vuoto: va bene
    assert!(backup_db(&data, &staging).is_ok());

    let before = fs::read(data.join(DB_FILE)).unwrap();
    assert!(backup_db(&data, &data).is_err());
    assert!(backup_db(&data, &data.join(VAULT_DIR).join("dentro")).is_err());
    assert_eq!(fs::read(data.join(DB_FILE)).unwrap(), before, "il DB non deve essere toccato");

    let empty = tmpdir();
    assert!(backup_db(&empty, &staging).unwrap_err().contains("non trovato"));
    fs::remove_dir_all(data).ok();
    fs::remove_dir_all(empty).ok();
    fs::remove_dir_all(staging.parent().unwrap()).ok();
}

#[test]
fn riga_di_comando() {
    let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(cli_main(&args(&["app.exe"])), None); // nessun comando: si avvia l'app
    assert_eq!(cli_main(&args(&["app.exe", "--backup-db"])), Some(exit::USAGE));
    assert_eq!(cli_main(&args(&["app.exe", "--backup-db", "--data-dir", "x"])), Some(exit::USAGE));

    let data = tmpdir();
    archive_closed(&data);
    let staging = tmpdir().join("staging");
    let (st, dd) = (staging.to_string_lossy().into_owned(), data.to_string_lossy().into_owned());
    assert_eq!(cli_main(&args(&["app.exe", "--backup-db", &st, "--data-dir", &dd])), Some(exit::OK));
    let log = fs::read_to_string(staging.join(LOG_FILE)).unwrap();
    assert!(log.contains(" OK ") && log.contains("app chiusa"), "{log}");
    // l'esito resta anche nella cartella dati, dove lo legge l'app
    let last = LastBackup::read(&data).expect("esito registrato");
    assert!(last.ok && last.message.starts_with("OK ") && last.at_ms > 0);

    let empty = tmpdir();
    let ed = empty.to_string_lossy().into_owned();
    assert_eq!(cli_main(&args(&["app.exe", "--backup-db", &st, "--data-dir", &ed])), Some(exit::FAILED));
    assert!(fs::read_to_string(staging.join(LOG_FILE)).unwrap().contains("ERRORE"));
    let last = LastBackup::read(&empty).expect("anche il fallimento si registra");
    assert!(!last.ok && last.message.starts_with("ERRORE"));
    fs::remove_dir_all(data).ok();
    fs::remove_dir_all(empty).ok();
    fs::remove_dir_all(staging.parent().unwrap()).ok();
}

#[test]
fn identificativo_coincide_con_tauri_conf() {
    let conf: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tauri.conf.json")).unwrap()).unwrap();
    assert_eq!(conf["identifier"].as_str(), Some(APP_IDENTIFIER));
    assert!(default_data_dir().unwrap().ends_with(APP_IDENTIFIER));
}

#[test]
fn migra_la_cartella_dati_precedente() {
    let base = tmpdir();
    let legacy = base.join(LEGACY_APP_IDENTIFIER);
    fs::create_dir_all(&legacy).unwrap();
    fs::write(legacy.join("gestionale.db"), b"dati esistenti").unwrap();

    let current = migrate_legacy_data_dir(&base);

    assert_eq!(current, base.join(APP_IDENTIFIER));
    assert!(current.join("gestionale.db").is_file());
    assert!(!legacy.exists());
    fs::remove_dir_all(base).ok();
}

/// Cartella dati con un archivio (basta `vault/vault.meta` per riconoscerlo).
fn fake_archive(dir: &Path) {
    fs::create_dir_all(dir.join(VAULT_DIR)).unwrap();
    fs::write(dir.join(VAULT_DIR).join("vault.meta"), b"meta").unwrap();
}

#[test]
fn senza_cartella_precedente_si_usa_quella_nuova() {
    let base = tmpdir();
    assert_eq!(migrate_legacy_data_dir(&base), base.join(APP_IDENTIFIER));
    fs::remove_dir_all(base).ok();
}

#[test]
fn nuova_cartella_vuota_non_nasconde_l_archivio_precedente() {
    // un avvio dopo una rinomina fallita ha creato la cartella nuova (lock, vault/ vuoto)
    let base = tmpdir();
    let legacy = base.join(LEGACY_APP_IDENTIFIER);
    let current = base.join(APP_IDENTIFIER);
    fake_archive(&legacy);
    fs::create_dir_all(current.join(VAULT_DIR).join("tmp")).unwrap();
    fs::write(current.join(LOCK_FILE), b"").unwrap();
    assert_eq!(migrate_legacy_data_dir(&base), legacy);

    // se invece l'archivio è in quella nuova, si usa quella (la vecchia è un resto)
    fake_archive(&current);
    assert_eq!(migrate_legacy_data_dir(&base), current);
    fs::remove_dir_all(base).ok();
}

/// Su Windows una cartella con un file aperto non si può rinominare: si resta sulla vecchia
/// e si riprova al prossimo avvio, che stavolta riesce.
#[cfg(windows)]
#[test]
fn rinomina_fallita_usa_la_cartella_precedente_e_riprova() {
    let base = tmpdir();
    let legacy = base.join(LEGACY_APP_IDENTIFIER);
    fake_archive(&legacy);
    {
        let _aperto = File::open(legacy.join(VAULT_DIR).join("vault.meta")).unwrap();
        assert_eq!(migrate_legacy_data_dir(&base), legacy);
        assert!(!base.join(APP_IDENTIFIER).exists());
    }
    // file chiuso: al "riavvio" la migrazione riesce
    let current = migrate_legacy_data_dir(&base);
    assert_eq!(current, base.join(APP_IDENTIFIER));
    assert!(has_archive(&current) && !legacy.exists());
    fs::remove_dir_all(base).ok();
}

#[test]
fn data_utc_leggibile() {
    assert_eq!(humantime_utc(SystemTime::UNIX_EPOCH), "1970-01-01T00:00:00Z");
    assert_eq!(humantime_utc(SystemTime::UNIX_EPOCH + Duration::from_secs(951_868_799)), "2000-02-29T23:59:59Z");
    assert_eq!(humantime_utc(SystemTime::UNIX_EPOCH + Duration::from_secs(1_795_813_507)), "2026-11-27T21:05:07Z");
}

#[test]
fn l_app_aspetta_solo_il_backup_non_un_altra_istanza() {
    let data = tmpdir();
    let other = InstanceLock::try_acquire(&data).unwrap().unwrap();
    // altra istanza dell'app: risposta immediata
    let t = Instant::now();
    assert!(InstanceLock::acquire_for_app(&data, Duration::from_secs(5)).unwrap().is_none());
    assert!(t.elapsed() < Duration::from_secs(1));

    // backup in corso: l'app aspetta che finisca
    fs::write(data.join(BACKUP_MARKER), b"").unwrap();
    std::thread::scope(|s| {
        s.spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            drop(other);
        });
        let t = Instant::now();
        assert!(InstanceLock::acquire_for_app(&data, Duration::from_secs(5)).unwrap().is_some());
        assert!(t.elapsed() >= Duration::from_millis(300));
    });
    fs::remove_dir_all(data).ok();
}

#[test]
fn il_segnale_di_backup_sparisce_anche_in_caso_di_errore() {
    let data = tmpdir();
    archive_closed(&data);
    let staging = tmpdir().join("staging");
    let mut wal = data.join(DB_FILE).into_os_string();
    wal.push("-wal");
    fs::write(&wal, b"x").unwrap();
    fs::remove_dir_all(data.join(STAGING_DIR)).unwrap(); // niente snapshot: il backup fallisce
    assert!(backup_db(&data, &staging).is_err());
    assert!(!data.join(BACKUP_MARKER).exists());
    fs::write(&wal, b"").unwrap();
    backup_db(&data, &staging).unwrap();
    assert!(!data.join(BACKUP_MARKER).exists());
    fs::remove_dir_all(data).ok();
    fs::remove_dir_all(staging.parent().unwrap()).ok();
}


// ── backup completo e ripristino ──

/// Archivio con un paziente e un documento, sessione chiusa. Restituisce l'id del paziente.
fn archive_with_document(data: &Path, bytes: &[u8]) -> String {
    let c = app_core(data);
    c.setup_vault(PW).unwrap();
    c.confirm_recovery_key().unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let src = tmpdir();
    let f = src.join("panoramica.jpg");
    fs::write(&f, bytes).unwrap();
    let item = crate::commands::UploadItem { path: f.to_string_lossy().into_owned(), category: "Panoramica".into() };
    let rep = c.upload_documents(&pid, &[item], |_, _| {}).unwrap();
    assert_eq!(rep.uploaded.len(), 1);
    c.lock().unwrap();
    fs::remove_dir_all(src).ok();
    pid
}

#[test]
fn backup_completo_incrementale_con_storico() {
    let data = tmpdir();
    let bytes: Vec<u8> = (0..20_000u32).map(|i| (i * 7 % 251) as u8).collect();
    archive_with_document(&data, &bytes);
    let disk = tmpdir();

    let o = backup_full(&data, &disk).unwrap();
    assert_eq!((o.total_files, o.new_files, o.db.source), (1, 1, BackupSource::LiveDatabase));
    let b = disk.join(BACKUP_FOLDER);
    for f in [DB_FILE, "LEGGIMI.txt", "vault/vault.meta", "vault/vault.recovery", "vault/audit.checkpoint"] {
        assert!(b.join(f).is_file(), "manca {f}");
    }
    let enc: Vec<_> = fs::read_dir(b.join(VAULT_DIR)).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".enc")).collect();
    assert_eq!(enc.len(), 1);
    assert!(!fs::read(enc[0].path()).unwrap().windows(4).any(|w| w == &bytes[100..104]), "documento cifrato");
    let today = &humantime_utc(SystemTime::now())[..10];
    assert!(b.join(HISTORY_DIR).join(today).join(DB_FILE).is_file());
    assert!(o.summary(5).starts_with("OK backup completo: 1 documenti (1 nuovi)"));

    // la seconda volta i documenti già copiati non si ricopiano
    let o2 = backup_full(&data, &disk).unwrap();
    assert_eq!((o2.total_files, o2.new_files), (1, 0));

    // storico: restano le ultime HISTORY_KEEP copie giornaliere
    for d in 1..=9 {
        fs::create_dir_all(b.join(HISTORY_DIR).join(format!("2020-01-0{d}"))).unwrap();
    }
    fs::create_dir_all(b.join(HISTORY_DIR).join("non-una-data")).unwrap();
    backup_full(&data, &disk).unwrap();
    let mut days: Vec<String> = fs::read_dir(b.join(HISTORY_DIR)).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    days.sort();
    assert_eq!(days.len(), HISTORY_KEEP + 1, "{days:?}");
    assert!(days.contains(&"non-una-data".to_string()) && days.contains(&today.to_string()));
    assert!(!days.contains(&"2020-01-01".to_string()));

    // disco scollegato, cartella dentro quella dei dati
    assert!(backup_full(&data, &disk.join("non-collegato")).unwrap_err().contains("collegato"));
    assert!(backup_full(&data, &data.join("logs")).is_err());
    fs::create_dir_all(data.join("sotto")).unwrap();
    assert!(backup_full(&data, &data.join("sotto")).unwrap_err().contains("dentro la cartella dei dati"));
    // a riga di comando, come dall'attività pianificata: esito nella cartella dei dati
    let args: Vec<String> = ["app", "--backup", &disk.to_string_lossy(), "--data-dir", &data.to_string_lossy()].iter().map(|s| s.to_string()).collect();
    assert_eq!(cli_main(&args), Some(exit::OK));
    assert!(LastBackup::read(&data).unwrap().ok);
    let bad: Vec<String> = ["app", "--backup", &disk.join("no").to_string_lossy(), "--data-dir", &data.to_string_lossy()].iter().map(|s| s.to_string()).collect();
    assert_eq!(cli_main(&bad), Some(exit::FAILED));
    assert!(!LastBackup::read(&data).unwrap().ok);
    fs::remove_dir_all(data).ok();
    fs::remove_dir_all(disk).ok();
}

#[test]
fn backup_dalle_impostazioni_con_app_aperta() {
    let data = tmpdir();
    archive_with_document(&data, b"contenuto qualsiasi del documento");
    let disk = tmpdir();
    let c = app_core(&data);
    let _app = InstanceLock::try_acquire(&data).unwrap().unwrap(); // come l'app vera
    c.unlock(PW).unwrap();
    assert!(c.run_backup_now().is_err(), "non configurato");
    let cfg = format!(r#"{{"folder": {}, "time": "20:00"}}"#, serde_json::to_string(&disk.to_string_lossy()).unwrap());
    fs::write(data.join(crate::commands::BACKUP_CONFIG_FILE), cfg).unwrap();
    c.create_patient(&PatientFields::new("Anna", "Bianchi", "1975-01-02", None)).unwrap();
    let last = c.run_backup_now().unwrap();
    assert!(last.ok, "{}", last.message);
    assert!(last.message.contains("app aperta"));
    let conf = c.backup_config().unwrap();
    assert_eq!((conf.time.as_str(), conf.folder_available), ("20:00", true));
    c.lock().unwrap();
    drop(_app);

    // la copia contiene anche il paziente aggiunto prima di "Esegui adesso"
    let fresh = tmpdir();
    let r = app_core(&fresh);
    let rep = r.restore_backup(&disk, PW).unwrap();
    assert_eq!((rep.patients, rep.documents, rep.missing_files, rep.audit_ok, rep.set_aside.clone()), (2, 1, 0, true, None));
    for d in [data, disk, fresh] {
        fs::remove_dir_all(d).ok();
    }
}

#[test]
fn ripristino_da_backup_e_da_zip() {
    let data = tmpdir();
    let bytes = b"radiografia di prova, contenuto noto".to_vec();
    let pid = archive_with_document(&data, &bytes);
    let disk = tmpdir();
    backup_full(&data, &disk).unwrap();

    // computer nuovo: nessun archivio, si ripristina dalla cartella del backup
    let fresh = tmpdir();
    let c = app_core(&fresh);
    assert!(!c.status().initialized);
    assert_eq!(code_of(c.restore_backup(&disk, "password sbagliata")), crate::commands::ErrorCode::WrongPassword);
    assert!(!fresh.join(DB_FILE).exists(), "password errata: nulla toccato");
    let rep = c.restore_backup(&disk.join(BACKUP_FOLDER), PW).unwrap();
    assert_eq!((rep.patients, rep.documents, rep.missing_files, rep.audit_ok), (1, 1, 0, true));
    assert_eq!(rep.set_aside, None);
    assert!(!fresh.join("ripristino-in-corso").exists());
    assert!(c.status().initialized);
    assert!(c.unlock(PW).unwrap().audit_ok);
    let doc = &c.list_documents(&pid, None).unwrap()[0];
    assert_eq!(&c.open_document(&doc.id).unwrap().1[..], &bytes[..]);
    // archivio aperto: niente ripristino
    assert_eq!(code_of(c.restore_backup(&disk, PW)), crate::commands::ErrorCode::InvalidState);

    // ZIP completo (Impostazioni / disinstallazione): prima la sola verifica
    let out = tmpdir();
    let zip = out.join("archivio.zip");
    c.create_patient(&PatientFields::new("Anna", "Bianchi", "1975-01-02", None)).unwrap();
    c.export_archive_zip(PW, &zip).unwrap();
    let v = c.verify_backup(&zip, PW).unwrap();
    assert_eq!((v.patients, v.documents, v.audit_ok), (2, 1, true));
    assert_eq!(c.list_patients("name", 10, 0).unwrap().total, 2, "la verifica non tocca l'archivio in uso");
    c.lock().unwrap();

    // ripristino sopra un archivio esistente: quello attuale va da parte, intero
    let rep = c.restore_backup(&disk, PW).unwrap();
    assert_eq!(rep.patients, 1, "torna la copia con un solo paziente");
    let aside = fresh.join(rep.set_aside.clone().expect("archivio messo da parte"));
    assert!(aside.join(DB_FILE).is_file() && aside.join(VAULT_DIR).join("vault.meta").is_file());
    c.unlock(PW).unwrap();
    assert_eq!(c.list_patients("name", 10, 0).unwrap().total, 1);
    c.lock().unwrap();

    // copie non valide
    let empty = tmpdir();
    assert_eq!(code_of(c.verify_backup(&empty, PW)), crate::commands::ErrorCode::InvalidInput);
    assert_eq!(code_of(c.verify_backup(&fresh, PW)), crate::commands::ErrorCode::InvalidInput, "la cartella in uso non è una copia");
    fs::write(out.join("finto.zip"), b"non sono uno zip").unwrap();
    assert_eq!(code_of(c.verify_backup(&out.join("finto.zip"), PW)), crate::commands::ErrorCode::InvalidInput);
    for d in [data, disk, fresh, out, empty] {
        fs::remove_dir_all(d).ok();
    }
}

/// Blackout durante il ripristino: a ogni passo l'avvio rimette tutto com'era, o lascia la copia
/// se era già tutta al suo posto.
#[test]
fn ripristino_interrotto_a_ogni_passo() {
    use crate::commands::recover_interrupted_restore;
    const WORK: &str = "ripristino-in-corso";
    let put = |p: PathBuf, s: &str| {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, s).unwrap();
    };
    let names = [DB_FILE, VAULT_DIR, TEMPLATES_FILE];
    for steps in 0..=6 {
        let data = tmpdir();
        let (work, aside) = (data.join(WORK), data.join("archivio-sostituito-x"));
        for (root, who) in [(&data, "prima"), (&work, "copia")] {
            put(root.join(DB_FILE), who);
            put(root.join(VAULT_DIR).join("vault.meta"), who);
            put(root.join(TEMPLATES_FILE), who);
        }
        let journal = data.join("ripristino-in-corso.json");
        fs::write(&journal, format!(r#"{{"aside":"archivio-sostituito-x","install":["{DB_FILE}","{VAULT_DIR}","{TEMPLATES_FILE}"]}}"#)).unwrap();
        fs::create_dir_all(&aside).unwrap();
        for (i, n) in names.iter().chain(&names).take(steps).enumerate() {
            let (from, to) = if i < 3 { (&data, &aside) } else { (&work, &data) };
            fs::rename(from.join(n), to.join(n)).unwrap();
        }
        assert_eq!(recover_interrupted_restore(&data).unwrap(), steps < 6, "passo {steps}");
        let expected = if steps < 6 { "prima" } else { "copia" };
        for p in [data.join(DB_FILE), data.join(VAULT_DIR).join("vault.meta"), data.join(TEMPLATES_FILE)] {
            assert_eq!(fs::read_to_string(p).unwrap(), expected, "passo {steps}");
        }
        assert!(!journal.exists() && !work.exists());
        assert_eq!(aside.exists(), steps == 6, "quello di prima resta da parte solo a ripristino finito");
        assert!(!recover_interrupted_restore(&data).unwrap());
        fs::remove_dir_all(data).ok();
    }
}

#[test]
fn modelli_di_stampa_nel_backup_nello_zip_e_nel_ripristino() {
    let data = tmpdir();
    archive_with_document(&data, b"documento");
    let mine = r#"{"consent":"Il mio consenso","privacy":null}"#;
    fs::write(data.join(TEMPLATES_FILE), mine).unwrap();
    let disk = tmpdir();
    backup_full(&data, &disk).unwrap();
    let copy = disk.join(BACKUP_FOLDER).join(TEMPLATES_FILE);
    assert_eq!(fs::read_to_string(&copy).unwrap(), mine);

    let c = app_core(&data);
    c.unlock(PW).unwrap();
    let zip = disk.join("archivio.zip");
    c.export_archive_zip(PW, &zip).unwrap();
    c.lock().unwrap();

    let fresh = tmpdir();
    for source in [&disk, &zip] {
        fs::write(fresh.join(TEMPLATES_FILE), "{}").unwrap();
        app_core(&fresh).restore_backup(source, PW).unwrap();
        assert_eq!(fs::read_to_string(fresh.join(TEMPLATES_FILE)).unwrap(), mine);
    }
    // copia con modelli illeggibili: restano quelli del computer
    fs::write(&copy, "rovinato").unwrap();
    app_core(&fresh).restore_backup(&disk, PW).unwrap();
    assert_eq!(fs::read_to_string(fresh.join(TEMPLATES_FILE)).unwrap(), mine);
    // tornati ai modelli di serie: la copia non tiene quelli vecchi
    fs::remove_file(data.join(TEMPLATES_FILE)).unwrap();
    backup_full(&data, &disk).unwrap();
    assert!(!copy.exists());
    for d in [data, disk, fresh] {
        fs::remove_dir_all(d).ok();
    }
}

fn code_of<T: std::fmt::Debug>(r: Result<T, crate::commands::CommandError>) -> crate::commands::ErrorCode {
    r.unwrap_err().code
}


#[test]
fn backup_attivato_da_solo_con_cartella_e_ora_predefinite() {
    let data = tmpdir();
    archive_with_document(&data, b"documento qualsiasi");
    let c = app_core(&data);
    let exe = PathBuf::from(r"C:\Programmi\MedNagement\mednagement.exe");
    let _app = InstanceLock::try_acquire(&data).unwrap().unwrap(); // come l'app vera, aperta
    c.unlock(PW).unwrap();
    // mai configurato: si mostra disattivato, con la cartella che si userebbe
    let before = c.backup_config().unwrap();
    assert!(!before.enabled);
    assert_eq!(before.time, "19:00");
    assert_eq!(before.folder, before.default_folder);

    // all'apertura: attivato con la cartella dell'utente e le 19:00
    assert!(c.ensure_backup_configured(&exe).unwrap(), "configurato adesso");
    let cfg = c.backup_config().unwrap();
    assert!(cfg.enabled && cfg.task_active);
    assert_eq!(cfg.folder, crate::commands::default_backup_folder().map(|f| f.to_string_lossy().into_owned()));
    let xml = crate::scheduled_task::imp::TASK.with(|t| t.borrow().clone()).unwrap();
    assert!(xml.contains("T19:00:00") && xml.contains("--backup"));
    // già attivo: niente da fare; attività sparita: si ricrea
    assert!(!c.ensure_backup_configured(&exe).unwrap());
    crate::scheduled_task::delete().unwrap();
    assert!(!c.ensure_backup_configured(&exe).unwrap());
    assert!(crate::scheduled_task::exists(), "attività ricreata");

    // cartella e ora scelte dall'utente, poi "Disattiva": l'app non lo riattiva da sola
    let disk = tmpdir();
    let last = c.configure_backup(&disk.to_string_lossy(), "18:30", &exe).unwrap();
    assert!(last.ok, "{}", last.message);
    assert!(disk.join(BACKUP_FOLDER).join(DB_FILE).is_file());
    assert_eq!(c.backup_config().unwrap().time, "18:30");
    c.disable_backup().unwrap();
    assert!(!crate::scheduled_task::exists());
    let off = c.backup_config().unwrap();
    assert!(!off.enabled && off.folder.as_deref() == Some(disk.to_string_lossy().as_ref()), "{off:?}");
    assert!(!c.ensure_backup_configured(&exe).unwrap());
    assert!(!crate::scheduled_task::exists(), "disattivato resta disattivato");
    assert!(c.run_backup_now().is_err());
    // ora non valida, cartella inesistente o dentro i dati
    assert!(c.configure_backup(&disk.to_string_lossy(), "25:00", &exe).is_err());
    assert!(c.configure_backup(&disk.join("manca").to_string_lossy(), "19:00", &exe).is_err());
    assert!(c.configure_backup(&data.join(VAULT_DIR).to_string_lossy(), "19:00", &exe).is_err());
    c.lock().unwrap();
    fs::remove_dir_all(data).ok();
    fs::remove_dir_all(disk).ok();
}

#[test]
fn la_copia_di_un_altro_archivio_non_si_sovrascrive() {
    let data = tmpdir();
    archive_with_document(&data, b"documento del primo archivio");
    let disk = tmpdir();
    backup_full(&data, &disk).unwrap();
    let b = disk.join(BACKUP_FOLDER);
    let id = read_archive_id(&data.join(VAULT_DIR)).expect("scritto allo sblocco");
    assert_eq!(read_archive_id(&b.join(VAULT_DIR)), Some(id.clone()), "copiato nel backup");

    // stesso archivio con un'altra password: stesso identificativo, il backup continua
    const PW2: &str = "un'altra password lunga";
    let c = app_core(&data);
    c.unlock(PW).unwrap();
    c.change_password(PW, PW2).unwrap();
    c.lock().unwrap();
    drop(c);
    assert_eq!(read_archive_id(&data.join(VAULT_DIR)), Some(id.clone()));
    backup_full(&data, &disk).unwrap();

    // archivio creato da capo (dopo un guasto o una reinstallazione): la copia resta com'è
    let fresh = tmpdir();
    archive_closed(&fresh);
    assert_ne!(read_archive_id(&fresh.join(VAULT_DIR)), Some(id.clone()));
    let (meta, db) = (fs::read(b.join(VAULT_DIR).join("vault.meta")).unwrap(), fs::read(b.join(DB_FILE)).unwrap());
    let err = backup_full(&fresh, &disk).unwrap_err();
    assert!(err.contains("ALTRO archivio"), "{err}");
    assert_eq!(fs::read(b.join(VAULT_DIR).join("vault.meta")).unwrap(), meta);
    assert_eq!(fs::read(b.join(DB_FILE)).unwrap(), db);

    // ripristinata la copia, l'identificativo è di nuovo quello del primo archivio
    let r = app_core(&fresh);
    r.restore_backup(&disk, PW2).unwrap();
    r.unlock(PW2).unwrap();
    r.lock().unwrap();
    assert_eq!(read_archive_id(&fresh.join(VAULT_DIR)), Some(id));
    backup_full(&fresh, &disk).unwrap();
    for d in [data, disk, fresh] {
        fs::remove_dir_all(d).ok();
    }
}

#[test]
fn i_documenti_eliminati_lasciano_il_backup_con_lo_storico() {
    let data = tmpdir();
    let pid = archive_with_document(&data, b"radiografia da eliminare");
    let disk = tmpdir();
    backup_full(&data, &disk).unwrap();
    let c = app_core(&data);
    c.unlock(PW).unwrap();
    let id = c.list_documents(&pid, None).unwrap()[0].id.clone();
    c.delete_document(&id).unwrap();
    c.purge_trash(Some(PW), std::slice::from_ref(&id), &[]).unwrap();
    c.lock().unwrap();
    drop(c);

    let b = disk.join(BACKUP_FOLDER);
    fs::write(b.join(VAULT_DIR).join("copia-interrotta.tmp"), b"x").unwrap();
    let o = backup_full(&data, &disk).unwrap();
    assert_eq!((o.total_files, o.new_files, o.removed_files), (0, 0, 1));
    assert!(o.summary(1).contains("(0 nuovi, 1 tolti)"), "{}", o.summary(1));
    let name = format!("{id}.enc");
    let today = &humantime_utc(SystemTime::now())[..10];
    assert!(!b.join(VAULT_DIR).join(&name).exists());
    assert!(b.join(HISTORY_DIR).join(today).join(REMOVED_DIR).join(&name).is_file(), "nello storico di oggi");
    assert!(!b.join(VAULT_DIR).join("copia-interrotta.tmp").exists());
    // il giro dopo non c'è più nulla da togliere
    assert_eq!(backup_full(&data, &disk).unwrap().removed_files, 0);
    fs::remove_dir_all(data).ok();
    fs::remove_dir_all(disk).ok();
}

/// `(nome, percorso)` dell'unico `.enc` in `dir`.
fn only_enc(dir: &Path) -> (String, PathBuf) {
    let v: Vec<_> = fs::read_dir(dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".enc")).collect();
    assert_eq!(v.len(), 1, "un solo .enc in {}", dir.display());
    (v[0].file_name().to_string_lossy().into_owned(), v[0].path())
}

#[test]
fn un_documento_alterato_non_cancella_la_copia_buona_del_backup() {
    let data = tmpdir();
    archive_with_document(&data, b"radiografia integra, contenuto noto");
    let disk = tmpdir();
    assert!(!backup_full(&data, &disk).unwrap().needs_attention());
    let b = disk.join(BACKUP_FOLDER);
    let (name, src) = only_enc(&data.join(VAULT_DIR));
    let good = fs::read(b.join(VAULT_DIR).join(&name)).unwrap();

    // il file nell'archivio cambia lunghezza (troncato da un guasto, cifrato da un ransomware)
    let mut bad = fs::read(&src).unwrap();
    bad.truncate(bad.len() - 10);
    fs::write(&src, &bad).unwrap();

    let o = backup_full(&data, &disk).unwrap();
    assert_eq!((o.total_files, o.new_files, o.replaced_files), (1, 0, 1));
    assert!(o.needs_attention());
    assert!(o.summary(1).starts_with("ATTENZIONE: 1 documenti"), "{}", o.summary(1));
    let today = &humantime_utc(SystemTime::now())[..10];
    let kept = b.join(REPLACED_DIR).join(today).join(&name);
    assert_eq!(fs::read(&kept).unwrap(), good, "la copia buona è conservata");
    assert_eq!(fs::read(b.join(VAULT_DIR).join(&name)).unwrap(), bad, "il backup resta lo specchio dell'archivio");

    // un altro cambio lo stesso giorno non sovrascrive la copia già messa da parte
    fs::write(&src, b"di nuovo diverso").unwrap();
    assert_eq!(backup_full(&data, &disk).unwrap().replaced_files, 1);
    assert_eq!(fs::read(&kept).unwrap(), good);
    assert_eq!(fs::read(b.join(REPLACED_DIR).join(today).join(format!("{name}.2"))).unwrap(), bad);

    // fuori dallo storico: la rotazione non la tocca
    for d in 1..=9 {
        fs::create_dir_all(b.join(HISTORY_DIR).join(format!("2020-01-0{d}"))).unwrap();
    }
    let o = backup_full(&data, &disk).unwrap();
    assert_eq!((o.replaced_files, o.recently_replaced), (0, 1), "nessun nuovo cambio, ma un documento da controllare");
    assert!(o.needs_attention() && o.summary(1).starts_with("ATTENZIONE: negli ultimi 30 giorni 1 documenti"), "{}", o.summary(1));
    assert!(kept.is_file());
    // l'avviso scade dopo 30 giorni, la copia messa da parte no
    let in_days = |n: u64| SystemTime::now() + Duration::from_secs(n * 86_400);
    assert_eq!(recently_replaced(&b.join(REPLACED_DIR), in_days(29)), 1);
    assert_eq!(recently_replaced(&b.join(REPLACED_DIR), in_days(32)), 0);

    // a riga di comando: backup fatto (codice OK), esito con l'avviso
    fs::write(&src, b"terzo contenuto").unwrap();
    let args: Vec<String> = ["app", "--backup", &disk.to_string_lossy(), "--data-dir", &data.to_string_lossy()].iter().map(|s| s.to_string()).collect();
    assert_eq!(cli_main(&args), Some(exit::OK));
    let last = LastBackup::read(&data).unwrap();
    assert!(last.ok && last.warning && last.message.starts_with("ATTENZIONE"), "{last:?}");
    // un file scritto da una versione precedente (senza `warning`) si legge ancora
    fs::write(data.join(LAST_BACKUP_FILE), br#"{"atMs":1,"ok":true,"message":"OK"}"#).unwrap();
    assert!(!LastBackup::read(&data).unwrap().warning);
    fs::remove_dir_all(data).ok();
    fs::remove_dir_all(disk).ok();
}

#[test]
fn la_quarantena_entra_nel_backup_e_torna_col_ripristino() {
    let data = tmpdir();
    archive_with_document(&data, b"documento attivo");
    // un .enc in quarantena (senza riga nel database): qui la copia di uno vero
    let (name, src) = only_enc(&data.join(VAULT_DIR));
    let q = data.join(VAULT_DIR).join(QUARANTINE_DIR);
    fs::create_dir_all(&q).unwrap();
    fs::copy(&src, q.join(&name)).unwrap();
    let disk = tmpdir();

    let o = backup_full(&data, &disk).unwrap();
    assert_eq!((o.total_files, o.quarantine_files, o.replaced_files), (1, 1, 0));
    let bq = disk.join(BACKUP_FOLDER).join(VAULT_DIR).join(QUARANTINE_DIR);
    assert_eq!(fs::read(bq.join(&name)).unwrap(), fs::read(q.join(&name)).unwrap());

    // tolto dalla quarantena dell'archivio: nel backup resta (niente rotazione)
    fs::remove_file(q.join(&name)).unwrap();
    let o = backup_full(&data, &disk).unwrap();
    assert_eq!((o.quarantine_files, o.removed_files), (1, 0));
    assert!(bq.join(&name).is_file());

    // ripristino dalla cartella del backup: la quarantena torna e si legge con le chiavi
    let fresh = tmpdir();
    let c = app_core(&fresh);
    c.restore_backup(&disk, PW).unwrap();
    assert!(fresh.join(VAULT_DIR).join(QUARANTINE_DIR).join(&name).is_file());
    c.unlock(PW).unwrap();
    assert_eq!(c.list_quarantine().unwrap().len(), 1);

    // ZIP completo: conteneva già vault/quarantine/, ora il ripristino non lo scarta più
    let out = tmpdir();
    let zip = out.join("archivio.zip");
    c.export_archive_zip(PW, &zip).unwrap();
    c.lock().unwrap();
    let other = tmpdir();
    let c2 = app_core(&other);
    c2.restore_backup(&zip, PW).unwrap();
    assert!(other.join(VAULT_DIR).join(QUARANTINE_DIR).join(&name).is_file());
    c2.unlock(PW).unwrap();
    assert_eq!(c2.list_quarantine().unwrap().len(), 1);
    c2.lock().unwrap();
    for d in [data, disk, fresh, out, other] {
        fs::remove_dir_all(d).ok();
    }
}

#[test]
fn con_l_app_aperta_un_documento_eliminato_lascia_il_backup_un_giro_dopo() {
    let data = tmpdir();
    let pid = archive_with_document(&data, b"radiografia eliminata ad app aperta");
    let disk = tmpdir();
    backup_full(&data, &disk).unwrap();
    let b = disk.join(BACKUP_FOLDER);
    let (name, _) = only_enc(&data.join(VAULT_DIR));

    // app aperta (lock tenuto): eliminazione definitiva, che riscrive subito lo snapshot
    let _app = InstanceLock::try_acquire(&data).unwrap().unwrap();
    let c = app_core(&data);
    c.unlock(PW).unwrap();
    c.snapshot_db().unwrap();
    let snap = data.join(STAGING_DIR).join(DB_FILE);
    let before = fs::read(&snap).unwrap();
    let id = c.list_documents(&pid, None).unwrap()[0].id.clone();
    c.delete_document(&id).unwrap();
    c.purge_trash(Some(PW), std::slice::from_ref(&id), &[]).unwrap();
    assert_ne!(fs::read(&snap).unwrap(), before, "snapshot riscritto dopo l'eliminazione definitiva");

    // primo giro ad app aperta: il file resta nel backup, annotato per il giro dopo
    let o = backup_full(&data, &disk).unwrap();
    assert_eq!((o.db.source, o.total_files, o.removed_files, o.pending_files), (BackupSource::AppSnapshot, 0, 0, 1));
    assert!(b.join(VAULT_DIR).join(&name).is_file());
    assert_eq!(fs::read_to_string(b.join(PENDING_REMOVAL_FILE)).unwrap().trim(), name);

    // secondo giro, ancora ad app aperta: manca ancora, quindi va nello storico
    let o = backup_full(&data, &disk).unwrap();
    assert_eq!((o.removed_files, o.pending_files), (1, 0));
    assert!(!b.join(VAULT_DIR).join(&name).exists());
    let today = &humantime_utc(SystemTime::now())[..10];
    assert!(b.join(HISTORY_DIR).join(today).join(REMOVED_DIR).join(&name).is_file());
    assert!(!b.join(PENDING_REMOVAL_FILE).exists());
    c.lock().unwrap();
    drop(_app);
    fs::remove_dir_all(data).ok();
    fs::remove_dir_all(disk).ok();
}

// ───── audit, passata 4 ─────

fn audit_files(root: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(root).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() { audit_files(&p, out) } else { out.push(p) }
    }
}

fn audit_copy_dir(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for e in fs::read_dir(src).unwrap().flatten() {
        let (s, d) = (e.path(), dst.join(e.file_name()));
        if s.is_dir() { audit_copy_dir(&s, &d) } else { fs::copy(&s, &d).unwrap(); }
    }
}

/// Copie rovinate: verifica e ripristino le rifiutano prima di toccare l'archivio in uso.
/// Poi una copia buona torna intera e si apre anche con la chiave di recupero.
#[test]
fn audit_p4_copie_rovinate_e_ripristino_completo() {
    let data = tmpdir();
    let c = app_core(&data);
    let info = c.setup_vault(PW).unwrap();
    let recovery = info.recovery_key.clone().expect("chiave di recupero alla creazione");
    c.confirm_recovery_key().unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let src = tmpdir();
    let mut originals = Vec::new();
    for i in 0..3u8 {
        let f = src.join(format!("rx{i}.jpg"));
        let bytes: Vec<u8> = (0..(300_000 + i as usize * 1_048_577)).map(|j| (j % 251) as u8 ^ i).collect();
        fs::write(&f, &bytes).unwrap();
        originals.push(bytes);
        let item = crate::commands::UploadItem { path: f.to_string_lossy().into_owned(), category: "Panoramica".into() };
        c.upload_documents(&pid, &[item], |_, _| {}).unwrap();
    }
    c.lock().unwrap();
    drop(c);
    let disk = tmpdir();
    backup_full(&data, &disk).unwrap();
    let good = disk.join(BACKUP_FOLDER);

    let mut variants: Vec<(&str, PathBuf, &str)> = Vec::new();
    let mut make = |label: &'static str, f: &dyn Fn(&Path)| {
        let d = tmpdir().join(BACKUP_FOLDER);
        audit_copy_dir(&good, &d);
        f(&d);
        variants.push((label, d, PW));
    };
    make("database troncato", &|d| {
        let mut all = Vec::new();
        audit_files(d, &mut all);
        let db = all.iter().find(|p| p.file_name().unwrap() == DB_FILE).expect("database nella copia");
        let b = fs::read(db).unwrap();
        fs::write(db, &b[..b.len() / 2]).unwrap();
    });
    make("database sostituito da byte a caso", &|d| {
        let mut all = Vec::new();
        audit_files(d, &mut all);
        let db = all.iter().find(|p| p.file_name().unwrap() == DB_FILE).unwrap();
        let n = fs::metadata(db).unwrap().len() as usize;
        fs::write(db, (0..n).map(|i| (i * 31 % 256) as u8).collect::<Vec<_>>()).unwrap();
    });
    make("vault.meta mancante", &|d| {
        let mut all = Vec::new();
        audit_files(d, &mut all);
        for p in all.iter().filter(|p| p.file_name().unwrap() == "vault.meta") { fs::remove_file(p).unwrap(); }
    });
    make("un documento .enc mancante", &|d| {
        let mut all = Vec::new();
        audit_files(d, &mut all);
        let enc = all.iter().find(|p| p.extension().is_some_and(|e| e == "enc") && !p.to_string_lossy().contains("storico")).unwrap();
        fs::remove_file(enc).unwrap();
    });
    make("un documento .enc alterato", &|d| {
        let mut all = Vec::new();
        audit_files(d, &mut all);
        let enc = all.iter().find(|p| p.extension().is_some_and(|e| e == "enc") && !p.to_string_lossy().contains("storico")).unwrap();
        let mut b = fs::read(enc).unwrap();
        let k = b.len() / 2;
        b[k] ^= 1;
        fs::write(enc, b).unwrap();
    });
    let wrong = tmpdir().join(BACKUP_FOLDER);
    audit_copy_dir(&good, &wrong);
    variants.push(("password sbagliata", wrong, "un'altra password"));

    let mut report = Vec::new();
    for (label, d, pw) in &variants {
        // archivio in uso, diverso, bloccato: uno nuovo per ogni copia
        let cur = tmpdir();
        let cc = app_core(&cur);
        cc.setup_vault(PW).unwrap();
        cc.create_patient(&PatientFields::new("Anna", "Bianchi", "1990-01-01", None)).unwrap();
        cc.create_patient(&PatientFields::new("Luca", "Verdi", "1991-01-01", None)).unwrap();
        cc.lock().unwrap();
        let v = cc.verify_backup(d, pw).map(|r| (r.patients, r.documents, r.missing_files, r.corrupted_files, r.audit_ok)).map_err(|e| e.code);
        let r = cc.restore_backup(d, pw).map(|r| (r.patients, r.documents, r.missing_files, r.corrupted_files, r.audit_ok)).map_err(|e| e.code);
        let line = format!("{label}: verifica {v:?}, ripristino {r:?}");
        eprintln!("{line}");
        report.push(line);
        if r.is_ok() {
            let opened = cc.unlock(PW).map(|i| i.audit_ok).map_err(|e| e.code);
            eprintln!("   dopo il ripristino: sblocco {opened:?}, l'archivio di prima è da parte");
        } else {
            assert!(cc.unlock(PW).is_ok(), "{label}: l'archivio in uso non si apre più");
            assert_eq!(cc.list_patients("name", 10, 0).unwrap().total, 2, "{label}: archivio in uso cambiato");
            cc.lock().unwrap();
        }
    }
    for l in &report { eprintln!("{l}"); }
    let silently_ok: Vec<_> = report.iter().filter(|l| l.contains("enc alterato") && l.contains("ripristino Ok((1, 3, 0, 0,")).collect();

    // copia buona su un computer nuovo: tutto torna, registro integro, chiave di recupero valida
    let fresh = tmpdir();
    let f = app_core(&fresh);
    let rep = f.restore_backup(&good, PW).unwrap();
    assert_eq!((rep.patients, rep.documents, rep.missing_files, rep.corrupted_files, rep.audit_ok), (1, 3, 0, 0, true));
    let docs = f.unlock(PW).and_then(|_| f.list_documents(&pid, None)).unwrap();
    let mut got: Vec<Vec<u8>> = docs.iter().map(|d| { let o = tmpdir().join("x.bin"); f.export_document(&d.id, &o).unwrap(); fs::read(o).unwrap() }).collect();
    got.sort();
    originals.sort();
    assert!(got == originals, "contenuto dei documenti diverso dopo il ripristino");
    assert!(f.verify_audit_now().unwrap().ok);
    f.lock().unwrap();
    let info = f.recover_vault(&recovery, "password nuova dopo il ripristino").unwrap();
    assert!(info.audit_ok);
    assert_eq!(f.list_documents(&pid, None).unwrap().len(), 3);
    assert!(silently_ok.is_empty(), "copia con un documento alterato ripristinata senza segnalarlo: {silently_ok:?}");
}

/// "Verifica copia" dice che una copia si riapre davvero: un documento alterato deve risultare.
#[test]
fn audit_p4_verifica_della_copia_non_controlla_i_documenti() {
    let data = tmpdir();
    let pid = archive_with_document(&data, &[7u8; 50_000]);
    let disk = tmpdir();
    backup_full(&data, &disk).unwrap();
    let good = disk.join(BACKUP_FOLDER);
    let mut all = Vec::new();
    audit_files(&good, &mut all);
    let enc = all.iter().find(|p| p.extension().is_some_and(|e| e == "enc")).unwrap();
    let mut b = fs::read(enc).unwrap();
    let k = b.len() / 2;
    b[k] ^= 1;
    fs::write(enc, b).unwrap();
    let fresh = tmpdir();
    let c = app_core(&fresh);
    let v = c.verify_backup(&good, PW).unwrap();
    eprintln!("verifica di una copia con un documento alterato: {:?}", (v.patients, v.documents, v.missing_files, v.corrupted_files, v.audit_ok));
    let r = c.restore_backup(&good, PW).unwrap();
    c.unlock(PW).unwrap();
    let doc = c.list_documents(&pid, None).unwrap()[0].id.clone();
    let opened = c.open_document(&doc).map(|_| ()).map_err(|e| e.code);
    eprintln!("ripristino: {:?}; apertura del documento: {opened:?}", (r.patients, r.documents, r.missing_files, r.corrupted_files, r.audit_ok));
    assert_eq!((v.missing_files, v.corrupted_files), (0, 1), "la verifica non segnala il documento alterato");
    assert_eq!((r.missing_files, r.corrupted_files), (0, 1), "il ripristino non segnala il documento alterato");
}

#[test]
fn la_verifica_trova_i_documenti_danneggiati_nella_copia() {
    let data = tmpdir();
    archive_with_document(&data, b"radiografia di prova, contenuto noto");
    let disk = tmpdir();
    let fresh = tmpdir();
    backup_full(&data, &disk).unwrap();
    let c = app_core(&fresh);
    let r = c.verify_backup(&disk, PW).unwrap();
    assert_eq!((r.documents, r.missing_files, r.corrupted_files), (1, 0, 0));

    // stessa lunghezza, un byte diverso: il file c'è ma non si apre
    let (_, enc) = only_enc(&disk.join(BACKUP_FOLDER).join(VAULT_DIR));
    let mut bytes = fs::read(&enc).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0xff;
    fs::write(&enc, bytes).unwrap();
    let r = c.verify_backup(&disk, PW).unwrap();
    assert_eq!((r.documents, r.missing_files, r.corrupted_files), (1, 0, 1));

    // senza il file è un documento mancante, non danneggiato
    fs::remove_file(&enc).unwrap();
    let r = c.verify_backup(&disk, PW).unwrap();
    assert_eq!((r.missing_files, r.corrupted_files), (1, 0));
    for d in [data, disk, fresh] {
        fs::remove_dir_all(d).ok();
    }
}

/// Blackout durante il ripristino e backup notturno prima che l'app riparta: il backup non deve
/// copiare un archivio a metà, e all'avvio l'archivio giusto si apre con i suoi documenti.
#[test]
fn audit_backup_notturno_dopo_un_ripristino_interrotto() {
    const WORK: &str = "ripristino-in-corso";
    const ASIDE: &str = "archivio-sostituito-x";
    let snapshot = |root: &Path| {
        let mut files = Vec::new();
        audit_files(root, &mut files);
        files.sort();
        files.into_iter().map(|p| (p.clone(), fs::read(p).unwrap())).collect::<Vec<_>>()
    };
    // la copia da ripristinare è di un altro archivio, con la stessa password
    let other = tmpdir();
    archive_with_document(&other, b"documento della copia");
    let model = tmpdir();
    archive_with_document(&model, b"documento di prima");

    let moves = [(VAULT_DIR, false), (DB_FILE, false), (DB_FILE, true), (VAULT_DIR, true)];
    for steps in 0..=moves.len() {
        let data = tmpdir();
        audit_copy_dir(&model, &data);
        let disk = tmpdir();
        backup_full(&data, &disk).unwrap();
        let before = snapshot(&disk);

        let work = data.join(WORK);
        audit_copy_dir(&other.join(VAULT_DIR), &work.join(VAULT_DIR));
        fs::copy(other.join(DB_FILE), work.join(DB_FILE)).unwrap();
        fs::create_dir_all(data.join(ASIDE)).unwrap();
        fs::write(
            data.join("ripristino-in-corso.json"),
            format!(r#"{{"aside":"{ASIDE}","install":["{DB_FILE}","{VAULT_DIR}"]}}"#),
        )
        .unwrap();
        for (name, install) in &moves[..steps] {
            let (from, to) = if *install { (work.join(name), data.join(name)) } else { (data.join(name), data.join(ASIDE).join(name)) };
            fs::rename(from, to).unwrap();
        }

        let night = backup_full(&data, &disk);
        eprintln!("passo {steps}: {:?}", night.as_ref().map(|o| o.total_files));
        if (1..moves.len()).contains(&steps) {
            assert!(night.is_err(), "passo {steps}: backup di un archivio a metà");
        }
        if night.is_err() {
            assert!(snapshot(&disk) == before, "passo {steps}: la copia buona è cambiata");
        }

        let undone = crate::commands::recover_interrupted_restore(&data).unwrap();
        assert_eq!(undone, steps < moves.len(), "passo {steps}");
        let c = app_core(&data);
        assert!(c.unlock(PW).unwrap().audit_ok, "passo {steps}");
        let pid = c.list_patients("name", 10, 0).unwrap().items[0].id.clone();
        let doc = c.list_documents(&pid, None).unwrap()[0].id.clone();
        let out = tmpdir().join("x.jpg");
        c.export_document(&doc, &out).unwrap();
        let expected: &[u8] = if undone { b"documento di prima" } else { b"documento della copia" };
        assert_eq!(fs::read(out).unwrap(), expected, "passo {steps}");
        c.lock().unwrap();
        for d in [data, disk] {
            fs::remove_dir_all(d).ok();
        }
    }
}
