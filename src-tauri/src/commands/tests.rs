use super::*;
#[allow(unused_imports)]
use crate::db::PatientFields;

const PW: &str = "correct horse battery";


/// Elementi da caricare, tutti nella stessa categoria.
fn items(paths: &[String], category: &str) -> Vec<UploadItem> {
    paths.iter().map(|p| UploadItem { path: p.clone(), category: category.to_string() }).collect()
}

fn data(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i % 251) as u8).collect()
}
fn tmpdir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("gestionale-cmd-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&d).unwrap();
    d
}
fn core_with(idle: Duration) -> (PathBuf, AppCore) {
    let dir = tmpdir();
    let c = AppCore::new(&dir.join("vault"), &dir.join("gestionale.db"), idle)
        .unwrap()
        .with_kdf_params(KdfParams { m_kib: 8, t: 2, p: 1 });
    (dir, c)
}
fn core() -> (PathBuf, AppCore) {
    core_with(Duration::from_secs(600))
}
/// Cartella per gli export, accanto a quella dei dati e fuori da essa (gli export in chiaro
/// dentro la cartella dei dati sono rifiutati).
fn outdir(dir: &Path) -> PathBuf {
    let mut name = dir.as_os_str().to_owned();
    name.push("-out");
    let d = PathBuf::from(name);
    fs::create_dir_all(&d).unwrap();
    d
}
fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}
fn code<T: std::fmt::Debug>(r: Res<T>) -> ErrorCode {
    r.unwrap_err().code
}
fn audit_actions(c: &AppCore) -> Vec<String> {
    let g = c.lock_session();
    let db = &g.as_ref().expect("sessione aperta").db;
    let mut st = db.conn().prepare("SELECT action FROM audit_log ORDER BY id").unwrap();
    st.query_map([], |r| r.get(0)).unwrap().collect::<rusqlite::Result<Vec<String>>>().unwrap()
}
fn count(actions: &[String], a: &str) -> usize {
    actions.iter().filter(|x| *x == a).count()
}

#[test]
fn flusso_completo_e_sblocco_successivo() {
    let (dir, c) = core();
    assert_eq!(c.status(), Status { initialized: false, unlocked: false, has_recovery: false });
    assert_eq!(code(c.search_patients("ross", 10)), ErrorCode::Locked);

    assert!(c.setup_vault(PW).unwrap().audit_ok);
    assert_eq!(c.status(), Status { initialized: true, unlocked: true, has_recovery: false }); // chiave ancora da confermare
    c.confirm_recovery_key().unwrap();
    assert_eq!(c.status(), Status { initialized: true, unlocked: true, has_recovery: true });
    assert_eq!(code(c.setup_vault(PW)), ErrorCode::AlreadyInitialized);

    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let f = dir.join("rx.jpg");
    fs::write(&f, data(5000)).unwrap();
    let mut progress = Vec::new();
    let rep = c.upload_documents(&pid, &items(&[s(&f)], "Panoramica"), |d, t| progress.push((d, t))).unwrap();
    assert_eq!((rep.uploaded.len(), rep.failed.len()), (1, 0));
    assert_eq!(progress, vec![(1, 1)]);

    let docs = c.list_documents(&pid, None).unwrap();
    assert_eq!(docs.len(), 1);
    assert_eq!(docs[0].mime_type, "image/jpeg");
    let (meta, bytes) = c.open_document(&docs[0].id).unwrap();
    assert_eq!(&bytes[..], &data(5000)[..]);
    assert_eq!(meta.original_filename, "rx.jpg");

    let zip = outdir(&dir).join("out.zip");
    assert_eq!(c.export_patient_zip(&pid, &zip).unwrap().documents, 1);
    assert_eq!(c.get_patient(&pid).unwrap().last_name, "Rossi");

    assert!(c.lock().unwrap());
    assert_eq!(c.status(), Status { initialized: true, unlocked: false, has_recovery: true });
    assert_eq!(code(c.open_document(&docs[0].id)), ErrorCode::Locked);
    assert_eq!(code(c.unlock("password sbagliata")), ErrorCode::WrongPassword);
    let info = c.unlock(PW).unwrap();
    assert!(info.audit_ok, "{:?}", info.audit_message);
    assert_eq!(c.search_patients("ross", 10).unwrap().len(), 1);

    // l'audit è una catena unica anche se scritto da connessioni diverse
    let keys = c.storage.unlock(PW).unwrap();
    let db = Db::open(&c.db_path, &keys, "t").unwrap();
    assert!(db.verify_audit_chain(None).unwrap() >= 5); // paziente, upload, apertura, export, vista
    fs::remove_dir_all(dir).ok();
}

#[test]
fn il_blocco_chiude_la_connessione_e_azzera_la_sessione() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    assert!(c.lock_session().is_some());
    c.lock().unwrap();
    assert!(c.lock_session().is_none());
    assert!(!c.keystore.is_unlocked());
    assert!(!c.lock().unwrap()); // già bloccato
    fs::remove_dir_all(dir).ok();
}

#[test]
fn blocco_per_inattivita_con_e_senza_watcher() {
    let (dir, c) = core_with(Duration::from_millis(300));
    c.setup_vault(PW).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    assert!(c.expire_if_idle().unwrap()); // il thread di fondo blocca e può emettere vault-locked
    assert!(c.lock_session().is_none());
    assert!(!c.expire_if_idle().unwrap());

    c.unlock(PW).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    // senza watcher: il primo comando trova la sessione scaduta e la elimina
    assert_eq!(code(c.search_patients("abc", 5)), ErrorCode::Locked);
    assert!(c.lock_session().is_none());

    c.unlock(PW).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    assert!(!c.status().unlocked); // anche status() chiude la sessione scaduta
    assert!(c.lock_session().is_none());
    fs::remove_dir_all(dir).ok();
}

/// Chi trova per primo la sessione scaduta (il telefono, la ricifratura, un comando in sottofondo) non
/// deve togliere al thread di fondo l'avviso che fa comparire la schermata della password.
#[test]
fn la_scadenza_si_annuncia_anche_se_altri_la_scoprono_prima() {
    let (dir, c) = core_with(Duration::from_millis(200));
    c.setup_vault(PW).unwrap();
    for discover in [
        &(|c: &AppCore| assert!(!c.still_current(c.epoch.load(Ordering::SeqCst)))) as &dyn Fn(&AppCore),
        &|c| assert!(c.keystore.keys_quiet().is_err()),
        &|c| assert_eq!(code(c.keep_alive()), ErrorCode::Locked),
        &|c| assert!(!c.status().unlocked),
        &|c| assert_eq!(code(c.snapshot_db()), ErrorCode::Locked),
    ] {
        std::thread::sleep(Duration::from_millis(300));
        discover(&c);
        assert!(c.expire_if_idle().unwrap(), "va annunciata");
        assert!(c.lock_session().is_none());
        assert!(!c.expire_if_idle().unwrap(), "una volta sola");
        c.keystore.set_idle_timeout(Duration::from_secs(60));
        c.unlock(PW).unwrap();
        c.keystore.set_idle_timeout(Duration::from_millis(200));
    }
    // sbloccato prima che passi il thread: la sessione nuova non si chiude e quella vecchia è salvata
    std::thread::sleep(Duration::from_millis(300));
    c.keystore.set_idle_timeout(Duration::from_millis(1));
    assert!(!c.keystore.is_unlocked());
    c.unlock(PW).unwrap();
    c.keystore.set_idle_timeout(Duration::from_secs(60));
    assert!(!c.expire_if_idle().unwrap());
    assert!(c.search_patients("abc", 5).is_ok());
    fs::remove_dir_all(dir).ok();
}

#[test]
fn blocco_per_inattivita_con_il_telefono_collegato() {
    let (_dir, c) = core();
    let c = Arc::new(c.with_phone_ip(std::net::Ipv4Addr::LOCALHOST));
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Anna", "Bianchi", "1990-01-01", None)).unwrap();
    let _phone = PhoneClient::pair(&c.phone_start(|_| {}, || {}).unwrap(), &pid);
    c.keystore.set_idle_timeout(Duration::from_millis(200));
    // il server del telefono se ne accorge e si spegne prima che passi il thread di fondo
    assert_eq!(phone_wait_end(&c).ended, Some(crate::phone::End::Locked));
    assert!(c.expire_if_idle().unwrap(), "la finestra va avvisata");
    assert!(c.lock_session().is_none());
}

#[test]
fn lo_snapshot_periodico_non_rinvia_il_blocco() {
    let dir = tmpdir();
    let c = AppCore::new(&dir.join("vault"), &dir.join("g.db"), Duration::from_millis(400))
        .unwrap()
        .with_kdf_params(KdfParams { m_kib: 8, t: 2, p: 1 })
        .with_snapshot_dir(&dir.join("staging"));
    c.setup_vault(PW).unwrap();
    std::thread::sleep(Duration::from_millis(250));
    c.snapshot_db().unwrap(); // non è attività dell'utente
    std::thread::sleep(Duration::from_millis(250));
    assert!(c.expire_if_idle().unwrap()); // 500 ms dall'ultima attività vera, nonostante lo snapshot a 250
    fs::remove_dir_all(dir).ok();
}

#[test]
fn i_comandi_rinviano_il_blocco() {
    let (dir, c) = core_with(Duration::from_millis(600));
    c.setup_vault(PW).unwrap();
    for _ in 0..4 {
        std::thread::sleep(Duration::from_millis(250));
        assert!(c.search_patients("abc", 5).is_ok()); // ogni uso azzera il timer
    }
    fs::remove_dir_all(dir).ok();
}

#[test]
fn avviso_prima_del_blocco_per_inattivita() {
    let (dir, c) = core_with(Duration::from_secs(61));
    assert_eq!(c.idle_warning(), None); // bloccato: niente da avvisare
    c.setup_vault(PW).unwrap();
    assert_eq!(c.idle_warning(), None);
    std::thread::sleep(Duration::from_millis(1300));
    assert_eq!(c.idle_warning(), Some(59)); // e chiederlo di nuovo non rinvia il blocco
    assert_eq!(c.idle_warning(), Some(59));
    c.keep_alive().unwrap();
    assert_eq!(c.idle_warning(), None);
    // il blocco non aspetta l'avviso
    c.keystore.set_idle_timeout(Duration::from_millis(1));
    std::thread::sleep(Duration::from_millis(20));
    assert_eq!(c.idle_warning(), Some(0));
    assert!(c.expire_if_idle().unwrap());
    assert_eq!(c.idle_warning(), None);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn keep_alive_rinvia_il_blocco_ma_non_lo_annulla() {
    let (dir, c) = core_with(Duration::from_millis(600));
    c.setup_vault(PW).unwrap();
    // l'utente guarda una radiografia: nessun comando, solo keep_alive su mouse/tastiera
    for _ in 0..4 {
        std::thread::sleep(Duration::from_millis(250));
        c.keep_alive().unwrap();
        assert!(!c.expire_if_idle().unwrap());
    }
    // senza input il blocco scatta comunque
    std::thread::sleep(Duration::from_millis(700));
    assert!(c.expire_if_idle().unwrap());
    assert_eq!(code(c.keep_alive()), ErrorCode::Locked); // non riapre una sessione scaduta
    assert_eq!(code(c.search_patients("abc", 5)), ErrorCode::Locked);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn tentativi_di_sblocco_limitati() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    c.lock().unwrap();
    for _ in 0..4 {
        assert_eq!(code(c.unlock("sbagliata sbagliata")), ErrorCode::WrongPassword);
    }
    assert!(c.unlock(PW).is_ok()); // dopo 4 errori la password giusta passa e azzera il contatore
    c.lock().unwrap();
    for _ in 0..5 {
        assert_eq!(code(c.unlock("sbagliata sbagliata")), ErrorCode::WrongPassword);
    }
    let e = c.unlock(PW).unwrap_err(); // anche la password giusta viene rifiutata durante l'attesa
    assert_eq!(e.code, ErrorCode::TooManyAttempts);
    assert!(e.detail.unwrap().parse::<u64>().unwrap() >= 1);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn cambio_password_dalla_sessione() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    assert_eq!(code(c.change_password("sbagliata sbagliata", "nuova password lunga")), ErrorCode::WrongPassword);
    assert_eq!(code(c.change_password(PW, "")), ErrorCode::InvalidInput);
    c.change_password(PW, "nuova password lunga").unwrap();
    assert_eq!(count(&audit_actions(&c), "CHANGE_PASSWORD"), 1); // i tentativi falliti non contano
    assert!(c.search_patients("abc", 5).is_ok()); // la sessione resta valida
    c.lock().unwrap();
    assert_eq!(code(c.unlock(PW)), ErrorCode::WrongPassword);
    assert!(c.unlock("nuova password lunga").is_ok());
    c.lock().unwrap();
    assert_eq!(code(c.change_password(PW, "x")), ErrorCode::Locked);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn il_database_non_viene_mai_creato_allo_sblocco() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    c.lock().unwrap();
    for suffix in ["", "-wal", "-shm"] {
        let _ = fs::remove_file(format!("{}{suffix}", s(&dir.join("gestionale.db"))));
    }
    assert_eq!(code(c.unlock(PW)), ErrorCode::DbMissing);
    assert!(!dir.join("gestionale.db").exists());
    fs::remove_dir_all(dir).ok();
}

#[test]
fn setup_fallito_non_lascia_un_vault_senza_database() {
    let (dir, c) = core();
    fs::write(dir.join("gestionale.db"), b"qualcosa").unwrap(); // un file occupa già il posto del DB
    assert!(c.setup_vault(PW).is_err());
    assert!(!dir.join("vault").join("vault.meta").exists());
    assert_eq!(c.status(), Status { initialized: false, unlocked: false, has_recovery: false });
    fs::remove_dir_all(dir).ok();
}

#[test]
fn limite_di_ricerca_e_validazione_input() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    for i in 0..105 {
        c.create_patient(&PatientFields::new(&format!("Prova{i:03}"), "Test", "1990-01-01", None)).unwrap();
    }
    assert_eq!(c.search_patients("test", 5000).unwrap().len(), 100);
    assert_eq!(c.search_patients("test", 0).unwrap().len(), 1);
    assert_eq!(code(c.create_patient(&PatientFields::new(&"x".repeat(101), "Test", "1990-01-01", None))), ErrorCode::InvalidInput);
    assert_eq!(code(c.create_patient(&PatientFields::new("A", "Bbb", "2023-02-30", None))), ErrorCode::InvalidInput);
    let long = "a".repeat(10_000);
    assert!(c.search_patients(&long, 10).is_ok()); // la query viene troncata, non rifiutata
    fs::remove_dir_all(dir).ok();
}

#[test]
fn codice_fiscale_duplicato_riporta_l_id_esistente() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let a = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", Some("RSSMRA80E12A944X"))).unwrap();
    let e = c.create_patient(&PatientFields::new("Altro", "Paziente", "1990-01-01", Some("rssmra80e12a944x"))).unwrap_err();
    assert_eq!(e.code, ErrorCode::DuplicateFiscalCode);
    assert_eq!(e.detail.as_deref(), Some(a.as_str()));
    fs::remove_dir_all(dir).ok();
}

#[test]
fn upload_di_cartelle_con_esclusioni_e_errori_per_file() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let root = dir.join("storico");
    fs::create_dir_all(root.join("2019/endorali")).unwrap();
    fs::write(root.join("pano.png"), data(3000)).unwrap();
    fs::write(root.join("2019/referto.pdf"), data(1000)).unwrap();
    fs::write(root.join("2019/endorali/e1.jpg"), data(500)).unwrap();
    fs::write(root.join(".DS_Store"), b"x").unwrap();
    fs::write(root.join("Thumbs.db"), b"x").unwrap();
    fs::create_dir_all(root.join(".nascosta")).unwrap();
    fs::write(root.join(".nascosta/x.jpg"), b"x").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(root.join("pano.png"), root.join("collegamento.png")).unwrap();
    let vault_file = dir.join("vault").join("vault.meta");

    let mut calls = 0;
    let rep = c
        .upload_documents(&pid, &items(&[s(&root), s(&dir.join("non-esiste.jpg")), s(&vault_file)], "Altro"), |_, t| {
            calls += 1;
            assert_eq!(t, 3);
        })
        .unwrap();
    assert_eq!(rep.uploaded.len(), 3);
    assert_eq!(calls, 3);
    let names: Vec<&str> = rep.uploaded.iter().map(|u| u.name.as_str()).collect();
    assert!(names.contains(&"pano.png") && names.contains(&"referto.pdf") && names.contains(&"e1.jpg"));
    let failed: Vec<(&str, ErrorCode)> = rep.failed.iter().map(|f| (f.name.as_str(), f.code)).collect();
    assert!(failed.contains(&("non-esiste.jpg", ErrorCode::NotFound)));
    assert!(failed.contains(&("vault.meta", ErrorCode::InvalidInput)));
    #[cfg(unix)]
    assert!(failed.contains(&("collegamento.png", ErrorCode::InvalidInput)));

    // paziente nel cestino: ogni file fallisce con il codice giusto, nessun file lasciato
    c.delete_patient(&pid).unwrap();
    let rep2 = c.upload_documents(&pid, &items(&[s(&root.join("pano.png"))], "Altro"), |_, _| {}).unwrap();
    assert!(rep2.uploaded.is_empty());
    assert_eq!(rep2.failed[0].code, ErrorCode::PatientInTrash);
    // categoria non valida
    c.restore_patient(&pid).unwrap();
    let rep3 = c.upload_documents(&pid, &items(&[s(&root.join("pano.png"))], "Boh"), |_, _| {}).unwrap();
    assert_eq!(rep3.failed[0].code, ErrorCode::InvalidInput);
    assert_eq!(c.list_documents(&pid, None).unwrap().len(), 3);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn upload_si_ferma_se_l_archivio_si_blocca_a_meta() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let root = dir.join("lotto");
    fs::create_dir_all(&root).unwrap();
    for i in 0..4 {
        fs::write(root.join(format!("f{i}.jpg")), data(200)).unwrap();
    }
    let rep = c
        .upload_documents(&pid, &items(&[s(&root)], "Altro"), |done, _| {
            if done == 2 {
                c.lock().unwrap(); // blocco manuale durante l'importazione
            }
        })
        .unwrap();
    assert_eq!(rep.uploaded.len(), 2);
    assert_eq!(rep.failed.len(), 2);
    assert!(rep.failed.iter().all(|f| f.code == ErrorCode::Locked));
    fs::remove_dir_all(dir).ok();
}

#[test]
fn shutdown_aspetta_le_operazioni_pesanti() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    c.confirm_recovery_key().unwrap();
    let start = Instant::now();
    std::thread::scope(|sc| {
        let op = c.begin_op();
        sc.spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(op);
        });
        c.shutdown(Duration::from_secs(5)).unwrap();
    });
    assert!(start.elapsed() >= Duration::from_millis(300));
    assert_eq!(c.status(), Status { initialized: true, unlocked: false, has_recovery: true });
    assert_eq!(code(c.search_patients("x", 1)), ErrorCode::Locked);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn shutdown_con_operazione_bloccata_chiude_comunque_e_segnala() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let _op = c.begin_op();
    assert_eq!(code(c.shutdown(Duration::from_millis(50))), ErrorCode::Internal);
    assert!(c.lock_session().is_none());
    fs::remove_dir_all(dir).ok();
}

#[test]
fn lock_segnala_lo_snapshot_fallito_ma_blocca() {
    let dir = tmpdir();
    // la "cartella" di snapshot è un file: create_dir_all fallisce
    let bad = dir.join("non-una-cartella");
    fs::write(&bad, b"x").unwrap();
    let c = AppCore::new(&dir.join("vault"), &dir.join("g.db"), Duration::from_secs(600))
        .unwrap()
        .with_kdf_params(KdfParams { m_kib: 8, t: 2, p: 1 })
        .with_snapshot_dir(&bad);
    c.setup_vault(PW).unwrap();
    assert_eq!(code(c.lock()), ErrorCode::IoError);
    assert!(c.lock_session().is_none());
    assert!(!c.lock().unwrap());
    fs::remove_dir_all(dir).ok();
}

#[test]
fn viewer_rispetta_il_limite() {
    let dir = tmpdir();
    let c = AppCore::new(&dir.join("vault"), &dir.join("g.db"), Duration::from_secs(600))
        .unwrap()
        .with_kdf_params(KdfParams { m_kib: 8, t: 2, p: 1 })
        .with_viewer_limit(1000);
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let (small, big) = (dir.join("piccolo.jpg"), dir.join("grande.stl"));
    fs::write(&small, data(900)).unwrap();
    fs::write(&big, data(5000)).unwrap();
    c.upload_documents(&pid, &items(&[s(&small), s(&big)], "Scan 3D"), |_, _| {}).unwrap();
    for d in c.list_documents(&pid, None).unwrap() {
        if d.size_bytes == 5000 {
            assert_eq!(code(c.open_document(&d.id)), ErrorCode::TooLarge);
        } else {
            assert!(c.open_document(&d.id).is_ok());
        }
    }
    fs::remove_dir_all(dir).ok();
}

#[test]
fn export_valida_la_destinazione() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let f = dir.join("a.jpg");
    fs::write(&f, data(500)).unwrap();
    c.upload_documents(&pid, &items(&[s(&f)], "Altro"), |_, _| {}).unwrap();

    let out = outdir(&dir);
    assert_eq!(code(c.export_patient_zip(&pid, &out.join("a.txt"))), ErrorCode::InvalidInput);
    assert_eq!(code(c.export_patient_zip(&pid, &out.join("manca/a.zip"))), ErrorCode::InvalidInput);
    // tutta la cartella dei dati è vietata, non solo il vault: finirebbe nel backup notturno
    fs::create_dir_all(dir.join("logs")).unwrap();
    fs::create_dir_all(dir.join("backup-staging")).unwrap();
    for inside in [
        dir.join("a.zip"),
        dir.join("vault").join("a.zip"),
        dir.join("vault").join("tmp").join("a.zip"),
        dir.join("logs").join("a.zip"),
        dir.join("backup-staging").join("a.zip"),
        dir.join("vault").join("..").join("a.zip"),
    ] {
        assert_eq!(code(c.export_patient_zip(&pid, &inside)), ErrorCode::InvalidInput, "{inside:?}");
        assert!(!inside.exists());
    }
    assert_eq!(code(c.export_document(&c.list_documents(&pid, None).unwrap()[0].id, &dir.join("logs").join("a.jpg"))), ErrorCode::InvalidInput);
    assert_eq!(code(c.export_logs(&dir.join("backup-staging").join("x.zip"))), ErrorCode::InvalidInput);
    // nemmeno dentro una cartella del backup notturno (anche su un altro disco, in qualsiasi
    // maiuscolo): un file in chiaro starebbe accanto alle copie cifrate
    let backup = out.join("MedNagement-backup");
    fs::create_dir_all(backup.join("vault")).unwrap();
    fs::create_dir_all(out.join("altro").join("mednagement-backup").join("storico")).unwrap();
    for inside in [
        backup.join("a.zip"),
        backup.join("vault").join("a.zip"),
        out.join("altro").join("mednagement-backup").join("storico").join("a.zip"),
    ] {
        assert_eq!(code(c.export_patient_zip(&pid, &inside)), ErrorCode::InvalidInput, "{inside:?}");
        assert!(!inside.exists());
    }
    assert_eq!(code(c.export_document(&c.list_documents(&pid, None).unwrap()[0].id, &backup.join("a.jpg"))), ErrorCode::InvalidInput);
    assert_eq!(code(c.export_audit_csv(&backup.join("registro.csv"), None, None)), ErrorCode::InvalidInput);
    // una cartella che solo le somiglia va bene
    fs::create_dir_all(out.join("MedNagement-backup-vecchio")).unwrap();
    assert!(c.export_patient_zip(&pid, &out.join("MedNagement-backup-vecchio").join("a.zip")).is_ok());
    let ok = out.join("export.ZIP");
    assert!(c.export_patient_zip(&pid, &ok).is_ok());
    assert_eq!(code(c.export_patient_zip(&pid, &ok)), ErrorCode::AlreadyExists);
    fs::remove_dir_all(dir).ok();
    fs::remove_dir_all(out).ok();
}

#[test]
fn cestino_ripristino_e_riassegnazione_via_comandi() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let a = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let b = c.create_patient(&PatientFields::new("Luca", "Bianchi", "1975-01-02", None)).unwrap();
    let f = dir.join("a.jpg");
    fs::write(&f, data(300)).unwrap();
    c.upload_documents(&a, &items(&[s(&f)], "Altro"), |_, _| {}).unwrap();
    let id = c.list_documents(&a, None).unwrap()[0].id.clone();

    c.reassign_document(&id, &b).unwrap();
    assert_eq!(c.list_documents(&a, None).unwrap().len(), 0);
    c.delete_document(&id).unwrap();
    c.delete_patient(&a).unwrap();
    let t = c.list_trash().unwrap();
    assert_eq!((t.patients.len(), t.documents.len()), (1, 1));
    assert_eq!(code(c.restore_document("00000000-0000-0000-0000-000000000000")), ErrorCode::NotFound);
    c.restore_document(&id).unwrap();
    c.restore_patient(&a).unwrap();
    assert!(c.list_trash().unwrap().documents.is_empty());
    fs::remove_dir_all(dir).ok();
}

#[test]
fn manutenzione_non_svuota_mai_il_cestino() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let f = dir.join("a.jpg");
    fs::write(&f, data(300)).unwrap();
    c.upload_documents(&pid, &items(&[s(&f)], "Altro"), |_, _| {}).unwrap();
    let id = c.list_documents(&pid, None).unwrap()[0].id.clone();
    c.delete_document(&id).unwrap();

    // anche dopo anni nel cestino, solo l'utente lo elimina (con la password)
    let keys = c.storage.unlock(PW).unwrap();
    let db = Db::open(&c.db_path, &keys, "t").unwrap();
    db.conn()
        .execute("UPDATE documents SET deleted_at = strftime('%Y-%m-%dT%H:%M:%fZ','now','-4000 days')", [])
        .unwrap();
    drop(db);
    assert_eq!(c.maintenance().unwrap(), MaintenanceReport::default());
    assert!(dir.join("vault").join(format!("{id}.enc")).exists());
    assert_eq!(c.list_trash().unwrap().documents.len(), 1);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn snapshot_e_checkpoint_alla_chiusura_della_sessione() {
    let dir = tmpdir();
    let staging = dir.join("staging");
    let c = AppCore::new(&dir.join("vault"), &dir.join("g.db"), Duration::from_secs(600))
        .unwrap()
        .with_kdf_params(KdfParams { m_kib: 8, t: 2, p: 1 })
        .with_snapshot_dir(&staging);
    c.setup_vault(PW).unwrap();
    c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    c.snapshot_db().unwrap(); // periodico
    assert!(staging.join("gestionale.db").exists());
    assert!(dir.join("vault").join("audit.checkpoint").exists());
    c.create_patient(&PatientFields::new("Luca", "Bianchi", "1975-01-02", None)).unwrap();
    c.lock().unwrap(); // chiusura: snapshot aggiornato (sostituisce il precedente) e checkpoint
    assert!(!staging.join("gestionale.db.new").exists());
    assert!(dir.join("vault").join("audit.checkpoint").exists());

    let keys = c.storage.unlock(PW).unwrap();
    let snap = Db::open(&staging.join("gestionale.db"), &keys, "t").unwrap();
    assert_eq!(snap.search_patients("bianchi", 5).unwrap().len(), 1); // contiene anche l'ultima modifica
    assert!(!fs::read(staging.join("gestionale.db")).unwrap().starts_with(b"SQLite format 3")); // cifrato
    assert!(c.snapshot_db().is_err()); // bloccato
    fs::remove_dir_all(dir).ok();
}

#[test]
fn troncamento_del_registro_accessi_segnalato_allo_sblocco() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    c.lock().unwrap(); // scrive il checkpoint
    let keys = c.storage.unlock(PW).unwrap();
    {
        let db = Db::open(&c.db_path, &keys, "t").unwrap();
        db.conn()
            .execute_batch(
                "DROP TRIGGER audit_no_update; DROP TRIGGER audit_no_delete;
                 DELETE FROM audit_log WHERE id = (SELECT max(id) FROM audit_log);",
            )
            .unwrap();
    }
    let info = c.unlock(PW).unwrap();
    assert!(!info.audit_ok);
    assert!(info.audit_message.is_some());
    assert!(c.search_patients("ross", 5).is_ok()); // l'accesso resta possibile: è un avviso
    fs::remove_dir_all(dir).ok();
}

#[test]
fn errori_serializzati_senza_dettagli_interni() {
    let e = CommandError::from(CryptoError::WrongPasswordOrCorrupted);
    let j = serde_json::to_value(&e).unwrap();
    assert_eq!(j["code"], "WRONG_PASSWORD");
    assert!(j.get("detail").is_none());

    let e = CommandError::from(DbError::DuplicateFiscalCode { existing_id: "abc".into() });
    let j = serde_json::to_value(&e).unwrap();
    assert_eq!((j["code"].as_str(), j["detail"].as_str()), (Some("DUPLICATE_FISCAL_CODE"), Some("abc")));

    // un errore di SQLite non espone il testo originale (tabelle, query)
    let e = CommandError::from(DbError::Sqlite(rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error::new(1),
        Some("UNIQUE constraint failed: patients.fiscal_code".into()),
    )));
    let text = serde_json::to_string(&e).unwrap();
    assert!(!text.contains("patients") && !text.contains("UNIQUE"));
    for c in [ErrorCode::TooManyAttempts, ErrorCode::DbMissing, ErrorCode::AuditTampered] {
        assert!(serde_json::to_string(&c).unwrap().chars().all(|ch| ch == '"' || ch == '_' || ch.is_ascii_uppercase()));
    }
    let dto = serde_json::to_value(&Status { initialized: true, unlocked: false, has_recovery: true }).unwrap();
    assert_eq!(dto["initialized"], true); // camelCase per il frontend
    let up = serde_json::to_value(&UploadedDto { id: "1".into(), name: "a".into() }).unwrap();
    assert!(up.get("id").is_some());
}

#[test]
fn mime_e_file_ignorati() {
    assert_eq!(mime_for("RX.JPG"), "image/jpeg");
    assert_eq!(mime_for("scan.stl"), "model/stl");
    assert_eq!(mime_for("senza_estensione"), "application/octet-stream");
    assert!(is_ignored_child(".DS_Store") && is_ignored_child("THUMBS.DB") && is_ignored_child("desktop.ini"));
    assert!(!is_ignored_child("rx.jpg"));
}

#[test]
fn view_patient_registrato_una_volta_per_intervallo_e_sessione() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    for _ in 0..5 {
        c.get_patient(&pid).unwrap(); // re-render della scheda
    }
    assert_eq!(count(&audit_actions(&c), "VIEW_PATIENT"), 1);
    // nuova sessione: la prima apertura si registra di nuovo
    c.lock().unwrap();
    c.unlock(PW).unwrap();
    c.get_patient(&pid).unwrap();
    assert_eq!(count(&audit_actions(&c), "VIEW_PATIENT"), 2);
    fs::remove_dir_all(dir).ok();

    // intervallo nullo: ogni apertura viene registrata
    let dir = tmpdir();
    let c = AppCore::new(&dir.join("vault"), &dir.join("g.db"), Duration::from_secs(600))
        .unwrap()
        .with_kdf_params(KdfParams { m_kib: 8, t: 2, p: 1 })
        .with_view_audit_interval(Duration::ZERO);
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    c.get_patient(&pid).unwrap();
    c.get_patient(&pid).unwrap();
    assert_eq!(count(&audit_actions(&c), "VIEW_PATIENT"), 2);
    assert_eq!(code(c.get_patient("non-esiste")), ErrorCode::NotFound);
    assert_eq!(count(&audit_actions(&c), "VIEW_PATIENT"), 2);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn checkpoint_scritto_alla_creazione_e_assenza_segnalata() {
    let (dir, c) = core();
    let info = c.setup_vault(PW).unwrap();
    assert!(info.audit_ok);
    assert!(c.checkpoint_path().exists());
    c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    c.lock().unwrap();
    assert_eq!(c.unlock(PW).unwrap(), UnlockInfo::ok());
    c.lock().unwrap();

    fs::remove_file(c.checkpoint_path()).unwrap(); // per nascondere un troncamento
    let info = c.unlock(PW).unwrap();
    assert!(!info.audit_ok);
    assert!(info.audit_message.unwrap().contains("mancante"));
    fs::remove_dir_all(dir).ok();
}

fn read_csv(p: &Path) -> String {
    let b = fs::read(p).unwrap();
    assert_eq!(&b[..3], "\u{feff}".as_bytes(), "BOM UTF-8");
    String::from_utf8(b[3..].to_vec()).unwrap()
}

#[test]
fn export_audit_csv_contenuto_filtri_e_registrazione() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", Some("RSSMRA80E12A944X"))).unwrap();
    c.get_patient(&pid).unwrap();

    let od = outdir(&dir);
    let out = od.join("registro.csv");
    let r = c.export_audit_csv(&out, None, None).unwrap();
    assert_eq!(r.rows, 2); // il CSV non contiene la propria riga EXPORT_AUDIT...
    assert!(r.audit_ok); // ...ma la verifica riportata la include
    let text = read_csv(&out);
    let lines: Vec<&str> = text.split("\r\n").filter(|l| !l.is_empty()).collect();
    assert_eq!(lines[0], "id;timestamp_utc;ora_locale;actor;action;target_id;details;prev_hash;row_hash");
    assert_eq!(lines.len(), 3);
    assert!(lines[1].starts_with("1;") && lines[1].contains(";admin;CREATE_PATIENT;") && lines[1].contains(&pid));
    assert!(lines[2].contains(";VIEW_PATIENT;"));
    for pii in ["Mario", "Rossi", "RSSMRA80E12A944X"] {
        assert!(!text.contains(pii), "{pii} nel CSV");
    }
    // l'export stesso è registrato, con il numero di righe
    let actions = audit_actions(&c);
    assert_eq!(actions.last().map(String::as_str), Some("EXPORT_AUDIT"));

    // non sovrascrive, controlla estensione, cartella e vault
    assert_eq!(code(c.export_audit_csv(&out, None, None)), ErrorCode::AlreadyExists);
    assert_eq!(code(c.export_audit_csv(&od.join("registro.txt"), None, None)), ErrorCode::InvalidInput);
    assert_eq!(code(c.export_audit_csv(&od.join("manca").join("r.csv"), None, None)), ErrorCode::InvalidInput);
    assert_eq!(code(c.export_audit_csv(&dir.join("vault").join("r.csv"), None, None)), ErrorCode::InvalidInput);
    assert_eq!(code(c.export_audit_csv(&dir.join("r.csv"), None, None)), ErrorCode::InvalidInput);
    assert_eq!(code(c.export_audit_csv(&od.join("d.csv"), Some("2026-13-01"), None)), ErrorCode::InvalidInput);
    assert!(!od.join("d.csv").exists());

    // filtro per data: nessuna riga nel futuro, ma il file (solo intestazione) si crea
    let fut = od.join("futuro.csv");
    assert_eq!(c.export_audit_csv(&fut, Some("2100-01-01"), None).unwrap().rows, 0);
    assert_eq!(read_csv(&fut).split("\r\n").filter(|l| !l.is_empty()).count(), 1);

    c.lock().unwrap();
    assert_eq!(code(c.export_audit_csv(&od.join("x.csv"), None, None)), ErrorCode::Locked);
    fs::remove_dir_all(dir).ok();
    fs::remove_dir_all(od).ok();
}

#[test]
fn csv_field_quota_e_neutralizza_formule() {
    assert_eq!(audit::csv_field("semplice"), "semplice");
    assert_eq!(audit::csv_field("a;b"), "\"a;b\"");
    assert_eq!(audit::csv_field("di \"lui\""), "\"di \"\"lui\"\"\"");
    assert_eq!(audit::csv_field("=SOMMA(A1)"), "'=SOMMA(A1)");
    assert_eq!(audit::csv_field("-1"), "'-1");
    assert_eq!(audit::csv_field("riga\nnuova"), "\"riga\nnuova\"");
}

#[test]
fn i_tentativi_falliti_sopravvivono_al_riavvio() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    c.lock().unwrap();
    for _ in 0..5 {
        assert_eq!(code(c.unlock("sbagliata sbagliata")), ErrorCode::WrongPassword);
    }
    drop(c);
    // "riavvio" dell'app: stesso vault, nuovo AppCore
    let c = AppCore::new(&dir.join("vault"), &dir.join("gestionale.db"), Duration::from_secs(600))
        .unwrap()
        .with_kdf_params(KdfParams { m_kib: 8, t: 2, p: 1 });
    assert_eq!(code(c.unlock(PW)), ErrorCode::TooManyAttempts);
    // file illeggibile: nessun blocco (il limite non deve impedire l'accesso per un file rotto)
    fs::write(dir.join("vault").join(THROTTLE_FILE), b"spazzatura").unwrap();
    let c = AppCore::new(&dir.join("vault"), &dir.join("gestionale.db"), Duration::from_secs(600))
        .unwrap()
        .with_kdf_params(KdfParams { m_kib: 8, t: 2, p: 1 });
    // due errori (sotto la soglia) e poi lo sblocco riuscito: lo stato salvato torna a zero
    for _ in 0..2 {
        assert_eq!(code(c.unlock("sbagliata sbagliata")), ErrorCode::WrongPassword);
    }
    assert!(fs::read_to_string(dir.join("vault").join(THROTTLE_FILE)).unwrap().starts_with("2:"));
    c.unlock(PW).unwrap();
    assert_eq!(fs::read_to_string(dir.join("vault").join(THROTTLE_FILE)).unwrap(), "0:0");
    fs::remove_dir_all(dir).ok();
}

#[test]
fn una_sessione_nuova_non_raccoglie_i_risultati_della_vecchia() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let (keys, epoch) = c.op_session().unwrap();
    assert!(c.still_current(epoch));
    c.lock().unwrap();
    assert!(!c.still_current(epoch));
    c.unlock(PW).unwrap(); // stessa password, ma è un'altra sessione
    assert!(!c.still_current(epoch));

    // upload partito nella vecchia sessione: si ferma al primo controllo, senza lasciare nulla
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let f = dir.join("scan.stl");
    fs::write(&f, data(3000)).unwrap();
    let db = c.heavy_db(&keys).unwrap();
    let mut budget = MAX_UPLOAD_BATCH_BYTES;
    let e = c.upload_one(&db, &keys, &pid, &f, "scan.stl", "Scan 3D", epoch, &mut budget).unwrap_err();
    assert_eq!(e.code, ErrorCode::Locked);
    assert!(c.list_documents(&pid, None).unwrap().is_empty());

    // tetto sui byte letti davvero: il file "cresce" oltre il budget rimasto
    let (_, now) = c.op_session().unwrap();
    let mut budget = 1000;
    let e = c.upload_one(&db, &keys, &pid, &f, "scan.stl", "Scan 3D", now, &mut budget).unwrap_err();
    assert_eq!(e.code, ErrorCode::TooLarge);
    assert!(c.list_documents(&pid, None).unwrap().is_empty());
    let enc = fs::read_dir(dir.join("vault")).unwrap().filter(|e| {
        e.as_ref().unwrap().file_name().to_string_lossy().ends_with(".enc")
    });
    assert_eq!(enc.count(), 0);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn ciclo_completo_backup_e_ripristino() {
    let dir = tmpdir();
    let staging = dir.join("backup-staging");
    let c = AppCore::new(&dir.join("vault"), &dir.join("gestionale.db"), Duration::from_secs(600))
        .unwrap()
        .with_kdf_params(KdfParams { m_kib: 8, t: 2, p: 1 })
        .with_snapshot_dir(&staging);
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let f = dir.join("rx.jpg");
    fs::write(&f, data(7000)).unwrap();
    c.upload_documents(&pid, &items(&[s(&f)], "Panoramica"), |_, _| {}).unwrap();
    c.lock().unwrap(); // scrive snapshot + checkpoint dello snapshot
    // il backup notturno copia ora la cartella dello snapshot
    let snap_db = fs::read(staging.join(SNAPSHOT_DB)).unwrap();
    let snap_cp = fs::read(staging.join(SNAPSHOT_CHECKPOINT)).unwrap();

    // dopo il backup si continua a lavorare: il checkpoint di vault/ diventa più recente
    c.unlock(PW).unwrap();
    c.create_patient(&PatientFields::new("Luigi", "Verdi", "1970-01-01", None)).unwrap();
    c.lock().unwrap();
    let backup_vault = dir.join("copia-vault");
    fs::create_dir_all(&backup_vault).unwrap();
    // ...e vault/ (vault.meta e .enc non cambiano con una nuova scheda)
    for e in fs::read_dir(dir.join("vault")).unwrap() {
        let e = e.unwrap();
        if e.file_type().unwrap().is_file() {
            fs::copy(e.path(), backup_vault.join(e.file_name())).unwrap();
        }
    }

    // ripristino su una macchina nuova: vault/ dal backup, DB e checkpoint dallo snapshot
    let r = dir.join("ripristino");
    fs::create_dir_all(&r).unwrap();
    fs::rename(&backup_vault, r.join("vault")).unwrap();
    fs::write(r.join("gestionale.db"), &snap_db).unwrap();
    fs::write(r.join("vault").join("audit.checkpoint"), &snap_cp).unwrap();
    let c2 = AppCore::new(&r.join("vault"), &r.join("gestionale.db"), Duration::from_secs(600))
        .unwrap()
        .with_kdf_params(KdfParams { m_kib: 8, t: 2, p: 1 });
    let info = c2.unlock(PW).unwrap();
    assert!(info.audit_ok, "{:?}", info.audit_message);
    let hits = c2.search_patients("Rossi", 10).unwrap();
    assert_eq!(hits.len(), 1);
    let docs = c2.list_documents(&pid, None).unwrap();
    assert_eq!(docs.len(), 1);
    assert_eq!(&c2.open_document(&docs[0].id).unwrap().1[..], &data(7000)[..]);
    c2.lock().unwrap();

    // lo stesso snapshot con il checkpoint (più recente) di vault/ sembrerebbe troncato
    fs::copy(dir.join("vault").join("audit.checkpoint"), r.join("vault").join("audit.checkpoint")).unwrap();
    let info = c2.unlock(PW).unwrap();
    assert!(!info.audit_ok);
    fs::remove_dir_all(dir).ok();
}

// ── import dello storico ──

#[test]
fn nomi_cartella_e_date_dello_storico() {
    use import::{parse_folder_date, parse_folder_name};
    assert_eq!(parse_folder_date("1980-05-12").as_deref(), Some("1980-05-12"));
    assert_eq!(parse_folder_date("12-05-1980").as_deref(), Some("1980-05-12"));
    assert_eq!(parse_folder_date("12.05.1980").as_deref(), Some("1980-05-12"));
    for bad in ["1980.05.12", "12/05/1980", "1980-5-12", "ieri", ""] {
        assert_eq!(parse_folder_date(bad), None, "{bad}");
    }
    assert_eq!(
        parse_folder_name("De Luca_Maria Grazia_12-05-1980_dlcmgr80e52h501x").unwrap(),
        ("De Luca".into(), "Maria Grazia".into(), "1980-05-12".into(), Some("dlcmgr80e52h501x".into()))
    );
    assert_eq!(parse_folder_name(" Rossi _ Mario _1980-05-12").unwrap().0, "Rossi");
    for bad in ["Rossi Mario 1980-05-12", "Rossi_Mario", "_Mario_1980-05-12", "Rossi_Mario_12/05/80", "a_b_1980-05-12_cf_extra"] {
        assert!(parse_folder_name(bad).is_err(), "{bad}");
    }
}

/// Storico di esempio: due pazienti validi più tre cartelle/elementi da scartare.
fn storico(root: &Path) {
    let w = |rel: &str, n: usize| {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, data(n)).unwrap();
    };
    w("Rossi_Mario_1980-05-12/Panoramica/rx.jpg", 1000);
    w("Rossi_Mario_1980-05-12/endorale/dente.png", 1100); // categoria senza distinguere maiuscole
    w("Rossi_Mario_1980-05-12/referto.pdf", 1200); // fuori dalle categorie → Altro
    w("De Luca_Maria Grazia_12-05-1980/Scan 3D/arcata.stl", 1300);
    w("cartella senza formato/x.jpg", 10);
    w("Bianchi_Anna_2990-01-01/x.jpg", 10); // data nel futuro
    w("leggimi.txt", 10); // file fuori da una cartella paziente
}

fn count_rows(c: &AppCore, sql: &str) -> i64 {
    let g = c.lock_session();
    g.as_ref().unwrap().db.conn().query_row(sql, [], |r| r.get(0)).unwrap()
}

#[test]
fn anteprima_import_non_scrive_nulla() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let rossi = c.create_patient(&PatientFields::new("Mario", "ROSSI", "1980-05-12", None)).unwrap(); // già in archivio
    let root = dir.join("storico");
    storico(&root);
    let audit_before = count_rows(&c, "SELECT count(*) FROM audit_log");

    let p = c.preview_import(&root).unwrap();
    assert_eq!(p.patients.len(), 2);
    let r = p.patients.iter().find(|x| x.last_name == "Rossi").unwrap();
    assert_eq!(r.existing_id.as_deref(), Some(rossi.as_str()));
    assert_eq!((r.files, r.bytes), (3, 3300));
    let d = p.patients.iter().find(|x| x.last_name == "De Luca").unwrap();
    assert_eq!((d.first_name.as_str(), d.birth_date.as_str(), d.existing_id.as_deref()), ("Maria Grazia", "1980-05-12", None));
    assert_eq!((p.total_files, p.total_bytes), (4, 4600));
    let mut bad: Vec<&str> = p.problems.iter().map(|i| i.folder.as_str()).collect();
    bad.sort();
    assert_eq!(bad, vec!["Bianchi_Anna_2990-01-01", "cartella senza formato", "leggimi.txt"]);

    assert_eq!(count_rows(&c, "SELECT count(*) FROM patients"), 1);
    assert_eq!(count_rows(&c, "SELECT count(*) FROM audit_log"), audit_before);
    // cartelle non valide come radice
    assert_eq!(code(c.preview_import(&root.join("leggimi.txt"))), ErrorCode::InvalidInput);
    assert_eq!(code(c.preview_import(&dir.join("manca"))), ErrorCode::InvalidInput);
    assert_eq!(code(c.preview_import(&dir)), ErrorCode::InvalidInput); // contiene il vault
    fs::remove_dir_all(dir).ok();
}

#[test]
fn import_crea_abbina_categorizza_e_si_puo_rilanciare() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let rossi = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let root = dir.join("storico");
    storico(&root);

    let mut progress = Vec::new();
    let r = c.import_directory(&root, |d, t| progress.push((d, t))).unwrap();
    assert_eq!((r.patients_created, r.patients_matched, r.uploaded), (1, 1, 4));
    assert!(r.duplicates.is_empty());
    assert_eq!(r.failed.len(), 3);
    assert_eq!(progress.last(), Some(&(4, 4)));

    let tags = |pid: &str| -> Vec<(String, String)> {
        let mut v: Vec<_> = c.list_documents(pid, None).unwrap().into_iter().map(|d| (d.original_filename, d.category_tag)).collect();
        v.sort();
        v
    };
    assert_eq!(
        tags(&rossi),
        vec![
            ("dente.png".into(), "Endorale".into()),
            ("referto.pdf".into(), "Altro".into()),
            ("rx.jpg".into(), "Panoramica".into()),
        ]
    );
    let hits = c.search_patients("De Luca", 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(tags(&hits[0].id), vec![("arcata.stl".into(), "Scan 3D".into())]);
    let docs = c.list_documents(&rossi, Some("Panoramica")).unwrap();
    assert_eq!(&c.open_document(&docs[0].id).unwrap().1[..], &data(1000)[..]);

    // rilancio: nessun doppione
    let r2 = c.import_directory(&root, |_, _| {}).unwrap();
    assert_eq!((r2.patients_created, r2.patients_matched, r2.uploaded), (0, 2, 0));
    assert_eq!(r2.duplicates.len(), 4);
    assert_eq!(count_rows(&c, "SELECT count(*) FROM patients"), 2);
    assert_eq!(count_rows(&c, "SELECT count(*) FROM documents"), 4);
    // ogni scheda e ogni file sono nell'audit come nell'inserimento a mano
    assert_eq!(count_rows(&c, "SELECT count(*) FROM audit_log WHERE action = 'UPLOAD_FILE'"), 4);
    assert_eq!(count_rows(&c, "SELECT count(*) FROM audit_log WHERE action = 'CREATE_PATIENT'"), 2);
    assert!(c.lock_session().as_ref().unwrap().db.verify_audit_chain(None).is_ok());
    fs::remove_dir_all(dir).ok();
}

#[test]
fn import_rispetta_cestino_codice_fiscale_e_cartelle_doppie() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let cestinato = c.create_patient(&PatientFields::new("Anna", "Bianchi", "1990-01-01", None)).unwrap();
    c.delete_patient(&cestinato).unwrap();
    let con_cf = c.create_patient(&PatientFields::new("Luigi", "Verdi", "1970-01-01", Some("VRDLGU70A01H501Z"))).unwrap();
    let root = dir.join("storico");
    for (folder, file) in [
        ("Bianchi_Anna_1990-01-01", "a.jpg"),
        // stesso codice fiscale, nome scritto diversamente: è la stessa scheda
        ("Verdi_Gigi_01-01-1970_vrdlgu70a01h501z", "b.jpg"),
        // stessa persona in due cartelle con formati di data diversi
        ("Neri_Carla_1985-03-03", "c.jpg"),
        ("neri_carla_03.03.1985", "d.jpg"),
    ] {
        fs::create_dir_all(root.join(folder)).unwrap();
        fs::write(root.join(folder).join(file), file.as_bytes()).unwrap();
    }
    let r = c.import_directory(&root, |_, _| {}).unwrap();
    assert_eq!(r.failed.len(), 1);
    assert_eq!(r.failed[0].code, ErrorCode::PatientInTrash);
    assert_eq!((r.patients_created, r.patients_matched, r.uploaded), (1, 2, 3));
    assert_eq!(c.list_documents(&con_cf, None).unwrap().len(), 1);
    assert_eq!(c.search_patients("Neri", 10).unwrap().len(), 1);
    assert_eq!(c.list_documents(&c.search_patients("Neri", 10).unwrap()[0].id, None).unwrap().len(), 2);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn import_interrotto_dal_blocco_si_completa_rilanciandolo() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let root = dir.join("storico");
    storico(&root);
    let r = c
        .import_directory(&root, |done, _| {
            if done == 1 {
                c.lock().unwrap(); // blocco dopo il primo file
            }
        })
        .unwrap();
    assert_eq!(r.uploaded, 1);
    assert_eq!(r.failed.iter().filter(|i| i.code == ErrorCode::Locked).count(), 3);

    c.unlock(PW).unwrap();
    let r2 = c.import_directory(&root, |_, _| {}).unwrap();
    assert_eq!((r2.uploaded, r2.duplicates.len()), (3, 1));
    assert_eq!(count_rows(&c, "SELECT count(*) FROM documents"), 4);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn anteprima_di_tiff_e_dicom_in_png() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let img = image::DynamicImage::ImageLuma16(image::ImageBuffer::from_fn(20, 10, |x, _| image::Luma([x as u16 * 100])));
    let mut tiff = std::io::Cursor::new(Vec::new());
    img.write_to(&mut tiff, image::ImageFormat::Tiff).unwrap();
    let tif = dir.join("endorale 36.tif");
    fs::write(&tif, tiff.get_ref()).unwrap();
    let dcm = dir.join("rotto.dcm");
    fs::write(&dcm, data(500)).unwrap();
    let jpg = dir.join("foto.jpg");
    fs::write(&jpg, data(300)).unwrap();
    c.upload_documents(&pid, &items(&[s(&tif), s(&dcm), s(&jpg)], "Endorale"), |_, _| {}).unwrap();
    let docs = c.list_documents(&pid, None).unwrap();
    let by_name = |n: &str| docs.iter().find(|d| d.original_filename == n).unwrap().id.clone();

    let (meta, png) = c.open_document(&by_name("endorale 36.tif")).unwrap();
    assert_eq!(meta.mime_type, "image/png");
    let out = image::load_from_memory_with_format(&png, image::ImageFormat::Png).unwrap();
    assert_eq!((out.width(), out.height()), (20, 10));
    // in elenco resta un TIFF: si converte solo per l'anteprima
    assert_eq!(c.list_documents(&pid, None).unwrap().iter().find(|d| d.original_filename == "endorale 36.tif").unwrap().mime_type, "image/tiff");

    assert_eq!(code(c.open_document(&by_name("rotto.dcm"))), ErrorCode::Corrupted);
    // gli altri formati passano così come sono
    let (meta, bytes) = c.open_document(&by_name("foto.jpg")).unwrap();
    assert_eq!((meta.mime_type.as_str(), &bytes[..]), ("image/jpeg", &data(300)[..]));
    fs::remove_dir_all(dir).ok();
}

#[test]
fn di_serie_il_cestino_non_si_svuota_da_solo() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let f = dir.join("a.jpg");
    fs::write(&f, data(300)).unwrap();
    c.upload_documents(&pid, &items(&[s(&f)], "Altro"), |_, _| {}).unwrap();
    let id = c.list_documents(&pid, None).unwrap()[0].id.clone();
    c.delete_document(&id).unwrap();
    c.with_db(|db| {
        db.conn()
            .execute("UPDATE documents SET deleted_at = strftime('%Y-%m-%dT%H:%M:%fZ','now','-4000 days')", [])
            .unwrap();
        Ok(())
    })
    .unwrap();
    assert_eq!(c.maintenance().unwrap(), MaintenanceReport::default());
    assert_eq!(c.list_trash().unwrap().documents.len(), 1, "dopo 11 anni è ancora nel cestino");
    assert!(dir.join("vault").join(format!("{id}.enc")).exists());
    fs::remove_dir_all(dir).ok();
}

#[test]
fn eliminazione_manuale_dal_cestino_con_password() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let a = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let b = c.create_patient(&PatientFields::new("Anna", "Bianchi", "1975-01-02", None)).unwrap();
    let mut ids = vec![];
    for (i, p) in [&a, &a, &b, &b].iter().enumerate() {
        let f = dir.join(format!("f{i}.jpg"));
        fs::write(&f, data(200 + i)).unwrap();
        c.upload_documents(p, &items(&[s(&f)], "Altro"), |_, _| {}).unwrap();
    }
    for p in [&a, &b] {
        ids.extend(c.list_documents(p, None).unwrap().into_iter().map(|d| d.id));
    }
    let enc = |id: &str| dir.join("vault").join(format!("{id}.enc"));

    // un documento attivo non si elimina: non è nel cestino
    let r = c.purge_trash(Some(PW), &[ids[0].clone()], &[]).unwrap();
    assert_eq!((r.documents, r.skipped), (0, 0));
    assert!(enc(&ids[0]).exists());

    c.delete_document(&ids[0]).unwrap();
    c.delete_patient(&b).unwrap();
    // password sbagliata: nulla cambia
    assert_eq!(code(c.purge_trash(Some("sbagliata sbagliata"), &[ids[0].clone()], &[])), ErrorCode::WrongPassword);
    assert!(enc(&ids[0]).exists());
    assert_eq!(code(c.purge_trash(Some(PW), &[], &[])), ErrorCode::InvalidInput);
    assert_eq!(code(c.purge_trash(Some(PW), &["../x".into()], &[])), ErrorCode::InvalidInput);

    // un documento singolo
    let r = c.purge_trash(Some(PW), &[ids[0].clone()], &[]).unwrap();
    assert_eq!((r.documents, r.patients, r.failed_files), (1, 0, 0));
    assert!(!enc(&ids[0]).exists() && enc(&ids[1]).exists());

    // la scheda di un paziente si porta via i suoi documenti
    let r = c.purge_trash(Some(PW), &[], std::slice::from_ref(&b)).unwrap();
    assert_eq!((r.documents, r.patients), (2, 1));
    assert!(!enc(&ids[2]).exists() && !enc(&ids[3]).exists());
    assert_eq!(code(c.get_patient(&b)), ErrorCode::NotFound);
    let t = c.list_trash().unwrap();
    assert!(t.documents.is_empty() && t.patients.is_empty());
    assert_eq!(c.list_documents(&a, None).unwrap().len(), 1, "l'altro paziente non si tocca");

    let manual: i64 = c
        .with_db(|db| {
            Ok(db
                .conn()
                .query_row("SELECT count(*) FROM audit_log WHERE action LIKE 'PURGE_%' AND details = 'manual=1'", [], |r| r.get(0))
                .unwrap())
        })
        .unwrap();
    assert_eq!(manual, 4);
    c.lock().unwrap();
    let info = c.unlock(PW).unwrap();
    assert!(info.audit_ok, "{:?}", info.audit_message);

    c.lock().unwrap();
    assert_eq!(code(c.purge_trash(Some(PW), &[ids[1].clone()], &[])), ErrorCode::Locked);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn una_sola_manutenzione_alla_volta() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    {
        let _altra = c.maintenance_lock.lock().unwrap(); // una manutenzione già in corso
        let r = c.maintenance().unwrap();
        assert!(r.already_running);
        assert_eq!(r.quarantined_files, 0);
    }
    let r = c.maintenance().unwrap();
    assert!(!r.already_running && !r.interrupted);
    c.lock().unwrap();
    assert_eq!(code(c.maintenance()), ErrorCode::Locked);
    fs::remove_dir_all(dir).ok();
}


// ── chiave di recupero ──

#[test]
fn chiave_di_recupero_dalla_creazione_al_recupero() {
    let (dir, c) = core();
    let info = c.setup_vault(PW).unwrap();
    let key = info.recovery_key.expect("la chiave si mostra alla creazione");
    assert_eq!(key.len(), 39);
    c.confirm_recovery_key().unwrap();
    assert!(c.status().has_recovery);
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let f = dir.join("rx.jpg");
    fs::write(&f, data(3000)).unwrap();
    c.upload_documents(&pid, &items(&[s(&f)], "Panoramica"), |_, _| {}).unwrap();

    // ad archivio aperto non si usa
    assert_eq!(code(c.recover_vault(&key, "nuova password lunga")), ErrorCode::InvalidState);
    c.lock().unwrap();

    // battitura sbagliata: messaggio chiaro, non conta come tentativo
    assert_eq!(code(c.recover_vault("ABCD-1234", "nuova password lunga")), ErrorCode::InvalidInput);
    // chiave plausibile ma errata: conta
    let wrong = "0000-0000-0000-0000-0000-0000-0000-0000";
    assert_eq!(code(c.recover_vault(wrong, "nuova password lunga")), ErrorCode::WrongPassword);
    assert_eq!(code(c.recover_vault(&key, "")), ErrorCode::InvalidInput);

    // la chiave scritta a mano, in minuscolo e senza trattini, funziona
    let typed = key.to_lowercase().replace('-', " ");
    let info = c.recover_vault(&typed, "nuova password lunga").unwrap();
    assert!(info.audit_ok && info.recovery_key.is_none());
    // stessa master key: i documenti si aprono
    let docs = c.list_documents(&pid, None).unwrap();
    assert_eq!(&c.open_document(&docs[0].id).unwrap().1[..], &data(3000)[..]);
    let g = c.lock_session();
    let details: String = g.as_ref().unwrap().db.conn()
        .query_row("SELECT details FROM audit_log WHERE action = 'CHANGE_PASSWORD' ORDER BY id DESC", [], |r| r.get(0))
        .unwrap();
    assert_eq!(details, "recovery=1");
    drop(g);
    c.lock().unwrap();

    // vecchia password non più valida, nuova sì; la chiave di recupero resta valida
    assert_eq!(code(c.unlock(PW)), ErrorCode::WrongPassword);
    c.unlock("nuova password lunga").unwrap();
    fs::remove_dir_all(dir).ok();
}

#[test]
fn recupero_con_database_illeggibile_non_cambia_la_password() {
    let (dir, c) = core();
    let key = c.setup_vault(PW).unwrap().recovery_key.unwrap();
    c.confirm_recovery_key().unwrap();
    c.lock().unwrap();
    let meta = fs::read(c.vault_dir.join("vault.meta")).unwrap();
    let good = fs::read(&c.db_path).unwrap();
    fs::write(&c.db_path, vec![7u8; good.len()]).unwrap();
    assert!(c.recover_vault(&key, "nuova password lunga").is_err());
    assert_eq!(fs::read(c.vault_dir.join("vault.meta")).unwrap(), meta);
    // rimesso il database, vale ancora la password di prima
    fs::write(&c.db_path, good).unwrap();
    c.unlock(PW).unwrap();
    fs::remove_dir_all(dir).ok();
}

#[test]
fn rigenerare_la_chiave_invalida_la_precedente() {
    let (dir, c) = core();
    let old = c.setup_vault(PW).unwrap().recovery_key.unwrap();
    c.confirm_recovery_key().unwrap();
    assert_eq!(code(c.regenerate_recovery_key("password sbagliata")), ErrorCode::WrongPassword);
    let new = c.regenerate_recovery_key(PW).unwrap();
    assert_ne!(old, new);
    c.confirm_recovery_key().unwrap();
    assert_eq!(code(c.confirm_recovery_key()), ErrorCode::InvalidState); // niente più da confermare
    assert_eq!(count(&audit_actions(&c), "CHANGE_PASSWORD"), 1); // si registra la conferma, non la richiesta
    c.lock().unwrap();
    assert_eq!(code(c.recover_vault(&old, "altra password lunga")), ErrorCode::WrongPassword);
    c.recover_vault(&new, "altra password lunga").unwrap();
    // bloccato: niente rigenerazione
    c.lock().unwrap();
    assert_eq!(code(c.regenerate_recovery_key("altra password lunga")), ErrorCode::Locked);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn archivio_senza_chiave_di_recupero() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    c.confirm_recovery_key().unwrap();
    c.lock().unwrap();
    fs::remove_file(dir.join("vault").join("vault.recovery")).unwrap(); // archivio "vecchio"
    assert!(!c.status().has_recovery);
    assert_eq!(code(c.recover_vault("0000-0000-0000-0000-0000-0000-0000-0000", "nuova password lunga")), ErrorCode::NotFound);
    // dopo lo sblocco si può creare dalle Impostazioni
    c.unlock(PW).unwrap();
    c.regenerate_recovery_key(PW).unwrap();
    assert!(!c.status().has_recovery);
    c.confirm_recovery_key().unwrap();
    assert!(c.status().has_recovery);
    fs::remove_dir_all(dir).ok();
}

/// Bloccato con la chiave nuova a schermo: vale ancora il foglio vecchio e quella mostrata è
/// carta straccia, anche dopo aver riaperto.
#[test]
fn blocco_prima_di_confermare_la_chiave_di_recupero() {
    let (dir, c) = core();
    let file = dir.join("vault").join("vault.recovery");
    // alla creazione: nessuna chiave valida, e l'app lo sa
    let first = c.setup_vault(PW).unwrap().recovery_key.unwrap();
    c.lock().unwrap();
    assert!(!c.status().has_recovery && !file.exists());
    assert_eq!(code(c.recover_vault(&first, PW)), ErrorCode::NotFound);
    c.unlock(PW).unwrap();
    assert_eq!(code(c.confirm_recovery_key()), ErrorCode::InvalidState);

    let old = c.regenerate_recovery_key(PW).unwrap();
    c.confirm_recovery_key().unwrap();
    let on_disk = fs::read(&file).unwrap();
    let locks: [&dyn Fn(); 2] = [
        &|| assert!(c.lock().unwrap()),
        // inattività: scade e basta, chi se ne accorge è il comando dopo
        &|| {
            c.keystore.set_idle_timeout(Duration::from_millis(1));
            std::thread::sleep(Duration::from_millis(20));
        },
    ];
    for lock in locks {
        let shown = c.regenerate_recovery_key(PW).unwrap();
        lock();
        assert_eq!(code(c.confirm_recovery_key()), ErrorCode::Locked);
        assert!(c.pending_recovery().is_none());
        c.keystore.set_idle_timeout(Duration::from_secs(600));
        c.unlock(PW).unwrap();
        assert_eq!(code(c.confirm_recovery_key()), ErrorCode::InvalidState); // non si recupera dopo
        c.lock().unwrap();
        assert_eq!(fs::read(&file).unwrap(), on_disk);
        assert_eq!(code(c.recover_vault(&shown, PW)), ErrorCode::WrongPassword);
        c.recover_vault(&old, PW).unwrap();
    }
    // una chiave chiesta due volte: vale solo l'ultima mostrata
    let a = c.regenerate_recovery_key(PW).unwrap();
    let b = c.regenerate_recovery_key(PW).unwrap();
    c.confirm_recovery_key().unwrap();
    c.lock().unwrap();
    assert_eq!(code(c.recover_vault(&a, PW)), ErrorCode::WrongPassword);
    c.recover_vault(&b, PW).unwrap();
    fs::remove_dir_all(dir).ok();
}

/// Il processo muore con la chiave nuova a schermo: sul disco c'è ancora solo la vecchia.
#[test]
fn chiusura_improvvisa_prima_di_confermare_la_chiave() {
    let (dir, c) = core();
    let old = c.setup_vault(PW).unwrap().recovery_key.unwrap();
    c.confirm_recovery_key().unwrap();
    c.regenerate_recovery_key(PW).unwrap();
    drop(c); // senza lock()
    let c = AppCore::new(&dir.join("vault"), &dir.join("gestionale.db"), Duration::from_secs(600)).unwrap().with_kdf_params(KdfParams { m_kib: 8, t: 2, p: 1 });
    c.recover_vault(&old, PW).unwrap();
    assert_eq!(code(c.confirm_recovery_key()), ErrorCode::InvalidState);
    fs::remove_dir_all(dir).ok();
}

// ── impostazioni ──

#[test]
fn preferenze_validate_e_applicate_subito() {
    let (dir, c) = core();
    assert_eq!(c.get_preferences(), Preferences::default());
    assert_eq!(c.get_preferences().idle_timeout_minutes, 15);
    // ad archivio bloccato non si cambiano
    let p = Preferences {
        idle_timeout_minutes: 5,
        font_scale: FontScale::Large,
        check_updates_on_start: false,
        theme: Theme::Dark,
        studio_name: String::new(),
        patient_tab: PatientTab::Documents,
        lock_on_session_events: false,
        animations: false,
        auto_hide_bar: false,
        agenda: false,
        opening_hours: OpeningHours { open: 8 * 60, close: 13 * 60, break_start: None, break_end: None },
    };
    assert_eq!(code(c.set_preferences(p.clone())), ErrorCode::Locked);
    c.setup_vault(PW).unwrap();
    assert_eq!(c.set_preferences(p.clone()).unwrap(), p);
    assert_eq!(c.keystore.idle_timeout(), Duration::from_secs(5 * 60));
    assert_eq!(c.get_preferences(), p);
    // solo le scelte offerte
    let bad = Preferences { idle_timeout_minutes: 7, ..Preferences::default() };
    assert_eq!(code(c.set_preferences(bad)), ErrorCode::InvalidInput);
    // orario dello studio: chiusura dopo l'apertura, pausa in mezzo e completa
    let hours = |open, close, break_start, break_end| OpeningHours { open, close, break_start, break_end };
    for bad in [hours(600, 600, None, None), hours(540, 1500, None, None), hours(540, 1140, Some(780), None), hours(540, 1140, Some(1100), Some(1200))] {
        let p = Preferences { opening_hours: bad, ..Preferences::default() };
        assert_eq!(code(c.set_preferences(p)), ErrorCode::InvalidInput, "{bad:?}");
    }
    fs::write(dir.join(PREFERENCES_FILE), r#"{"theme": "dark", "openingHours": {"open": 900, "close": 100, "breakStart": null, "breakEnd": null}}"#).unwrap();
    assert_eq!(c.get_preferences().opening_hours, OpeningHours::default());
    assert_eq!(c.get_preferences().theme, Theme::Dark, "un orario sbagliato non azzera il resto");
    // file illeggibile: valori di serie, ma il blocco resta quello scelto
    fs::write(dir.join(PREFERENCES_FILE), "non è json").unwrap();
    assert_eq!(c.get_preferences(), Preferences { idle_timeout_minutes: 5, lock_on_session_events: false, ..Preferences::default() });
    fs::remove_dir_all(dir).ok();
}

/// `AppCore` come all'avvio dell'app, sullo stesso archivio.
fn restarted(dir: &Path) -> AppCore {
    AppCore::new(&dir.join("vault"), &dir.join("gestionale.db"), Duration::from_secs(900)).unwrap().with_saved_preferences()
}

#[test]
fn il_file_delle_preferenze_non_toglie_il_blocco_automatico() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    c.set_preferences(Preferences { idle_timeout_minutes: 10, ..Preferences::default() }).unwrap();
    c.lock().unwrap();
    fs::write(dir.join(PREFERENCES_FILE), br#"{"idleTimeoutMinutes": 0, "lockOnSessionEvents": false, "theme": "dark"}"#).unwrap();
    let c = restarted(&dir);
    c.unlock(PW).unwrap();
    assert_eq!(c.keystore.idle_timeout(), Duration::from_secs(10 * 60));
    assert!(c.locks_on_session_events());
    let p = c.get_preferences();
    assert_eq!((p.idle_timeout_minutes, p.lock_on_session_events, p.theme), (10, true, Theme::Dark));
    // salvare un'altra voce non riprende dal file quelle del blocco
    c.set_preferences(Preferences { theme: Theme::Light, ..p }).unwrap();
    assert_eq!(c.keystore.idle_timeout(), Duration::from_secs(10 * 60));
    fs::remove_dir_all(dir).ok();
}

#[test]
fn blocco_automatico_di_un_archivio_precedente_preso_dal_file_una_volta_sola() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap(); // `core()` non passa da `with_saved_preferences`: niente nel database
    c.lock().unwrap();
    fs::write(dir.join(PREFERENCES_FILE), br#"{"idleTimeoutMinutes": 30, "lockOnSessionEvents": false}"#).unwrap();
    let c = restarted(&dir);
    c.unlock(PW).unwrap();
    assert_eq!((c.keystore.idle_timeout(), c.locks_on_session_events()), (Duration::from_secs(30 * 60), false));
    c.lock().unwrap();
    fs::write(dir.join(PREFERENCES_FILE), br#"{"idleTimeoutMinutes": 0}"#).unwrap();
    let c = restarted(&dir);
    c.unlock(PW).unwrap();
    assert_eq!(c.keystore.idle_timeout(), Duration::from_secs(30 * 60));
    fs::remove_dir_all(dir).ok();
}

#[test]
fn qualunque_password_purche_non_vuota() {
    let (dir, c) = core();
    assert_eq!(code(c.setup_vault("")), ErrorCode::InvalidInput);
    assert!(!c.status().initialized);
    let key = c.setup_vault("1234").unwrap().recovery_key.unwrap();
    c.confirm_recovery_key().unwrap();
    assert_eq!(code(c.change_password("1234", "")), ErrorCode::InvalidInput);
    c.change_password("1234", "a").unwrap();
    c.lock().unwrap();
    assert_eq!(code(c.recover_vault(&key, "")), ErrorCode::InvalidInput);
    c.unlock("a").unwrap();
    fs::remove_dir_all(dir).ok();
}

#[test]
fn orientamento_e_stampa_di_un_documento() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let f = dir.join("rx.jpg");
    fs::write(&f, data(100)).unwrap();
    c.upload_documents(&pid, &items(&[s(&f)], "Panoramica"), |_, _| {}).unwrap();
    let doc = c.list_documents(&pid, None).unwrap().remove(0);
    assert_eq!(doc.rotation, 0);
    let rows = || c.with_db(|d| d.verify_audit_chain(None)).unwrap();
    let before = rows();
    c.set_document_rotation(&doc.id, 90).unwrap();
    c.set_document_rotation(&doc.id, 90).unwrap();
    assert_eq!(rows(), before + 1, "lo stesso orientamento non è una modifica");
    assert_eq!(code(c.set_document_rotation(&doc.id, 45)), ErrorCode::InvalidInput);
    assert_eq!(code(c.set_document_rotation("nessuno", 90)), ErrorCode::NotFound);
    c.lock().unwrap();
    assert_eq!(code(c.record_document_print(&doc.id)), ErrorCode::Locked);
    c.unlock(PW).unwrap();
    assert_eq!(c.list_documents(&pid, None).unwrap()[0].rotation, 90, "resta dopo il blocco");
    // la stampa lascia la sua riga
    let before = rows();
    c.record_document_print(&doc.id).unwrap();
    assert_eq!(rows(), before + 1);
    // nel cestino: né l'una né l'altra
    c.delete_document(&doc.id).unwrap();
    assert_eq!(code(c.set_document_rotation(&doc.id, 0)), ErrorCode::InvalidState);
    assert_eq!(code(c.record_document_print(&doc.id)), ErrorCode::InvalidState);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn registro_di_sblocchi_e_password_errate() {
    let (dir, c) = core();
    let key = c.setup_vault(PW).unwrap().recovery_key.unwrap();
    c.confirm_recovery_key().unwrap();
    assert_eq!(code(c.change_password("sbagliata", "altra")), ErrorCode::WrongPassword);
    assert_eq!(audit_details(&c, "PASSWORD_FAILED"), ["attempts=1;unlocked=1"], "ad archivio aperto si scrive subito");
    c.lock().unwrap();
    assert_eq!(code(c.unlock("sbagliata")), ErrorCode::WrongPassword);
    drop(c);
    let c = restarted(&dir); // gli errori in sospeso restano anche riavviando
    assert_eq!(code(c.unlock("sbagliata")), ErrorCode::WrongPassword);
    assert!(c.unlock(PW).unwrap().audit_ok);
    let failed = audit_details(&c, "PASSWORD_FAILED");
    assert_eq!(failed.len(), 2);
    assert!(failed[1].starts_with("attempts=2;last=20"), "{failed:?}");
    assert_eq!(audit_details(&c, "UNLOCK"), [""]);
    c.lock().unwrap();
    c.recover_vault(&key, PW).unwrap();
    assert_eq!(audit_details(&c, "UNLOCK"), ["", "recovery=1"]);
    assert_eq!(audit_details(&c, "PASSWORD_FAILED").len(), 2, "annotati una volta sola");
    assert!(c.verify_audit_now().unwrap().ok);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn registro_delle_impostazioni_di_sicurezza() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let p = c.get_preferences();
    c.set_preferences(Preferences { idle_timeout_minutes: 0, ..p.clone() }).unwrap();
    c.set_preferences(Preferences { idle_timeout_minutes: 0, studio_name: "Studio".into(), ..p }).unwrap();
    c.set_trash_settings(PW, Some(30), false).unwrap();
    c.set_trash_settings(PW, Some(30), false).unwrap();
    assert_eq!(
        audit_details(&c, "UPDATE_SETTINGS"),
        ["idle_minutes=0;lock_on_session=1", "trash_days=30;trash_password=0"],
        "solo i cambiamenti, e solo quelli di sicurezza"
    );
    fs::remove_dir_all(dir).ok();
}

#[test]
fn registro_del_ripristino_nell_archivio_ripristinato() {
    let (mine, m) = core();
    m.setup_vault(PW).unwrap();
    m.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    m.lock().unwrap();
    let (dir, c) = core();
    c.verify_backup(&mine, PW).unwrap();
    c.restore_backup(&mine, PW).unwrap();
    assert!(c.unlock(PW).unwrap().audit_ok);
    assert_eq!(audit_details(&c, "RESTORE_ARCHIVE"), ["patients=1;documents=0"]);
    assert_eq!(audit_details(&c, "UNLOCK").len(), 1, "l'apertura di prova non conta");
    m.unlock(PW).unwrap();
    assert!(audit_details(&m, "RESTORE_ARCHIVE").is_empty(), "la copia di partenza non cambia");
    fs::remove_dir_all(mine).ok();
    fs::remove_dir_all(dir).ok();
}

#[test]
fn una_copia_propria_non_azzera_i_tentativi() {
    let (mine, m) = core();
    m.setup_vault("password di chi attacca").unwrap();
    m.lock().unwrap();
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    c.lock().unwrap();
    for i in 0..4 {
        assert_eq!(code(c.unlock(&format!("tentativo numero {i}"))), ErrorCode::WrongPassword);
    }
    c.verify_backup(&mine, "password di chi attacca").unwrap();
    assert_eq!(code(c.unlock("quinto tentativo")), ErrorCode::WrongPassword);
    assert_eq!(code(c.unlock(PW)), ErrorCode::TooManyAttempts);
    fs::remove_dir_all(mine).ok();
    fs::remove_dir_all(dir).ok();
}

#[test]
fn i_tentativi_restano_contati_dopo_un_ripristino() {
    let (mine, m) = core();
    m.setup_vault("password di chi attacca").unwrap();
    m.lock().unwrap();
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    c.lock().unwrap();
    for i in 0..4 {
        assert_eq!(code(c.unlock(&format!("tentativo numero {i}"))), ErrorCode::WrongPassword);
    }
    c.restore_backup(&mine, "password di chi attacca").unwrap();
    let c = restarted(&dir);
    assert_eq!(code(c.unlock("quinto tentativo")), ErrorCode::WrongPassword);
    assert_eq!(code(c.unlock("password di chi attacca")), ErrorCode::TooManyAttempts);
    fs::remove_dir_all(mine).ok();
    fs::remove_dir_all(dir).ok();
}

#[test]
fn zip_gonfiato_non_riempie_il_disco() {
    let (dir, c) = core();
    let z = dir.with_extension("zip");
    let mut w = zip::ZipWriter::new(File::create(&z).unwrap());
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for n in ["gestionale.db", "vault/vault.meta"] {
        w.start_file(n, o).unwrap();
        for _ in 0..20 {
            w.write_all(&vec![0u8; 1 << 20]).unwrap();
        }
    }
    w.finish().unwrap();
    assert_eq!(code(c.verify_backup(&z, PW)), ErrorCode::TooLarge);
    assert!(!dir.join("ripristino-in-corso").exists());
    fs::remove_file(z).ok();
    fs::remove_dir_all(dir).ok();
}

#[test]
fn stato_di_backup_registro_e_sistema() {
    let (dir, c) = core();
    let c = c.with_snapshot_dir(&dir.join("backup-staging"));
    c.setup_vault(PW).unwrap();
    let b = c.backup_status().unwrap();
    assert_eq!(b.last_backup, None, "nessun backup notturno ancora");
    c.lock().unwrap(); // il blocco scrive lo snapshot
    assert_eq!(code(c.backup_status()), ErrorCode::Locked);
    c.unlock(PW).unwrap();
    assert!(c.backup_status().unwrap().last_snapshot_ms.is_some());
    fs::write(
        dir.join(crate::backup::LAST_BACKUP_FILE),
        r#"{"atMs": 1764370000000, "ok": false, "message": "ERRORE disco pieno"}"#,
    )
    .unwrap();
    let last = c.backup_status().unwrap().last_backup.unwrap();
    assert!(!last.ok && last.at_ms == 1_764_370_000_000);

    let a = c.audit_status().unwrap().expect("verificato allo sblocco");
    assert!(a.ok && a.events.is_some(), "{a:?}");
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    c.get_patient(&pid).unwrap();
    let again = c.verify_audit_now().unwrap();
    assert!(again.ok && again.events.unwrap() > a.events.unwrap());
    assert!(again.checked_at_ms >= a.checked_at_ms);

    let info = c.system_info().unwrap();
    assert_eq!(info.schema_version, 18);
    assert_eq!(info.app_version, env!("CARGO_PKG_VERSION"));
    fs::remove_dir_all(dir).ok();
}

#[test]
fn verifica_completa_trova_file_rovinati_e_mancanti() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let mut paths = vec![];
    for i in 0..3 {
        let f = dir.join(format!("rx{i}.jpg"));
        fs::write(&f, data(3000 + i)).unwrap();
        paths.push(s(&f));
    }
    c.upload_documents(&pid, &items(&paths, "Endorale"), |_, _| {}).unwrap();
    let docs = c.list_documents(&pid, None).unwrap();
    let mut seen = vec![];
    let r = c.verify_archive(|done, total| seen.push((done, total))).unwrap();
    assert_eq!((r.checked, r.problems.len(), r.orphans), (3, 0, 0));
    assert_eq!(seen.last(), Some(&(3, 3)));

    // un file rovinato a metà e uno sparito
    let enc = |id: &str| dir.join("vault").join(format!("{id}.enc"));
    let mut bytes = fs::read(enc(&docs[0].id)).unwrap();
    let mid = bytes.len() / 2;
    bytes[mid] ^= 0xFF;
    fs::write(enc(&docs[0].id), bytes).unwrap();
    fs::remove_file(enc(&docs[1].id)).unwrap();
    let r = c.verify_archive(|_, _| {}).unwrap();
    assert_eq!(r.checked, 3);
    let mut found: Vec<_> = r.problems.iter().map(|p| (p.document_id.clone(), p.problem)).collect();
    found.sort();
    let mut want = vec![(docs[0].id.clone(), "corrupted"), (docs[1].id.clone(), "missing")];
    want.sort();
    assert_eq!(found, want);
    assert!(r.problems.iter().all(|p| p.patient_name == "Rossi Mario"));

    // una manutenzione in corso: niente seconda verifica in parallelo
    {
        let _m = c.maintenance_lock.lock().unwrap();
        assert_eq!(code(c.verify_archive(|_, _| {})), ErrorCode::InvalidState);
    }
    c.lock().unwrap();
    assert_eq!(code(c.verify_archive(|_, _| {})), ErrorCode::Locked);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn quarantena_anteprima_e_reinserimento() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let a = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let b = c.create_patient(&PatientFields::new("Anna", "Bianchi", "1975-01-02", None)).unwrap();
    let pdf = [b"%PDF-1.4\n".as_slice(), &data(4000)].concat();
    let f = dir.join("consenso.pdf");
    fs::write(&f, &pdf).unwrap();
    c.upload_documents(&a, &items(&[s(&f)], "Consenso"), |_, _| {}).unwrap();
    let id = c.list_documents(&a, None).unwrap()[0].id.clone();

    // come dopo il ripristino di un DB vecchio: il file c'è, la riga no
    c.with_db(|db| {
        db.conn().execute("DELETE FROM documents WHERE id = ?1", rusqlite::params![id]).unwrap();
        Ok(())
    })
    .unwrap();
    let vault = dir.join("vault");
    fs::rename(vault.join(format!("{id}.enc")), vault.join("quarantine").join(format!("{id}.enc"))).unwrap();
    fs::write(vault.join("quarantine").join("leggimi.txt"), "non c'entra").unwrap();

    let q = c.list_quarantine().unwrap();
    assert_eq!(q.len(), 1, "solo i .enc");
    assert_eq!((q[0].kind.as_deref(), q[0].readable), (Some("pdf"), true));
    let name = q[0].name.clone();
    assert_eq!(&c.open_quarantined(&name).unwrap()[..], &pdf[..]);
    assert_eq!(code(c.open_quarantined("../vault.meta")), ErrorCode::InvalidInput);

    // reinserito in un'altra scheda, con nome senza estensione: si aggiunge .pdf
    assert_eq!(code(c.restore_quarantined(&name, &b, "  ", "Consenso")), ErrorCode::InvalidInput);
    let new_id = c.restore_quarantined(&name, &b, "Consenso recuperato", "Consenso").unwrap();
    assert_eq!(new_id, id);
    assert!(c.list_quarantine().unwrap().is_empty());
    let docs = c.list_documents(&b, None).unwrap();
    assert_eq!(docs.len(), 1);
    assert_eq!((docs[0].original_filename.as_str(), docs[0].mime_type.as_str()), ("Consenso recuperato.pdf", "application/pdf"));
    assert_eq!(&c.open_document(&id).unwrap().1[..], &pdf[..]);
    let restored: i64 = c
        .with_db(|db| {
            Ok(db
                .conn()
                .query_row(
                    "SELECT count(*) FROM audit_log WHERE action = 'UPLOAD_FILE' AND details = 'from_quarantine=1'",
                    [],
                    |r| r.get(0),
                )
                .unwrap())
        })
        .unwrap();
    assert_eq!(restored, 1);
    let r = c.verify_archive(|_, _| {}).unwrap();
    assert!(r.problems.is_empty() && r.quarantined == 0);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn export_dei_log_in_zip() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let logs = dir.join(crate::logging::LOGS_DIR);
    fs::create_dir_all(&logs).unwrap();
    fs::write(logs.join("mednagement.2026-11-28.log"), "INFO avvio\n").unwrap();
    fs::write(logs.join("mednagement.2026-11-29.log"), "INFO chiusura\n").unwrap();
    let out = tmpdir();
    let dest = out.join("log-assistenza.zip");
    assert_eq!(c.export_logs(&dest).unwrap(), 2);
    let mut zip = zip::ZipArchive::new(File::open(&dest).unwrap()).unwrap();
    assert_eq!(zip.len(), 2);
    let mut text = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("mednagement.2026-11-29.log").unwrap(), &mut text).unwrap();
    assert_eq!(text, "INFO chiusura\n");
    // non sovrascrive, e non dentro l'archivio
    assert_eq!(code(c.export_logs(&dest)), ErrorCode::AlreadyExists);
    assert_eq!(code(c.export_logs(&dir.join("vault").join("x.zip"))), ErrorCode::InvalidInput);
    fs::remove_dir_all(dir).ok();
    fs::remove_dir_all(out).ok();
}


// ── elenco pazienti e download del singolo file ──

#[test]
fn elenco_pazienti_ordinato_e_a_pagine() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let a = c.create_patient(&PatientFields::new("Mario", "Rossi", "1950-01-01", None)).unwrap();
    std::thread::sleep(Duration::from_millis(5));
    let b = c.create_patient(&PatientFields::new("Anna", "Bianchi", "1990-06-15", None)).unwrap();
    std::thread::sleep(Duration::from_millis(5));
    let z = c.create_patient(&PatientFields::new("Luca", "Verdi", "1975-03-03", None)).unwrap();
    let t = c.create_patient(&PatientFields::new("Elena", "Neri", "1980-01-01", None)).unwrap();
    c.delete_patient(&t).unwrap(); // nel cestino: non compare
    let ids = |sort: &str| c.list_patients(sort, 50, 0).unwrap().items.into_iter().map(|p| p.id).collect::<Vec<_>>();

    assert_eq!(ids("created"), vec![z.clone(), b.clone(), a.clone()]);
    assert_eq!(ids("name"), vec![b.clone(), a.clone(), z.clone()]);
    assert_eq!(ids("youngest"), vec![b.clone(), z.clone(), a.clone()]);
    assert_eq!(ids("oldest"), vec![a.clone(), z.clone(), b.clone()]);
    // aperte di recente: prima quella aperta, poi le mai aperte (per data di creazione)
    c.get_patient(&a).unwrap();
    assert_eq!(ids("lastOpened")[0], a);
    let l = c.list_patients("lastOpened", 50, 0).unwrap();
    assert!(l.items[0].last_opened.is_some() && l.items[1].last_opened.is_none());

    let page = c.list_patients("name", 2, 0).unwrap();
    assert_eq!((page.items.len(), page.total), (2, 3));
    assert_eq!(c.list_patients("name", 2, 2).unwrap().items.len(), 1);
    assert_eq!(code(c.list_patients("casuale", 10, 0)), ErrorCode::InvalidInput);
    c.lock().unwrap();
    assert_eq!(code(c.list_patients("name", 10, 0)), ErrorCode::Locked);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn download_di_un_solo_documento() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let f = dir.join("panoramica.jpg");
    fs::write(&f, data(9000)).unwrap();
    c.upload_documents(&pid, &items(&[s(&f)], "Panoramica"), |_, _| {}).unwrap();
    let id = c.list_documents(&pid, None).unwrap()[0].id.clone();
    assert_eq!(c.list_patients("name", 10, 0).unwrap().items[0].documents, 1);

    let out = tmpdir();
    let dest = out.join("Rossi panoramica.jpg");
    assert_eq!(c.export_document(&id, &dest).unwrap(), 9000);
    assert_eq!(fs::read(&dest).unwrap(), data(9000));
    assert!(!out.join("Rossi panoramica.jpg.part").exists());
    // non sovrascrive, non dentro l'archivio
    assert_eq!(code(c.export_document(&id, &dest)), ErrorCode::AlreadyExists);
    assert_eq!(code(c.export_document(&id, &dir.join("vault").join("x.jpg"))), ErrorCode::InvalidInput);
    let n: i64 = c
        .with_db(|db| {
            Ok(db
                .conn()
                .query_row(
                    "SELECT count(*) FROM audit_log WHERE action = 'EXPORT_ZIP' AND target_id = ?1 AND details = 'single_file=1'",
                    rusqlite::params![id],
                    |r| r.get(0),
                )
                .unwrap())
        })
        .unwrap();
    assert_eq!(n, 1);

    // file cifrato rovinato: niente file in chiaro a metà
    let enc = dir.join("vault").join(format!("{id}.enc"));
    let mut bytes = fs::read(&enc).unwrap();
    let mid = bytes.len() / 2;
    bytes[mid] ^= 0xFF;
    fs::write(&enc, bytes).unwrap();
    let dest2 = out.join("rovinato.jpg");
    assert!(c.export_document(&id, &dest2).is_err());
    assert!(!dest2.exists() && !out.join("rovinato.jpg.part").exists());

    c.delete_document(&id).unwrap();
    assert_eq!(code(c.export_document(&id, &out.join("cestino.jpg"))), ErrorCode::InvalidState);
    fs::remove_dir_all(dir).ok();
    fs::remove_dir_all(out).ok();
}

#[test]
fn preferenze_blocco_mai_e_tema() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let p = Preferences {
        idle_timeout_minutes: 0,
        theme: Theme::Light,
        studio_name: "  Studio   Dentistico\nRossi ".into(),
        ..Preferences::default()
    };
    let saved = c.set_preferences(p.clone()).unwrap();
    assert_eq!(saved.studio_name, "Studio Dentistico Rossi", "una riga, spazi puliti");
    let p = Preferences { studio_name: saved.studio_name.clone(), ..p };
    assert_eq!(c.set_preferences(p.clone()).unwrap(), p);
    assert!(c.keystore.idle_timeout() > Duration::from_secs(100 * 365 * 24 * 3600), "mai = non scade");
    assert!(!c.expire_if_idle().unwrap());
    let back = c.get_preferences();
    assert_eq!((back.idle_timeout_minutes, back.theme), (0, Theme::Light));
    assert_eq!(c.get_preferences().studio_name, "Studio Dentistico Rossi");
    let long = Preferences { studio_name: "x".repeat(81), ..Preferences::default() };
    assert_eq!(code(c.set_preferences(long)), ErrorCode::InvalidInput);
    // un file vecchio, senza tema, animazioni né barra: i valori di serie
    fs::write(dir.join(PREFERENCES_FILE), r#"{"idleTimeoutMinutes": 10}"#).unwrap();
    assert_eq!(c.get_preferences().theme, Theme::Light);
    assert!(c.get_preferences().animations && c.get_preferences().auto_hide_bar);
    fs::remove_dir_all(dir).ok();
}


// ── note veloci (V4) ──

#[test]
fn note_veloci_aggiunta_modifica_eliminazione() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let a = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let b = c.create_patient(&PatientFields::new("Anna", "Bianchi", "1975-01-02", None)).unwrap();

    let note = |body: &'static str| NoteFields { visit_date: "2026-01-10", body, ..Default::default() };
    let n1 = c.add_note(&a, &note("  Controllo tra sei mesi  ")).unwrap();
    assert_eq!(n1.body, "Controllo tra sei mesi");
    std::thread::sleep(Duration::from_millis(5));
    let n2 = c.add_note(&a, &note("Chiamare per il preventivo\nsecondo piano di cura")).unwrap();
    c.add_note(&b, &note("Nota di un altro paziente")).unwrap();
    let list = c.list_notes(&a).unwrap();
    assert_eq!(list.iter().map(|n| n.id.clone()).collect::<Vec<_>>(), vec![n2.id.clone(), n1.id.clone()], "dalla più recente");

    let edited = c.update_note(&n1.id, &note("Controllo tra tre mesi")).unwrap();
    assert_eq!(edited.body, "Controllo tra tre mesi");
    assert!(edited.updated_at.is_some() && edited.created_at == n1.created_at);
    c.delete_note(&n2.id).unwrap();
    assert_eq!(c.list_notes(&a).unwrap().len(), 1);

    assert_eq!(code(c.add_note(&a, &note("   "))), ErrorCode::InvalidInput);
    assert_eq!(code(c.add_note(&a, &NoteFields { body: &"x".repeat(5001), ..note("") })), ErrorCode::InvalidInput);
    assert_eq!(code(c.update_note(&n2.id, &note("sparita"))), ErrorCode::NotFound);
    assert_eq!(code(c.add_note(&uuid::Uuid::new_v4().to_string(), &note("chi?"))), ErrorCode::NotFound);

    // nel registro: l'evento sul paziente, mai il testo
    let rows: Vec<(String, String)> = c
        .with_db(|db| {
            let mut st = db
                .conn()
                .prepare("SELECT target_id, details FROM audit_log WHERE details LIKE 'note_%' ORDER BY id")
                .unwrap();
            let r = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().collect::<Result<Vec<_>, _>>().unwrap();
            Ok(r)
        })
        .unwrap();
    assert_eq!(
        rows.iter().map(|(_, d)| d.as_str()).collect::<Vec<_>>(),
        vec!["note_added=1", "note_added=1", "note_added=1", "note_updated=1", "note_deleted=1"]
    );
    assert!(rows.iter().all(|(t, _)| t == &a || t == &b));

    // scheda nel cestino: note in sola lettura; eliminata definitivamente: note sparite
    c.delete_patient(&a).unwrap();
    assert_eq!(c.list_notes(&a).unwrap().len(), 1);
    assert_eq!(code(c.add_note(&a, &note("no"))), ErrorCode::PatientInTrash);
    assert_eq!(code(c.update_note(&n1.id, &note("no"))), ErrorCode::PatientInTrash);
    c.purge_trash(Some(PW), &[], std::slice::from_ref(&a)).unwrap();
    let left: i64 = c
        .with_db(|db| Ok(db.conn().query_row("SELECT count(*) FROM patient_notes", [], |r| r.get(0)).unwrap()))
        .unwrap();
    assert_eq!(left, 1, "resta solo la nota dell'altro paziente");
    fs::remove_dir_all(dir).ok();
}


// ── correzioni dalla revisione ──

#[test]
fn download_senza_registro_non_lascia_il_file_in_chiaro() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let f = dir.join("rx.jpg");
    fs::write(&f, data(4000)).unwrap();
    c.upload_documents(&pid, &items(&[s(&f)], "Panoramica"), |_, _| {}).unwrap();
    let id = c.list_documents(&pid, None).unwrap()[0].id.clone();
    // il registro non accetta scritture (es. disco pieno): trigger persistente, visto anche
    // dalla connessione propria dell'export
    c.with_db(|db| {
        db.conn()
            .execute_batch("CREATE TRIGGER blocca_audit BEFORE INSERT ON audit_log BEGIN SELECT RAISE(ABORT, 'disco pieno'); END;")
            .unwrap();
        Ok(())
    })
    .unwrap();
    let out = tmpdir();
    let dest = out.join("rx.jpg");
    assert!(c.export_document(&id, &dest).is_err());
    assert!(!dest.exists(), "senza registro il file in chiaro non resta");
    assert!(!out.join("rx.jpg.part").exists());
    c.with_db(|db| {
        db.conn().execute_batch("DROP TRIGGER blocca_audit;").unwrap();
        Ok(())
    })
    .unwrap();
    assert_eq!(c.export_document(&id, &dest).unwrap(), 4000);
    fs::remove_dir_all(dir).ok();
    fs::remove_dir_all(out).ok();
}

#[test]
fn cestino_pieno_a_5000_elementi() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let other = c.create_patient(&PatientFields::new("Anna", "Bianchi", "1975-01-02", None)).unwrap();
    let f = dir.join("rx.jpg");
    fs::write(&f, data(300)).unwrap();
    c.upload_documents(&pid, &items(&[s(&f)], "Altro"), |_, _| {}).unwrap();
    let doc = c.list_documents(&pid, None).unwrap()[0].id.clone();
    // 4.999 schede già nel cestino (scritte direttamente, per fare presto)
    c.with_db(|db| {
        let tx = db.conn().unchecked_transaction().unwrap();
        for _ in 0..4999 {
            tx.execute(
                "INSERT INTO patients (id, first_name, last_name, birth_date, deleted_at)
                 VALUES (?1, 'A', 'Bbb', '1980-01-01', strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
                rusqlite::params![uuid::Uuid::new_v4().to_string()],
            )
            .unwrap();
        }
        tx.commit().unwrap();
        Ok(())
    })
    .unwrap();
    // il 5.000° entra, il successivo no
    c.delete_document(&doc).unwrap();
    let e = c.delete_patient(&other).unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidState);
    assert!(e.message.contains("5.000"), "{}", e.message);
    assert!(!c.get_patient(&other).unwrap().in_trash);
    // svuotato un po', si torna a spostare
    c.purge_trash(Some(PW), &[doc], &[]).unwrap();
    c.delete_patient(&other).unwrap();
    fs::remove_dir_all(dir).ok();
}

#[test]
fn dicom_senza_estensione_riconosciuto_dal_contenuto() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let dcm = dir.join("IM0001");
    let mut bytes = vec![0u8; 128];
    bytes.extend_from_slice(b"DICM");
    bytes.extend_from_slice(&data(500));
    fs::write(&dcm, &bytes).unwrap();
    let tif = dir.join("SCAN");
    fs::write(&tif, [b"II*\0".as_slice(), &data(200)].concat()).unwrap();
    let txt = dir.join("LEGGIMI");
    fs::write(&txt, data(200)).unwrap();
    c.upload_documents(&pid, &items(&[s(&dcm), s(&tif), s(&txt)], "Altro"), |_, _| {}).unwrap();
    let docs = c.list_documents(&pid, None).unwrap();
    let mime = |n: &str| docs.iter().find(|d| d.original_filename == n).unwrap().mime_type.clone();
    assert_eq!(mime("IM0001"), "application/dicom");
    assert_eq!(mime("SCAN"), "image/tiff");
    assert_eq!(mime("LEGGIMI"), "application/octet-stream");
    // un file generico non torna come byte grezzi al visualizzatore: errore chiaro
    let id = docs.iter().find(|d| d.original_filename == "LEGGIMI").unwrap().id.clone();
    assert_eq!(code(c.open_document(&id)), ErrorCode::InvalidInput);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn sblocco_ad_archivio_gia_aperto_rifiutato() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    assert_eq!(code(c.unlock(PW)), ErrorCode::InvalidState);
    // la sessione di prima è ancora lì
    assert!(c.status().unlocked);
    c.lock().unwrap();
    c.unlock(PW).unwrap();
    fs::remove_dir_all(dir).ok();
}


// ── prestazioni nel tempo: verifica incrementale del registro e ultima apertura ──

/// Altera il contenuto di una riga già scritta del registro (aggirando i trigger), come
/// farebbe chi modifica il file del database senza conoscere la chiave dell'audit.
fn tamper_audit_row(c: &AppCore, id: i64) {
    let keys = c.storage.unlock(PW).unwrap();
    let db = Db::open(&c.db_path, &keys, "t").unwrap();
    db.conn()
        .execute_batch(&format!(
            "DROP TRIGGER audit_no_update; UPDATE audit_log SET actor = 'intruso' WHERE id = {id};
             CREATE TRIGGER audit_no_update BEFORE UPDATE ON audit_log BEGIN SELECT RAISE(ABORT, 'x'); END;"
        ))
        .unwrap();
}

fn set_last_full_check(c: &AppCore, secs_ago: u64) {
    let at = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() - secs_ago).to_string();
    c.with_db(|db| db.set_setting(crate::db::SETTING_AUDIT_FULL_CHECK_AT, Some(&at))).unwrap();
}

#[test]
fn sblocco_con_verifica_incrementale_e_controllo_completo_settimanale() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    for i in 0..5 {
        c.create_patient(&PatientFields::new("Mario", &format!("Rossi{i}"), "1980-05-12", None)).unwrap();
    }
    c.lock().unwrap();
    // primo sblocco: nessun controllo completo ancora fatto → completo, e si annota
    c.unlock(PW).unwrap();
    let st = c.audit_status().unwrap().unwrap();
    assert!(st.ok && st.full && st.full_check_at_ms.is_some());
    c.create_patient(&PatientFields::new("Anna", "Bianchi", "1975-01-02", None)).unwrap();
    c.lock().unwrap();

    // riga nuova (dopo il checkpoint) alterata: anche il controllo rapido se ne accorge
    c.unlock(PW).unwrap();
    let st = c.audit_status().unwrap().unwrap();
    assert!(st.ok && !st.full, "controllo rapido: il completo è recente");
    let last = st.events.unwrap() as i64 + 1; // dopo il controllo si annota lo sblocco
    c.lock().unwrap();
    tamper_audit_row(&c, last);
    let info = c.unlock(PW).unwrap();
    assert!(!info.audit_ok, "riga dopo il checkpoint: scoperta subito");
    c.lock().unwrap();
    fs::remove_dir_all(dir).ok();
}

#[test]
fn riga_vecchia_alterata_scoperta_dal_controllo_completo() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    for i in 0..5 {
        c.create_patient(&PatientFields::new("Mario", &format!("Rossi{i}"), "1980-05-12", None)).unwrap();
    }
    c.lock().unwrap();
    c.unlock(PW).unwrap(); // completo, annotato
    c.lock().unwrap();
    tamper_audit_row(&c, 2); // riga vecchia, prima del checkpoint

    // controllo rapido: la riga vecchia non la guarda
    let info = c.unlock(PW).unwrap();
    assert!(info.audit_ok);
    // "Verifica ora" fa sempre il completo: la trova
    let now = c.verify_audit_now().unwrap();
    assert!(!now.ok && now.full, "{now:?}");
    // e anche lo sblocco, quando il completo ha più di 7 giorni
    set_last_full_check(&c, 8 * 24 * 3600);
    c.lock().unwrap();
    let info = c.unlock(PW).unwrap();
    assert!(!info.audit_ok, "controllo completo scaduto: torna a guardare tutto");
    fs::remove_dir_all(dir).ok();
}

#[test]
fn elenco_aperte_di_recente_senza_leggere_il_registro() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let a = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let b = c.create_patient(&PatientFields::new("Anna", "Bianchi", "1975-01-02", None)).unwrap();
    c.get_patient(&a).unwrap();
    std::thread::sleep(Duration::from_millis(5));
    c.get_patient(&b).unwrap();
    let ids = |c: &AppCore| c.list_patients("lastOpened", 10, 0).unwrap().items.into_iter().map(|p| p.id).collect::<Vec<_>>();
    assert_eq!(ids(&c), vec![b.clone(), a.clone()]);
    // riaprire a (anche entro i 5 minuti in cui VIEW_PATIENT non si riscrive) la riporta in cima
    std::thread::sleep(Duration::from_millis(5));
    c.get_patient(&a).unwrap();
    assert_eq!(ids(&c), vec![a.clone(), b.clone()]);
    // eliminata definitivamente: sparisce anche la sua ultima apertura
    c.delete_patient(&a).unwrap();
    c.purge_trash(Some(PW), &[], std::slice::from_ref(&a)).unwrap();
    let left: i64 = c
        .with_db(|db| Ok(db.conn().query_row("SELECT count(*) FROM patient_opened", [], |r| r.get(0)).unwrap()))
        .unwrap();
    assert_eq!(left, 1);
    fs::remove_dir_all(dir).ok();
}


/// Divide `a, b<c, d>, e` sulle virgole fuori dai `<>`.
fn split_top_level(s: &str) -> Vec<String> {
    let (mut out, mut cur, mut depth) = (Vec::new(), String::new(), 0i32);
    for ch in s.chars() {
        match ch {
            '<' => depth += 1,
            '>' => depth -= 1,
            ',' if depth == 0 => {
                out.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        cur.push(ch);
    }
    out.push(cur);
    out.into_iter().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
}

fn camel_case(snake: &str) -> String {
    let mut out = String::new();
    let mut upper = false;
    for ch in snake.chars() {
        if ch == '_' {
            upper = true;
        } else if upper {
            out.extend(ch.to_uppercase());
            upper = false;
        } else {
            out.push(ch);
        }
    }
    out
}

/// Argomenti di un comando Rust come li manda il frontend: (nome camelCase, `Option<_>`).
/// Esclusi quelli che Tauri inietta (stato, finestra).
fn rust_command_args(api: &str, name: &str) -> Vec<(String, bool)> {
    let start = api.find(&format!("fn {name}(")).unwrap_or_else(|| panic!("fn {name} non trovata")) + name.len() + 4;
    let params = &api[start..start + api[start..].find(')').unwrap()];
    split_top_level(params)
        .into_iter()
        .filter_map(|p| {
            let (n, ty) = p.split_once(':')?;
            let ty = ty.trim();
            let injected = ["Core<", "AppHandle", "State<", "Window", "WebviewWindow", "tauri::"].iter().any(|t| ty.starts_with(t));
            (!injected).then(|| (camel_case(n.trim()), ty.starts_with("Option<")))
        })
        .collect()
}

/// `commandMap.ts`: comando → argomenti (nome, `| null`). Una riga per comando, `Cmd<{ ... }, R>`.
fn ts_command_map(ts: &str) -> Vec<(String, Vec<(String, bool)>)> {
    let body = &ts[ts.find("export interface CommandMap {").expect("CommandMap")..];
    let body = &body[..body.find("\n}").unwrap()];
    body.lines()
        .filter_map(|l| {
            let (name, rest) = l.trim().split_once(": Cmd<")?;
            let args = if rest.starts_with("NoArgs") {
                Vec::new()
            } else {
                let inner = &rest[rest.find('{').unwrap() + 1..rest.find('}').unwrap()];
                inner
                    .split(';')
                    .filter_map(|f| f.split_once(':'))
                    .map(|(k, t)| (k.trim().to_string(), t.trim().ends_with("| null")))
                    .collect()
            };
            Some((name.to_string(), args))
        })
        .collect()
}

/// Il contratto dei comandi visto dal frontend (`src/api/commandMap.ts`) coincide con Rust:
/// stessi comandi, stessi argomenti, `Option<_>` ⇔ `| null`. Mock (`mock.ts`) e `api`
/// (`commands.ts`) sono tipizzati sulla mappa, quindi li controlla già TypeScript.
#[test]
fn la_mappa_dei_comandi_coincide_con_rust() {
    let api = include_str!("tauri_api.rs");
    let marker = "generate_handler![";
    let list = &api[api.find(marker).unwrap() + marker.len()..];
    let list = &list[..list.find(']').unwrap()];
    let handlers: Vec<&str> = list.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
    assert!(handlers.len() > 30);

    let map = ts_command_map(include_str!("../../../src/api/commandMap.ts"));
    let names: Vec<&str> = map.iter().map(|(n, _)| n.as_str()).collect();
    let missing: Vec<_> = handlers.iter().filter(|h| !names.contains(h)).collect();
    assert!(missing.is_empty(), "comandi registrati ma assenti da commandMap.ts: {missing:?}");
    let unknown: Vec<_> = names.iter().filter(|n| !handlers.contains(n)).collect();
    assert!(unknown.is_empty(), "comandi in commandMap.ts ma non registrati in Rust: {unknown:?}");

    let mut wrong = Vec::new();
    for (name, ts_args) in &map {
        let mut rust = rust_command_args(api, name);
        let mut ts = ts_args.clone();
        rust.sort();
        ts.sort();
        if rust != ts {
            wrong.push(format!("{name}: Rust {rust:?} ≠ TS {ts:?}"));
        }
    }
    assert!(wrong.is_empty(), "argomenti diversi tra Rust e commandMap.ts (nome, Option/null):\n{}", wrong.join("\n"));

    // ogni comando registrato è usato dal frontend
    let commands = include_str!("../../../src/api/commands.ts");
    let unused: Vec<_> = handlers.iter().filter(|h| !commands.contains(&format!("call(\"{h}\""))).collect();
    assert!(unused.is_empty(), "comandi registrati ma mai chiamati da commands.ts: {unused:?}");
}


#[test]
fn scheda_con_anamnesi_e_richiami_via_comandi() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let a = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    assert_eq!(c.get_patient(&a).unwrap().anamnesis.allergies, "");
    let f = AnamnesisFields { allergies: "Lattice", conditions: "", medications: "Cardioaspirina", clinical_notes: "" };
    let saved = c.save_anamnesis(&a, None, &f).unwrap();
    assert_eq!(saved.allergies, "Lattice");
    // arriva con la scheda (stesso VIEW_PATIENT)
    let p = c.get_patient(&a).unwrap();
    assert_eq!((p.anamnesis.allergies.as_str(), p.anamnesis.medications.as_str()), ("Lattice", "Cardioaspirina"));
    assert_eq!(code(c.save_anamnesis(&a, saved.updated_at.as_deref(), &AnamnesisFields { clinical_notes: &"x".repeat(10_001), ..f })), ErrorCode::InvalidInput);

    let today: String = c.with_db(|db| Ok(db.conn().query_row("SELECT date('now','localtime')", [], |r| r.get(0)).unwrap())).unwrap();
    let next: String = c.with_db(|db| Ok(db.conn().query_row("SELECT date('now','localtime','+10 days')", [], |r| r.get(0)).unwrap())).unwrap();
    c.add_note(&a, &NoteFields { visit_date: &today, reason: "Igiene", next_visit_date: Some(&next), ..Default::default() }).unwrap();
    let r = c.list_recalls().unwrap();
    assert_eq!((r.len(), r[0].patient_id.as_str(), r[0].next_visit_date.as_str()), (1, a.as_str(), next.as_str()));
    c.lock().unwrap();
    assert_eq!(code(c.list_recalls()), ErrorCode::Locked);
    assert_eq!(code(c.save_anamnesis(&a, None, &f)), ErrorCode::Locked);
    fs::remove_dir_all(dir).ok();
}


#[test]
fn caricamento_con_una_categoria_per_elemento() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let src = outdir(&dir);
    let folder = src.join("radiografie");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("a.jpg"), data(300)).unwrap();
    fs::write(folder.join("b.jpg"), data(301)).unwrap();
    fs::write(src.join("consenso.pdf"), b"%PDF-1.4 prova").unwrap();
    fs::write(src.join("certificato.pdf"), b"%PDF-1.4 altro").unwrap();
    let list = vec![
        UploadItem { path: s(&folder), category: "Endorale".into() },
        UploadItem { path: s(&src.join("consenso.pdf")), category: "Consenso".into() },
        UploadItem { path: s(&src.join("certificato.pdf")), category: "Certificato".into() },
    ];
    let rep = c.upload_documents(&pid, &list, |_, _| {}).unwrap();
    assert_eq!((rep.uploaded.len(), rep.failed.len()), (4, 0));
    let mut got: Vec<(String, String)> =
        c.list_documents(&pid, None).unwrap().into_iter().map(|d| (d.original_filename, d.category_tag)).collect();
    got.sort();
    assert_eq!(
        got,
        vec![
            ("a.jpg".to_string(), "Endorale".to_string()),
            ("b.jpg".to_string(), "Endorale".to_string()),
            ("certificato.pdf".to_string(), "Certificato".to_string()),
            ("consenso.pdf".to_string(), "Consenso".to_string()),
        ]
    );
    // categoria sconosciuta: solo quell'elemento non entra
    fs::write(src.join("x.jpg"), data(302)).unwrap();
    fs::write(src.join("y.jpg"), data(303)).unwrap();
    let mixed = vec![
        UploadItem { path: s(&src.join("x.jpg")), category: "Boh".into() },
        UploadItem { path: s(&src.join("y.jpg")), category: "Foto".into() },
    ];
    let rep = c.upload_documents(&pid, &mixed, |_, _| {}).unwrap();
    assert_eq!((rep.uploaded.len(), rep.failed.len()), (1, 1));
    assert_eq!(rep.failed[0].name, "x.jpg");
    fs::remove_dir_all(dir).ok();
    fs::remove_dir_all(src).ok();
}

#[test]
fn blocco_con_win_l_disattivabile() {
    let (dir, c) = core();
    assert!(c.locks_on_session_events(), "di serie Win+L e sospensione bloccano");
    c.setup_vault(PW).unwrap();
    let p = Preferences { idle_timeout_minutes: 0, lock_on_session_events: false, ..Preferences::default() };
    c.set_preferences(p).unwrap();
    assert!(!c.locks_on_session_events());
    // riletto dal database allo sblocco
    c.lock().unwrap();
    let c2 = restarted(&dir);
    c2.unlock(PW).unwrap();
    assert!(!c2.locks_on_session_events());
    fs::remove_dir_all(dir).ok();
}


#[test]
fn copia_completa_dell_archivio_e_segnale_di_disinstallazione() {
    use std::io::Read;
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    c.confirm_recovery_key().unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let f = dir.join("rx.jpg");
    fs::write(&f, data(4000)).unwrap();
    c.upload_documents(&pid, &items(&[s(&f)], "Panoramica"), |_, _| {}).unwrap();
    let out = outdir(&dir);
    let dest = out.join("archivio.zip");

    assert_eq!(code(c.export_archive_zip("sbagliata!!", &dest)), ErrorCode::WrongPassword);
    assert_eq!(code(c.export_archive_zip(PW, &dir.join("archivio.zip"))), ErrorCode::InvalidInput, "non nella cartella dei dati");
    let r = c.export_archive_zip(PW, &dest).unwrap();
    assert!(r.files >= 5 && r.bytes > 4000, "{r:?}");
    let mut z = zip::ZipArchive::new(File::open(&dest).unwrap()).unwrap();
    let names: Vec<String> = (0..z.len()).map(|i| z.by_index(i).unwrap().name().unwrap().to_string()).collect();
    for want in ["LEGGIMI.txt", "gestionale.db", "vault/vault.meta", "vault/vault.recovery"] {
        assert!(names.iter().any(|n| n == want), "manca {want}: {names:?}");
    }
    assert!(names.iter().any(|n| n.starts_with("vault/") && n.ends_with(".enc")));
    assert!(!names.iter().any(|n| n.starts_with("vault/tmp")), "niente file temporanei");
    // tutto cifrato: il database copiato non è un SQLite in chiaro, e nessun nome del paziente
    let mut db = Vec::new();
    z.by_name("gestionale.db").unwrap().read_to_end(&mut db).unwrap();
    assert!(!db.starts_with(b"SQLite format 3"));
    assert!(!db.windows(5).any(|w| w == b"Rossi"));
    assert!(audit_actions(&c).contains(&"EXPORT_ZIP".to_string()));
    assert!(fs::read_dir(dir.join("vault").join("tmp")).map(|r| r.count()).unwrap_or(0) == 0);

    // l'archivio copiato si riapre con la stessa password
    let restored = tmpdir();
    for i in 0..z.len() {
        let mut e = z.by_index(i).unwrap();
        let target = restored.join(e.name().unwrap().as_ref());
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        let mut buf = Vec::new();
        e.read_to_end(&mut buf).unwrap();
        fs::write(target, buf).unwrap();
    }
    let c2 = AppCore::new(&restored.join("vault"), &restored.join("gestionale.db"), Duration::from_secs(600))
        .unwrap()
        .with_kdf_params(KdfParams { m_kib: 8, t: 2, p: 1 });
    assert!(c2.unlock(PW).unwrap().audit_ok);
    assert_eq!(c2.list_documents(&pid, None).unwrap().len(), 1);
    c2.lock().unwrap();

    // segnale per il disinstallatore: solo con la password, e si toglie
    let marker = dir.join(DELETE_DATA_MARKER);
    assert_eq!(code(c.prepare_uninstall(true, Some("sbagliata!!"))), ErrorCode::WrongPassword);
    assert!(!marker.exists());
    c.prepare_uninstall(true, Some(PW)).unwrap();
    assert!(marker.exists());
    c.prepare_uninstall(false, None).unwrap();
    assert!(!marker.exists());
    c.prepare_uninstall(true, Some(PW)).unwrap();
    c.clear_uninstall_marker(); // l'app è ripartita: disinstallazione annullata
    assert!(!marker.exists());
    c.lock().unwrap();
    assert_eq!(code(c.prepare_uninstall(false, None)), ErrorCode::Locked);
    fs::remove_dir_all(dir).ok();
    fs::remove_dir_all(out).ok();
    fs::remove_dir_all(restored).ok();
}


#[test]
fn cestino_senza_password_e_svuotamento_automatico() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    assert_eq!(c.trash_settings().unwrap(), TrashSettingsDto { retention_days: None, require_password: true }, "di serie");
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let src = outdir(&dir);
    let mut ids = Vec::new();
    for n in 0..3 {
        let f = src.join(format!("doc{n}.jpg"));
        fs::write(&f, data(300 + n)).unwrap();
        c.upload_documents(&pid, &items(&[s(&f)], "Altro"), |_, _| {}).unwrap();
    }
    for d in c.list_documents(&pid, None).unwrap() {
        c.delete_document(&d.id).unwrap();
        ids.push(d.id);
    }

    // cambiare le impostazioni chiede sempre la password; solo le scelte offerte
    assert_eq!(code(c.set_trash_settings("sbagliata!!", Some(90), false)), ErrorCode::WrongPassword);
    assert_eq!(code(c.set_trash_settings(PW, Some(7), true)), ErrorCode::InvalidInput);
    assert!(c.trash_settings().unwrap().require_password, "nulla cambiato");

    // senza password: si elimina con la sola conferma
    c.set_trash_settings(PW, None, false).unwrap();
    assert_eq!(c.purge_trash(None, &[ids[0].clone()], &[]).unwrap().documents, 1);
    // con password (di nuovo attiva): senza password non si elimina
    c.set_trash_settings(PW, None, true).unwrap();
    assert_eq!(code(c.purge_trash(None, &[ids[1].clone()], &[])), ErrorCode::WrongPassword);

    // svuotamento automatico: solo ciò che è nel cestino da più giorni di quelli scelti
    c.set_trash_settings(PW, Some(30), true).unwrap();
    assert_eq!(c.maintenance().unwrap().auto_purged, 0, "tutto cestinato adesso");
    let keys = c.storage.unlock(PW).unwrap();
    {
        let db = Db::open(&c.db_path, &keys, "t").unwrap();
        db.conn()
            .execute("UPDATE documents SET deleted_at = strftime('%Y-%m-%dT%H:%M:%fZ','now','-40 days') WHERE id = ?1", rusqlite::params![ids[1]])
            .unwrap();
    }
    let r = c.maintenance().unwrap();
    assert_eq!(r.auto_purged, 1);
    assert!(!dir.join("vault").join(format!("{}.enc", ids[1])).exists());
    assert!(dir.join("vault").join(format!("{}.enc", ids[2])).exists(), "quello recente resta");
    let details: Vec<String> = c
        .with_db(|db| {
            let mut st = db.conn().prepare("SELECT details FROM audit_log WHERE action = 'PURGE_FILE' ORDER BY id").unwrap();
            Ok(st.query_map([], |r| r.get(0)).unwrap().collect::<Result<Vec<String>, _>>().unwrap())
        })
        .unwrap();
    assert_eq!(details, vec!["manual=1", "auto=1"]);
    // di nuovo "mai": non si elimina più nulla da solo
    c.set_trash_settings(PW, None, true).unwrap();
    assert_eq!(c.trash_settings().unwrap().retention_days, None);
    fs::remove_dir_all(dir).ok();
    fs::remove_dir_all(src).ok();
}

#[test]
fn testo_dei_log_del_frontend_limitato_e_senza_caratteri_di_controllo() {
    use super::tauri_api::clip_log_text;
    assert_eq!(clip_log_text("a\u{1b}[31mb\rc\nd", 100), "a[31mbc\nd");
    assert_eq!(clip_log_text(&"è".repeat(2000), 600).chars().count(), 600);
}

#[test]
fn tentativi_in_parallelo_non_aggirano_il_limite() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    c.lock().unwrap();
    // 12 password sbagliate tutte insieme: prima di `auth_serial` passavano tutte il controllo
    // (contato solo dopo Argon2) e arrivavano tutte a provare la password
    let c = std::sync::Arc::new(c);
    let codes: Vec<ErrorCode> = (0..12)
        .map(|i| {
            let c = c.clone();
            std::thread::spawn(move || code(c.unlock(&format!("password sbagliata {i}"))))
        })
        .collect::<Vec<_>>()
        .into_iter()
        .map(|h| h.join().unwrap())
        .collect();
    let tried = codes.iter().filter(|e| **e == ErrorCode::WrongPassword).count();
    assert_eq!(tried, THROTTLE_FREE_ATTEMPTS as usize, "{codes:?}");
    assert_eq!(codes.iter().filter(|e| **e == ErrorCode::TooManyAttempts).count(), 12 - tried);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn due_sblocchi_insieme_aprono_una_sola_sessione() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    c.lock().unwrap();
    let c = std::sync::Arc::new(c);
    let results: Vec<Res<UnlockInfo>> = (0..4)
        .map(|_| {
            let c = c.clone();
            std::thread::spawn(move || c.unlock(PW))
        })
        .collect::<Vec<_>>()
        .into_iter()
        .map(|h| h.join().unwrap())
        .collect();
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    assert!(results.iter().filter_map(|r| r.as_ref().err()).all(|e| e.code == ErrorCode::InvalidState));
    assert_eq!(c.epoch.load(Ordering::SeqCst), 2, "creazione + un solo sblocco");
    fs::remove_dir_all(dir).ok();
}

#[test]
fn cambio_password_e_recupero_portano_argon2_ai_parametri_attuali() {
    let old = KdfParams { m_kib: 8, t: 2, p: 1 };
    let new = KdfParams { m_kib: 16, t: 3, p: 1 };
    let params_on_disk = |dir: &Path| crate::crypto::vault_meta_params(&fs::read(dir.join("vault").join("vault.meta")).unwrap()).unwrap();
    let (dir, c) = core(); // archivio creato con i parametri "vecchi"
    let recovery = c.setup_vault(PW).unwrap().recovery_key.unwrap();
    c.confirm_recovery_key().unwrap();
    c.lock().unwrap();
    drop(c);
    assert_eq!(params_on_disk(&dir), old);

    // versione nuova dell'app con parametri più alti: lo sblocco non tocca il file...
    let open = |kdf| {
        AppCore::new(&dir.join("vault"), &dir.join("gestionale.db"), Duration::from_secs(600)).unwrap().with_kdf_params(kdf)
    };
    let c = open(new);
    c.unlock(PW).unwrap();
    assert_eq!(params_on_disk(&dir), old);
    // ...il cambio password sì, e la nuova password apre l'archivio
    c.change_password(PW, "altra password lunga").unwrap();
    assert_eq!(params_on_disk(&dir), new);
    c.lock().unwrap();
    c.unlock("altra password lunga").unwrap();
    c.lock().unwrap();
    drop(c);

    // anche il recupero con la chiave sigilla la nuova password con i parametri dell'app
    let c = open(KdfParams { m_kib: 32, t: 4, p: 1 });
    c.recover_vault(&recovery, "terza password lunga").unwrap();
    assert_eq!(params_on_disk(&dir), KdfParams { m_kib: 32, t: 4, p: 1 });
    c.lock().unwrap();
    c.unlock("terza password lunga").unwrap();
    c.lock().unwrap();
    fs::remove_dir_all(dir).ok();
}

#[test]
fn statistiche_via_comando_senza_audit_e_spazio_del_backup() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let a = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let today: String = c.with_db(|db| Ok(db.conn().query_row("SELECT date('now','localtime')", [], |r| r.get(0)).unwrap())).unwrap();
    c.add_note(&a, &NoteFields { visit_date: &today, reason: "Igiene", ..Default::default() }).unwrap();

    let before = audit_actions(&c).len();
    let s = c.get_stats().unwrap();
    assert_eq!(audit_actions(&c).len(), before, "nessuna voce nel registro degli accessi");
    assert_eq!((s.active_patients, s.trashed_patients, s.pending_recalls), (1, 0, 0));
    assert_eq!((s.new_patients_by_month.len(), s.visits_by_month.len()), (12, 12));
    assert_eq!((s.new_patients_by_month[11].count, s.visits_by_month[11].count), (1, 1));
    // backup mai configurato: niente spazio libero
    assert!(!s.backup_configured);
    assert_eq!(s.backup_free_bytes, None);

    // backup attivo su una cartella raggiungibile: lo spazio libero del suo disco
    let dest = outdir(&dir);
    let cfg = serde_json::json!({ "folder": dest.to_string_lossy(), "time": "19:00", "enabled": true });
    fs::write(dir.join(BACKUP_CONFIG_FILE), serde_json::to_vec(&cfg).unwrap()).unwrap();
    let s = c.get_stats().unwrap();
    assert!(s.backup_configured);
    #[cfg(windows)]
    assert!(s.backup_free_bytes.is_some_and(|b| b > 0));
    // disattivato: di nuovo nulla
    let cfg = serde_json::json!({ "folder": dest.to_string_lossy(), "time": "19:00", "enabled": false });
    fs::write(dir.join(BACKUP_CONFIG_FILE), serde_json::to_vec(&cfg).unwrap()).unwrap();
    let s = c.get_stats().unwrap();
    assert_eq!((s.backup_configured, s.backup_free_bytes), (false, None));

    c.lock().unwrap();
    assert_eq!(code(c.get_stats()), ErrorCode::Locked);
    fs::remove_dir_all(dir).ok();
    fs::remove_dir_all(dest).ok();
}

#[test]
fn spazio_libero_anche_su_percorsi_di_rete() {
    use super::system::dir_for_free_space;
    // GetDiskFreeSpaceExW vuole la barra finale nei percorsi di rete
    assert_eq!(dir_for_free_space(Path::new(r"\\nas\backup")), std::ffi::OsString::from(r"\\nas\backup\"));
    assert_eq!(dir_for_free_space(Path::new(r"E:\")), std::ffi::OsString::from(r"E:\"));
    assert_eq!(dir_for_free_space(Path::new(r"D:\Backup studio")), std::ffi::OsString::from(r"D:\Backup studio\"));
    #[cfg(windows)]
    {
        let dir = std::env::temp_dir();
        assert!(super::system::free_space(&dir).is_some_and(|b| b > 0));
        assert_eq!(super::system::free_space(&dir.join("non-esiste-mai")), None);
    }
}

#[test]
fn segnalazione_di_un_problema() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let r = c
        .problem_report("Si blocca quando\r\napro una radiografia", Some(r"C:\Users\Mario Rossi\Desktop\log-mednagement.zip"), Some("131.0.2903.112"))
        .unwrap();
    assert_eq!(r.to, SUPPORT_EMAIL);
    assert_eq!(r.subject, format!("MedNagement {}: segnalazione di un problema", env!("CARGO_PKG_VERSION")));
    assert!(r.body.contains("Si blocca quando\napro una radiografia"));
    assert!(r.body.contains("Allego i log dell'app: log-mednagement.zip"));
    assert!(!r.body.contains("Mario Rossi") && !r.body.contains(r"C:\"), "del file dei log solo il nome");
    assert!(r.body.contains(&format!("MedNagement {}, archivio versione", env!("CARGO_PKG_VERSION"))));
    assert!(r.body.contains("WebView2 131.0.2903.112"));
    // anche ad archivio bloccato (la schermata d'errore può comparire ovunque)
    c.lock().unwrap();
    let r = c.problem_report("", None, None).unwrap();
    assert!(r.body.contains("(da scrivere)") && r.body.contains("archivio bloccato") && r.body.contains("Non ho allegato i log"));
    assert_eq!(r.to, SUPPORT_EMAIL, "sempre lo stesso destinatario, anche da bloccato");
    assert_eq!(code(c.problem_report(&"x".repeat(MAX_PROBLEM_CHARS + 1), None, None)), ErrorCode::InvalidInput);
    fs::remove_dir_all(dir).ok();
}

// ───── foto dal telefono ─────

use std::sync::Arc;

/// Un telefono finto: si abbina con il token del QR e cifra con la chiave del frammento.
struct PhoneClient {
    address: String,
    cipher: crypto_secretbox::XSalsa20Poly1305,
    nonce: u8,
    /// Scheda mostrata sul telefono.
    patient: String,
}

impl PhoneClient {
    fn pair(link: &PhoneLink, patient: &str) -> Self {
        use crypto_secretbox::aead::KeyInit;
        let (token, key_hex) = link.url.split_once("#t=").unwrap().1.split_once("&k=").unwrap();
        let key: Vec<u8> = (0..32).map(|i| u8::from_str_radix(&key_hex[2 * i..2 * i + 2], 16).unwrap()).collect();
        let mut phone = PhoneClient {
            address: link.address.clone(),
            cipher: crypto_secretbox::XSalsa20Poly1305::new_from_slice(&key).unwrap(),
            nonce: 0,
            patient: patient.to_string(),
        };
        let mut plain: Vec<u8> = (0..16).map(|i| u8::from_str_radix(&token[2 * i..2 * i + 2], 16).unwrap()).collect();
        plain.extend([5; 16]); // il codice di accesso
        assert_eq!(phone.post("/abbina", &plain), 200);
        phone
    }

    fn http_raw(addr: &str, req: &[u8]) -> Vec<u8> {
        use std::io::{Read, Write};
        let mut s = std::net::TcpStream::connect(addr).unwrap();
        s.write_all(req).unwrap();
        let mut out = Vec::new();
        let _ = s.read_to_end(&mut out);
        out
    }

    /// Stato HTTP di una richiesta cifrata.
    fn post(&mut self, path: &str, plain: &[u8]) -> u16 {
        self.exchange(path, plain).0
    }

    /// Richiesta per la scheda: stato e, se riuscita, la risposta decifrata (altrimenti il
    /// messaggio in chiaro).
    fn record(&mut self, json: &str) -> (u16, String) {
        let plain = format!(r#"{{"patientId":"{}","request":{json}}}"#, self.patient);
        self.sealed("/scheda", plain.as_bytes())
    }

    /// Richiesta con risposta cifrata: stato e risposta in chiaro.
    fn sealed(&mut self, path: &str, plain: &[u8]) -> (u16, String) {
        use crypto_secretbox::aead::Aead;
        let (status, body) = self.exchange(path, plain);
        if status != 200 {
            return (status, String::from_utf8(body).unwrap());
        }
        let (nonce, sealed) = body.split_at(24);
        let plain = self.cipher.decrypt(crypto_secretbox::Nonce::from_slice(nonce), sealed).unwrap();
        (status, String::from_utf8(plain).unwrap())
    }

    fn exchange(&mut self, path: &str, plain: &[u8]) -> (u16, Vec<u8>) {
        use crypto_secretbox::aead::Aead;
        self.nonce += 1;
        let nonce = [self.nonce; 24];
        let sealed = self.cipher.encrypt(crypto_secretbox::Nonce::from_slice(&nonce), plain).unwrap();
        let body = [&nonce[..], &sealed].concat();
        let mut req = format!(
            "POST {path} HTTP/1.1\r\nHost: {}\r\nX-Accesso: {}\r\nContent-Length: {}\r\n\r\n",
            self.address,
            "05".repeat(16),
            body.len()
        )
        .into_bytes();
        req.extend_from_slice(&body);
        let out = Self::http_raw(&self.address, &req);
        let end = out.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let status = String::from_utf8_lossy(&out[..end]).split(' ').nth(1).unwrap().parse().unwrap();
        (status, out[end + 4..].to_vec())
    }

    /// Invia un file (tipo come `phone::Kind`) con il nome scritto sul telefono.
    fn send(&mut self, kind: u8, name: &str, file: &[u8]) -> u16 {
        let id = self.patient.as_bytes();
        let plain = [&[self.nonce; 16][..], &[kind, id.len() as u8], id, &[name.len() as u8], name.as_bytes(), file].concat();
        self.post("/file", &plain)
    }
}

/// Con l'archivio vero: la stessa nota e lo stesso appuntamento rimandati restano uno solo.
#[test]
fn nota_e_appuntamento_rimandati_dal_telefono_non_si_duplicano() {
    let (_dir, c) = core();
    let c = Arc::new(c.with_phone_ip(std::net::Ipv4Addr::LOCALHOST));
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    c.phone_patient(Some(&pid)).unwrap();
    let mut phone = PhoneClient::pair(&c.phone_start(|_| {}, || {}).unwrap(), &pid);
    c.phone_patient(Some(&pid)).unwrap();
    let day = "2099-03-02";
    let requests = [
        r#"{"op":"note","visitDate":"2020-01-10","reason":"Igiene","body":"","nextVisitDate":null}"#.to_string(),
        format!(r#"{{"op":"appointment","day":"{day}","startMin":600,"durationMin":30,"reason":""}}"#),
    ];
    for (i, request) in requests.iter().enumerate() {
        let id = format!("{:02x}", i + 1).repeat(16);
        let json = format!(r#"{{"patientId":"{pid}","requestId":"{id}","request":{request}}}"#);
        for _ in 0..2 {
            assert_eq!(phone.post("/scheda", json.as_bytes()), 200, "{request}");
        }
    }
    assert_eq!(c.list_notes(&pid).unwrap().len(), 1);
    assert_eq!(c.list_appointments(day).unwrap().len(), 1);
}

fn phone_wait_end(c: &AppCore) -> PhoneStatus {
    for _ in 0..100 {
        let s = c.phone_status();
        if s.ended.is_some() {
            return s;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("collegamento con il telefono ancora aperto");
}

#[test]
fn foto_dal_telefono_nella_scheda_e_chiusura_al_blocco() {
    let (_dir, c) = core();
    let c = Arc::new(c.with_phone_ip(std::net::Ipv4Addr::LOCALHOST));
    assert_eq!(code(c.phone_start(|_| {}, || {})), ErrorCode::Locked);
    assert_eq!(code(c.phone_patient(Some("x"))), ErrorCode::Locked);
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    assert_eq!(c.phone_status(), PhoneStatus { session: 0, active: false, paired: false, online: false, patient_id: None, received: 0, updates: 0, ended: None });

    let events = Arc::new(Mutex::new(Vec::new()));
    let ev = events.clone();
    let link = c.phone_start(move |s| ev.lock().unwrap().push(s), || {}).unwrap();
    assert_eq!(c.phone_patient(Some(&pid)).unwrap().map(|p| p.name).as_deref(), Some("Rossi Mario"));
    assert!(c.phone_status().active);

    let jpeg = [&[0xFF, 0xD8, 0xFF, 0xE0][..], &data(3000)].concat();
    let pdf = [&b"%PDF-1.7\n"[..], &data(2000)].concat();
    let stl = [&b"solid dente\n"[..], &data(500)].concat();
    let mut phone = PhoneClient::pair(&link, &pid);
    let sent = [
        phone.send(1, "", &jpeg),
        phone.send(2, "Impegnativa ASL.JPG", &jpeg),
        phone.send(3, "scansione.pdf", &pdf),
        phone.send(3, "", &pdf),
        phone.send(3, "arcata superiore.stl", &stl),
        phone.send(3, "note: a/b?.txt", b"testo"),
        phone.send(3, "senza estensione", &jpeg),
        // le foto devono essere JPEG; un tipo sconosciuto o un nome che sfora non passano
        phone.send(1, "", &pdf),
        phone.send(9, "", &jpeg),
        phone.post("/file", &[3, 0, 200, b'a']),
    ];
    assert_eq!(sent, [200, 200, 200, 200, 200, 200, 200, 415, 400, 400]);
    let mut got: Vec<(String, String, String)> = c
        .list_documents(&pid, None)
        .unwrap()
        .into_iter()
        .map(|d| {
            // l'ora cambia: resta solo l'inizio dei nomi automatici
            let name = match d.original_filename.split_once(" dal telefono 20") {
                Some((what, rest)) => format!("{what} dal telefono (ora){}", &rest[rest.len() - 4..]),
                None => d.original_filename,
            };
            (name, d.category_tag, d.mime_type)
        })
        .collect();
    got.sort();
    let want = [
        ("File dal telefono (ora).pdf", "Documenti cartacei", "application/pdf"),
        ("Foto dal telefono (ora).jpg", "Foto", "image/jpeg"),
        ("Impegnativa ASL.jpg", "Documenti cartacei", "image/jpeg"),
        ("arcata superiore.stl", "Altro", "model/stl"),
        ("note_ a b_.txt", "Altro", "text/plain"),
        ("scansione.pdf", "Documenti cartacei", "application/pdf"),
        ("senza estensione", "Foto", "image/jpeg"),
    ];
    let want: Vec<(String, String, String)> = want.iter().map(|(a, b, m)| (a.to_string(), b.to_string(), m.to_string())).collect();
    assert_eq!(got, want);
    let docs = c.list_documents(&pid, None).unwrap();
    let scan = docs.iter().find(|d| d.original_filename == "scansione.pdf").unwrap();
    assert_eq!(&c.open_document(&scan.id).unwrap().1[..], &pdf[..]);
    let from_phone: i64 = c
        .with_db(|db| {
            Ok(db
                .conn()
                .query_row("SELECT count(*) FROM audit_log WHERE action = 'UPLOAD_FILE' AND details = 'from_phone=1'", [], |r| r.get(0))
                .unwrap())
        })
        .unwrap();
    assert_eq!(from_phone, 7);
    let st = c.phone_status();
    assert_eq!((st.patient_id.as_deref(), st.paired, st.received), (Some(pid.as_str()), true, 7));

    c.lock().unwrap();
    let st = phone_wait_end(&c);
    assert_eq!((st.active, st.ended), (false, Some(crate::phone::End::Locked)));
    assert_eq!(events.lock().unwrap().last().unwrap().ended, Some(crate::phone::End::Locked));
    assert!(std::net::TcpStream::connect(&link.address).is_err(), "porta ancora aperta dopo il blocco");
}

/// Dettagli delle righe del registro con quell'azione, in ordine.
fn audit_details(c: &AppCore, action: &str) -> Vec<String> {
    c.with_db(|db| {
        let mut st = db.conn().prepare("SELECT coalesce(details, '') FROM audit_log WHERE action = ?1 ORDER BY id").unwrap();
        Ok(st.query_map([action], |r| r.get(0)).unwrap().map(Result::unwrap).collect())
    })
    .unwrap()
}

#[test]
fn scheda_mandata_al_telefono_nel_registro() {
    let (_dir, c) = core();
    let c = Arc::new(c.with_phone_ip(std::net::Ipv4Addr::LOCALHOST));
    c.setup_vault(PW).unwrap();
    let a = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let b = c.create_patient(&PatientFields::new("Anna", "Bianchi", "1975-01-02", None)).unwrap();
    let mut phone = PhoneClient::pair(&c.phone_start(|_| {}, || {}).unwrap(), &a);
    let from_phone = || audit_details(&c, "VIEW_PATIENT").iter().filter(|d| *d == "from_phone=1").count();
    // nessuna scheda aperta: niente da registrare
    assert!(phone.sealed("/paziente", b"").1.contains(r#""patient":null"#));
    assert_eq!(from_phone(), 0);
    // una riga per ogni cambio di scheda, non a ogni richiesta
    c.phone_patient(Some(&a)).unwrap();
    assert_eq!(from_phone(), 0, "il telefono non l'ha ancora ricevuta");
    for _ in 0..3 {
        assert!(phone.sealed("/paziente", b"").1.contains("1980-05-12"));
    }
    assert_eq!(from_phone(), 1);
    c.phone_patient(Some(&b)).unwrap();
    assert!(phone.sealed("/paziente", b"").1.contains("1975-01-02"));
    assert_eq!(from_phone(), 2);
}

#[test]
fn telefono_scrive_nota_dati_e_anamnesi() {
    let (_dir, c) = core();
    let c = Arc::new(c.with_phone_ip(std::net::Ipv4Addr::LOCALHOST));
    c.setup_vault(PW).unwrap();
    let guardian = crate::db::GuardianFields { role: "genitore", name: "Rossi Luca", fiscal_code: None, phone: None, email: None };
    let pid = c
        .create_patient(&PatientFields {
            phone: Some("333 1234567"),
            birth_place: Some("Roma (RM)"),
            birth_place_code: Some("H501"),
            sex: Some("M"),
            guardian: Some(guardian),
            ..PatientFields::new("Mario", "Rossi", "2015-05-12", Some("RSSMRA15E12H501X"))
        })
        .unwrap();
    let events = Arc::new(Mutex::new(Vec::new()));
    let ev = events.clone();
    let mut phone = PhoneClient::pair(&c.phone_start(move |s| ev.lock().unwrap().push(s), || {}).unwrap(), &pid);
    c.phone_patient(Some(&pid)).unwrap();

    // lettura: i dati da correggere, cifrati; nel registro come apertura dal telefono
    let (status, card) = phone.record(r#"{"op":"read"}"#);
    assert_eq!(status, 200, "{card}");
    let card: serde_json::Value = serde_json::from_str(&card).unwrap();
    assert_eq!((card["lastName"].as_str(), card["phone"].as_str(), card["email"].as_str()), (Some("Rossi"), Some("333 1234567"), Some("")));
    assert_eq!(audit_details(&c, "VIEW_PATIENT").last().unwrap(), "from_phone=1");

    // nota di seduta nel diario
    let note = r#"{"op":"note","visitDate":"2026-01-10","reason":"Igiene","body":"Otturazione 36, controllo tra 6 mesi","nextVisitDate":"2026-07-10"}"#;
    assert_eq!(phone.record(note).0, 200);
    let notes = c.list_notes(&pid).unwrap();
    assert_eq!(
        (notes.len(), notes[0].reason.as_str(), notes[0].body.as_str(), notes[0].next_visit_date.as_deref()),
        (1, "Igiene", "Otturazione 36, controllo tra 6 mesi", Some("2026-07-10"))
    );
    assert_eq!(phone.record(r#"{"op":"note","visitDate":"2026-01-10","reason":" ","body":""}"#).0, 422, "nota vuota");
    assert_eq!(phone.record(r#"{"op":"note","visitDate":"2099-01-01","reason":"","body":"x"}"#).0, 422, "data futura");

    // nome e recapiti: il resto della scheda non si tocca
    let contacts = |email: &str| {
        let base = serde_json::to_string(&c.get_patient(&pid).unwrap().data_version).unwrap();
        format!(r#"{{"op":"contacts","base":{base},"lastName":"Rossi","firstName":"Mario Luigi","phone":"333 1234567","email":"{email}","address":"Via Roma 1, Roma"}}"#)
    };
    let (status, msg) = phone.record(&contacts("non-una-email"));
    assert_eq!((status, msg.as_str()), (422, "Indirizzo email non valido"));
    let (status, card) = phone.record(&contacts("mario@example.com"));
    assert_eq!(status, 200);
    assert!(card.contains(r#""firstName":"Mario Luigi""#) && card.contains("mario@example.com"), "{card}");
    let p = c.get_patient(&pid).unwrap();
    assert_eq!((p.first_name.as_str(), p.email.as_deref(), p.address.as_deref()), ("Mario Luigi", Some("mario@example.com"), Some("Via Roma 1, Roma")));
    assert_eq!((p.birth_date.as_str(), p.fiscal_code.as_deref(), p.birth_place_code.as_deref()), ("2015-05-12", Some("RSSMRA15E12H501X"), Some("H501")));
    assert_eq!(p.guardian.as_ref().map(|g| g.name.as_str()), Some("Rossi Luca"), "il tutore resta");
    // stessi dati: niente da salvare
    assert_eq!(phone.record(&contacts("mario@example.com")).0, 200);

    // anamnesi
    let anamnesis = r#"{"op":"anamnesis","base":null,"allergies":"Penicillina","conditions":"","medications":"Cardioaspirina","clinicalNotes":""}"#;
    assert_eq!(phone.record(anamnesis).0, 200);
    let p = c.get_patient(&pid).unwrap();
    assert_eq!((p.anamnesis.allergies.as_str(), p.anamnesis.medications.as_str()), ("Penicillina", "Cardioaspirina"));
    assert_eq!(phone.record(anamnesis).0, 200);

    // richieste che il telefono non manda mai
    assert_eq!(phone.record(r#"{"op":"delete"}"#).0, 422);
    assert_eq!(phone.record(r#"{"op":"read","birthDate":"1900-01-01"}"#).0, 422);

    // ogni scrittura dal telefono è segnata nel registro
    let updates = audit_details(&c, "UPDATE_PATIENT");
    let from_phone: Vec<&str> = updates.iter().filter(|d| d.ends_with("from_phone=1")).map(String::as_str).collect();
    assert_eq!(from_phone, ["note_added=1;from_phone=1", "from_phone=1", "anamnesis=1;from_phone=1"]);
    // il PC ricarica la scheda solo quando è cambiata: nota, recapiti, anamnesi
    let st = c.phone_status();
    assert_eq!((st.updates, st.received), (3, 0));
    assert_eq!(events.lock().unwrap().iter().map(|s| s.updates).max(), Some(3));
    c.lock().unwrap();
}

/// PC e telefono con la stessa scheda aperta: chi salva per secondo, partendo da dati vecchi,
/// non cancella quello che ha scritto l'altro. Nei due sensi, per anamnesi e recapiti.
#[test]
fn pc_e_telefono_non_si_cancellano_le_modifiche() {
    let (_dir, c) = core();
    let c = Arc::new(c.with_phone_ip(std::net::Ipv4Addr::LOCALHOST));
    c.setup_vault(PW).unwrap();
    let fields = PatientFields::new("Mario", "Rossi", "1980-05-12", None);
    let pid = c.create_patient(&fields).unwrap();
    let mut phone = PhoneClient::pair(&c.phone_start(|_| {}, || {}).unwrap(), &pid);
    c.phone_patient(Some(&pid)).unwrap();
    let json = |(status, body): (u16, String)| -> serde_json::Value {
        assert_eq!(status, 200, "{body}");
        serde_json::from_str(&body).unwrap()
    };
    let anamnesis = |base: &serde_json::Value, allergies: &str, notes: &str| {
        format!(r#"{{"op":"anamnesis","base":{base},"allergies":"{allergies}","conditions":"","medications":"","clinicalNotes":"{notes}"}}"#)
    };
    let contacts = |base: &serde_json::Value, phone: &str, email: &str| {
        format!(r#"{{"op":"contacts","base":{base},"lastName":"Rossi","firstName":"Mario","phone":"{phone}","email":"{email}","address":""}}"#)
    };

    // il telefono legge, poi il PC aggiunge un'allergia e un'email
    let read = json(phone.record(r#"{"op":"read"}"#));
    assert_eq!((&read["anamnesisVersion"], &read["contactsVersion"], &read["conflict"]), (&serde_json::Value::Null, &serde_json::Value::Null, &false.into()));
    let pc = c.save_anamnesis(&pid, None, &AnamnesisFields { allergies: "Penicillina", ..Default::default() }).unwrap();
    c.update_patient(&pid, None, &PatientFields { email: Some("mario@example.com"), ..fields }).unwrap();
    let events = audit_details(&c, "UPDATE_PATIENT").len();

    // il telefono salva partendo dai dati vecchi: rifiutato, con i dati di adesso
    let r = json(phone.record(&anamnesis(&read["anamnesisVersion"], "", "porta bite")));
    assert_eq!((&r["conflict"], r["allergies"].as_str(), r["clinicalNotes"].as_str()), (&true.into(), Some("Penicillina"), Some("")));
    assert_eq!(r["anamnesisVersion"].as_str(), pc.updated_at.as_deref());
    let k = json(phone.record(&contacts(&read["contactsVersion"], "333 1234567", "")));
    assert_eq!((&k["conflict"], k["email"].as_str(), k["phone"].as_str()), (&true.into(), Some("mario@example.com"), Some("")));
    let p = c.get_patient(&pid).unwrap();
    assert_eq!((p.anamnesis, p.email.as_deref(), p.phone), (pc.clone(), Some("mario@example.com"), None));
    assert_eq!(audit_details(&c, "UPDATE_PATIENT").len(), events, "un rifiuto non è una modifica");
    assert_eq!(c.phone_status().updates, 0, "il PC non ha niente da ricaricare");

    // visti i dati di adesso, il telefono salva
    let r = json(phone.record(&anamnesis(&r["anamnesisVersion"], "Penicillina", "porta bite")));
    assert_eq!((&r["conflict"], r["clinicalNotes"].as_str()), (&false.into(), Some("porta bite")));
    let k = json(phone.record(&contacts(&k["contactsVersion"], "333 1234567", "mario@example.com")));
    assert_eq!(k["conflict"], false);

    // ora è il PC a essere indietro: stesso rifiuto
    let stale = c.save_anamnesis(&pid, pc.updated_at.as_deref(), &AnamnesisFields { allergies: "Lattice", ..Default::default() });
    assert_eq!(code(stale), ErrorCode::StaleData);
    assert_eq!(code(c.update_patient(&pid, p.data_version.as_deref(), &fields)), ErrorCode::StaleData);
    let p = c.get_patient(&pid).unwrap();
    assert_eq!((p.anamnesis.allergies.as_str(), p.anamnesis.clinical_notes.as_str()), ("Penicillina", "porta bite"));
    assert_eq!((p.phone.as_deref(), p.email.as_deref()), (Some("333 1234567"), Some("mario@example.com")));

    // risposta persa e stesso invio ripetuto: è già salvato, non un conflitto
    let again = json(phone.record(&anamnesis(&pc.updated_at.clone().into(), "Penicillina", "porta bite")));
    assert_eq!(again["conflict"], false);
    // una visita non fa scadere i moduli aperti
    c.add_note(&pid, &NoteFields { visit_date: "2026-01-10", reason: "Igiene", ..Default::default() }).unwrap();
    assert_eq!(c.get_patient(&pid).unwrap().data_version, p.data_version);

    // archivio bloccato: niente scrittura e niente dati, anche con la versione giusta
    c.lock().unwrap();
    let current = serde_json::Value::from(p.anamnesis.updated_at.clone());
    let refused = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| phone.record(&anamnesis(&current, "", ""))));
    assert!(!matches!(refused, Ok((200, _))), "dopo il blocco il telefono non salva");
    c.unlock(PW).unwrap();
    assert_eq!(c.get_patient(&pid).unwrap().anamnesis, p.anamnesis);

    // nuova sessione e nuovo collegamento: una versione vecchia resta vecchia
    let mut phone = PhoneClient::pair(&c.phone_start(|_| {}, || {}).unwrap(), &pid);
    c.phone_patient(Some(&pid)).unwrap();
    let r = json(phone.record(&anamnesis(&read["anamnesisVersion"], "", "vecchia")));
    assert_eq!((&r["conflict"], r["allergies"].as_str()), (&true.into(), Some("Penicillina")));
    c.lock().unwrap();
}

/// Due omonimi: sul telefono si distinguono per data di nascita, e le allergie sono quelle di
/// adesso anche se si scrivono sul PC a scheda già aperta. Mai nell'indirizzo della pagina.
#[test]
fn il_telefono_distingue_gli_omonimi_e_mostra_le_allergie() {
    let (_dir, c) = core();
    let c = Arc::new(c.with_phone_ip(std::net::Ipv4Addr::LOCALHOST));
    c.setup_vault(PW).unwrap();
    let older = c.create_patient(&PatientFields::new("Mario", "Rossi", "1958-03-14", None)).unwrap();
    let younger = c.create_patient(&PatientFields::new("Mario", "Rossi", "1958-09-02", None)).unwrap();
    let link = c.phone_start(|_| {}, || {}).unwrap();
    assert!(!link.url.contains("Rossi") && !link.url.contains("1958"), "{}", link.url);
    let mut phone = PhoneClient::pair(&link, &older);
    let mut shown = || -> serde_json::Value {
        let (status, body) = phone.sealed("/paziente", b"");
        assert_eq!(status, 200, "{body}");
        serde_json::from_str::<serde_json::Value>(&body).unwrap()["patient"].take()
    };

    let dto = c.phone_patient(Some(&older)).unwrap().unwrap();
    assert_eq!((dto.name.as_str(), dto.birth_date.as_str()), ("Rossi Mario", "1958-03-14"));
    let s = shown();
    assert_eq!((s["name"].as_str(), s["birthDate"].as_str(), s["allergies"].as_str()), (Some("Rossi Mario"), Some("1958-03-14"), Some("")));
    // scritte sul PC con la scheda già aperta: compaiono senza riaprirla
    c.save_anamnesis(&older, None, &AnamnesisFields { allergies: "Penicillina", ..Default::default() }).unwrap();
    assert_eq!(shown()["allergies"], "Penicillina");
    // quelle di un altro paziente non c'entrano
    c.save_anamnesis(&younger, None, &AnamnesisFields { allergies: "Lattice", ..Default::default() }).unwrap();
    assert_eq!(shown()["allergies"], "Penicillina");
    c.phone_patient(Some(&younger)).unwrap();
    let s = shown();
    assert_eq!((s["birthDate"].as_str(), s["allergies"].as_str()), (Some("1958-09-02"), Some("Lattice")));
    c.update_patient(&younger, None, &PatientFields::new("Mario", "Rossi", "1959-09-02", None)).unwrap();
    assert_eq!(shown()["birthDate"], "1959-09-02");
    c.lock().unwrap();
}

#[test]
fn appuntamento_dal_telefono() {
    let (_dir, c) = core();
    let c = Arc::new(c.with_phone_ip(std::net::Ipv4Addr::LOCALHOST));
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let book = |label, start_min| {
        c.add_appointment(&crate::db::AppointmentFields { patient_id: None, label, day: "2099-03-02", start_min, duration_min: 30, reason: "" }).unwrap().id
    };
    book("Bianchi Anna", 540);
    c.set_appointment_status(&book("Verdi", 600), "annullato").unwrap();
    let mut phone = PhoneClient::pair(&c.phone_start(|_| {}, || {}).unwrap(), &pid);
    c.phone_patient(Some(&pid)).unwrap();

    // gli orari occupati, senza nomi; l'annullato ha liberato il suo
    let day = r#"{"op":"day","day":"2099-03-02"}"#;
    assert_eq!(phone.record(day), (200, r#"{"busy":[[540,570]]}"#.to_string()));
    assert_eq!(phone.record(r#"{"op":"day","day":"2099-02-30"}"#).0, 422);

    let add = r#"{"op":"appointment","day":"2099-03-02","startMin":630,"durationMin":45,"reason":"Igiene"}"#;
    assert_eq!(phone.record(add).0, 200);
    let a = c.list_appointments("2099-03-02").unwrap().pop().unwrap();
    assert_eq!((a.patient_id.as_deref(), a.start_min, a.duration_min, a.reason.as_str()), (Some(pid.as_str()), 630, 45, "Igiene"));
    assert_eq!(audit_details(&c, "UPDATE_PATIENT"), ["appointment_added=1;from_phone=1"]);
    assert_eq!(c.phone_status().updates, 1, "il PC ricarica la scheda");
    assert_eq!(phone.record(&add.replace("45", "2")).0, 422, "durata non valida");

    // agenda disattivata: dal telefono né si legge né si scrive, e quello che c'era resta
    c.set_preferences(Preferences { agenda: false, ..c.get_preferences() }).unwrap();
    for req in [day, add] {
        let (status, msg) = phone.record(req);
        assert!(status == 422 && msg.contains("disattivata"), "{msg}");
    }
    assert_eq!(c.list_appointments("2099-03-02").unwrap().len(), 3);
    c.lock().unwrap();
}

#[test]
fn nome_del_paziente_sul_telefono() {
    use super::phone::phone_label;
    assert_eq!(phone_label("  De  Luca ", "Anna Maria"), "De Luca Anna Maria");
    assert_eq!(phone_label("Rossi", ""), "Rossi");
    assert_eq!(phone_label(&"à".repeat(50), &"è".repeat(50)).chars().count(), 60);
}

#[test]
fn nomi_dal_telefono_ripuliti() {
    use super::phone::clean_phone_name;
    assert_eq!(clean_phone_name("  Referto\tpanoramica  "), "Referto panoramica");
    assert_eq!(clean_phone_name(r#"a\b/c:d*e?f"g<h>i|j"#), "a b c_d_e_f_g_h_i_j");
    assert_eq!(clean_phone_name("nome. . ."), "nome");
    assert_eq!(clean_phone_name("esame?.pdf"), "esame_.pdf");
    assert_eq!(clean_phone_name("con.pdf"), "_con.pdf", "nome riservato di Windows");
    assert_eq!(clean_phone_name("riga\nnuova\u{0}"), "riga nuova");
    assert!(clean_phone_name(&"è".repeat(300)).len() <= 120);
    assert_eq!(clean_phone_name(" ... "), "");
}

#[test]
fn telefono_disconnette_o_blocca_l_archivio() {
    let (_dir, c) = core();
    let c = Arc::new(c.with_phone_ip(std::net::Ipv4Addr::LOCALHOST));
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Anna", "Bianchi", "1990-01-01", None)).unwrap();
    let locked = Arc::new(AtomicBool::new(false));

    // "Disconnetti" sul telefono: l'archivio resta aperto
    let mut phone = PhoneClient::pair(&c.phone_start(|_| {}, || {}).unwrap(), &pid);
    assert_eq!(phone.post("/fine", &[7]), 400);
    assert_eq!(phone.post("/fine", &[0]), 200);
    assert_eq!(phone_wait_end(&c).ended, Some(crate::phone::End::PhoneDisconnected));
    assert!(c.list_documents(&pid, None).is_ok());

    // "Disconnetti e blocca l'archivio"
    let l = locked.clone();
    let link = c.phone_start(|_| {}, move || l.store(true, Ordering::SeqCst)).unwrap();
    let mut phone = PhoneClient::pair(&link, &pid);
    assert_eq!(phone.post("/fine", &[1]), 200);
    assert_eq!(phone_wait_end(&c).ended, Some(crate::phone::End::PhoneLocked));
    assert!(locked.load(Ordering::SeqCst));
    assert_eq!(code(c.list_documents(&pid, None)), ErrorCode::Locked);
}

#[test]
fn telefono_segue_le_schede_senza_confonderle() {
    let (_dir, c) = core();
    let c = Arc::new(c.with_phone_ip(std::net::Ipv4Addr::LOCALHOST));
    c.setup_vault(PW).unwrap();
    let new = |first, last| c.create_patient(&PatientFields::new(first, last, "1990-01-01", None)).unwrap();
    let (rossi, bianchi, verdi) = (new("Mario", "Rossi"), new("Anna", "Bianchi"), new("Ugo", "Verdi"));
    let note = r#"{"op":"note","visitDate":"2026-01-10","reason":"Igiene","body":""}"#;
    let jpeg = [&[0xFF, 0xD8, 0xFF, 0xE0][..], &data(300)].concat();

    // collegato senza schede aperte: non può scrivere da nessuna parte
    let mut phone = PhoneClient::pair(&c.phone_start(|_| {}, || {}).unwrap(), &rossi);
    assert_eq!(phone.record(note).0, 422);
    assert_eq!(phone.send(1, "", &jpeg), 422);

    // nota iniziata per Rossi mentre il computer passa a Bianchi: va a Rossi
    c.phone_patient(Some(&rossi)).unwrap();
    c.phone_patient(Some(&bianchi)).unwrap();
    assert_eq!(phone.record(note).0, 200);
    assert_eq!(phone.send(1, "", &jpeg), 200);
    assert_eq!((c.list_notes(&rossi).unwrap().len(), c.list_notes(&bianchi).unwrap().len()), (1, 0));
    assert_eq!((c.list_documents(&rossi, None).unwrap().len(), c.list_documents(&bianchi, None).unwrap().len()), (1, 0));
    assert_eq!(c.phone_status().patient_id.as_deref(), Some(rossi.as_str()), "il computer ricarica quella giusta");

    // una scheda mai aperta durante il collegamento non si legge e non si scrive
    phone.patient = verdi.clone();
    assert_eq!(phone.record(r#"{"op":"read"}"#).0, 422);
    assert_eq!(phone.record(note).0, 422);
    assert!(c.list_notes(&verdi).unwrap().is_empty());

    // dopo il blocco le schede aperte prima non valgono più
    c.lock().unwrap();
    assert!(!c.phone.was_opened(&rossi));
}

#[test]
fn salvare_dal_telefono_rinvia_il_blocco_la_pagina_aperta_no() {
    let (_dir, c) = core();
    let c = Arc::new(c.with_phone_ip(std::net::Ipv4Addr::LOCALHOST));
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Anna", "Bianchi", "1990-01-01", None)).unwrap();
    let mut phone = PhoneClient::pair(&c.phone_start(|_| {}, || {}).unwrap(), &pid);
    c.phone_patient(Some(&pid)).unwrap();
    let note = r#"{"op":"note","visitDate":"2026-01-10","reason":"Igiene","body":""}"#;
    let idle = Duration::from_millis(1500);
    let gap = Duration::from_millis(1000);
    c.keystore.set_idle_timeout(idle);
    c.keep_alive().unwrap();
    std::thread::sleep(gap);
    assert_eq!(phone.record(note).0, 200);
    std::thread::sleep(gap);
    assert!(c.keystore.is_unlocked(), "la nota ha rinviato il blocco");
    // chiedere la scheda aperta o leggere i dati non basta
    assert_eq!(phone.post("/paziente", &[]), 200);
    assert_eq!(phone.record(r#"{"op":"read"}"#).0, 200);
    std::thread::sleep(gap);
    assert!(!c.keystore.is_unlocked(), "pagina aperta senza invii");
    assert_eq!(phone_wait_end(&c).ended, Some(crate::phone::End::Locked));
}

#[test]
fn foto_dal_telefono_non_per_pazienti_nel_cestino_e_disconnetti() {
    let (_dir, c) = core();
    let c = Arc::new(c.with_phone_ip(std::net::Ipv4Addr::LOCALHOST));
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Anna", "Bianchi", "1990-01-01", None)).unwrap();
    let first = c.phone_start(|_| {}, || {}).unwrap();
    let second = c.phone_start(|_| {}, || {}).unwrap();
    assert_eq!(second.session, first.session + 1);
    // la chiusura del primo (arrivata in ritardo) non chiude il secondo
    c.phone_stop(first.session);
    std::thread::sleep(Duration::from_millis(300));
    assert!(c.phone_status().active);
    c.phone_stop(second.session);
    assert_eq!(phone_wait_end(&c).ended, Some(crate::phone::End::Disconnected));
    c.delete_patient(&pid).unwrap();
    assert_eq!(c.phone_patient(Some(&pid)).unwrap(), None, "una scheda nel cestino non si segue");
    assert_eq!(code(c.phone_patient(Some("non-esiste"))), ErrorCode::NotFound);
}

// ───── audit, passata 2: comportamento ai margini ─────

/// Data di oggi più `days` giorni, come la calcola il database (ora locale).
fn audit_day(c: &AppCore, days: i64) -> String {
    let g = c.lock_session();
    let db = &g.as_ref().expect("sessione aperta").db;
    db.conn().query_row("SELECT date('now','localtime', ?1)", [format!("{days:+} days")], |r| r.get(0)).unwrap()
}

fn audit_note<'a>(visit: &'a str, next: Option<&'a str>) -> NoteFields<'a> {
    NoteFields { visit_date: visit, reason: "Controllo", body: "", next_visit_date: next, document_ids: &[], teeth: &[] }
}

fn audit_appt<'a>(patient: Option<&'a str>, label: &'a str, day: &'a str, start: u16, dur: u16) -> crate::db::AppointmentFields<'a> {
    crate::db::AppointmentFields { patient_id: patient, label, day, start_min: start, duration_min: dur, reason: "" }
}

/// Ad archivio bloccato ogni comando che tocca i dati risponde LOCKED (pass 1, punto 1).
#[test]
fn audit_ogni_comando_rifiuta_l_archivio_bloccato() {
    let (dir, c) = core();
    let c = Arc::new(c.with_phone_ip(std::net::Ipv4Addr::LOCALHOST));
    c.setup_vault(PW).unwrap();
    c.confirm_recovery_key().unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let f = dir.join("rx.jpg");
    fs::write(&f, data(100)).unwrap();
    c.upload_documents(&pid, &items(&[s(&f)], "Panoramica"), |_, _| {}).unwrap();
    let doc = c.list_documents(&pid, None).unwrap()[0].id.clone();
    let day = audit_day(&c, 1);
    let appt = c.add_appointment(&audit_appt(Some(&pid), "", &day, 600, 30)).unwrap().id;
    let note = c.add_note(&pid, &audit_note("2020-01-01", None)).unwrap().id;
    let prefs = c.get_preferences();
    let out = outdir(&dir);
    c.lock().unwrap();

    let pf = PatientFields::new("Anna", "Bianchi", "1990-01-01", None);
    let mut got: Vec<(&str, ErrorCode)> = Vec::new();
    macro_rules! chk { ($name:expr, $e:expr) => { got.push(($name, match $e { Ok(_) => ErrorCode::Internal, Err(e) => e.code })); }; }
    chk!("search_patients", c.search_patients("ros", 10));
    chk!("list_patients", c.list_patients("name", 10, 0));
    chk!("create_patient", c.create_patient(&pf));
    chk!("update_patient", c.update_patient(&pid, None, &pf));
    chk!("get_patient", c.get_patient(&pid));
    chk!("delete_patient", c.delete_patient(&pid));
    chk!("restore_patient", c.restore_patient(&pid));
    chk!("restore_patient_without_fiscal_code", c.restore_patient_without_fiscal_code(&pid));
    chk!("list_documents", c.list_documents(&pid, None));
    chk!("delete_document", c.delete_document(&doc));
    chk!("restore_document", c.restore_document(&doc));
    chk!("reassign_document", c.reassign_document(&doc, &pid));
    chk!("update_document_category", c.update_document_category(&doc, "Foto"));
    chk!("list_trash", c.list_trash());
    chk!("upload_documents", c.upload_documents(&pid, &items(&[s(&f)], "Foto"), |_, _| {}));
    chk!("open_document", c.open_document(&doc));
    chk!("export_document", c.export_document(&doc, &out.join("a.jpg")));
    chk!("export_patient_zip", c.export_patient_zip(&pid, &out.join("a.zip")));
    chk!("list_notes", c.list_notes(&pid));
    chk!("add_note", c.add_note(&pid, &audit_note("2020-01-01", None)));
    chk!("update_note", c.update_note(&note, &audit_note("2020-01-02", None)));
    chk!("delete_note", c.delete_note(&note));
    chk!("list_recalls", c.list_recalls());
    chk!("list_appointments", c.list_appointments(&day));
    chk!("add_appointment", c.add_appointment(&audit_appt(None, "Tizio", &day, 700, 30)));
    chk!("update_appointment", c.update_appointment(&appt, &audit_appt(Some(&pid), "", &day, 640, 30)));
    chk!("set_appointment_status", c.set_appointment_status(&appt, "annullato"));
    chk!("delete_appointment", c.delete_appointment(&appt));
    chk!("get_stats", c.get_stats());
    chk!("save_anamnesis", c.save_anamnesis(&pid, None, &AnamnesisFields::default()));
    chk!("export_archive_zip", c.export_archive_zip(PW, &out.join("tutto.zip")));
    chk!("prepare_uninstall", c.prepare_uninstall(true, Some(PW)));
    chk!("backup_config", c.backup_config());
    chk!("set_tooth", c.set_tooth(&pid, 36, &["carie".to_string()]));
    chk!("set_document_teeth", c.set_document_teeth(&doc, &[36]));
    chk!("set_document_rotation", c.set_document_rotation(&doc, 90));
    chk!("record_document_print", c.record_document_print(&doc));
    chk!("set_privacy", c.set_privacy(&pid, Some("2020-01-01"), None));
    chk!("print_templates", c.print_templates());
    chk!("set_print_templates", c.set_print_templates(PrintTemplates::default()));
    chk!("trash_settings", c.trash_settings());
    chk!("set_trash_settings", c.set_trash_settings(PW, Some(30), true));
    chk!("export_audit_csv", c.export_audit_csv(&out.join("r.csv"), None, None));
    chk!("preview_import", c.preview_import(&out));
    chk!("import_directory", c.import_directory(&out, |_, _| {}));
    chk!("maintenance", c.maintenance());
    chk!("purge_trash", c.purge_trash(Some(PW), std::slice::from_ref(&doc), &[]));
    chk!("set_preferences", c.set_preferences(prefs.clone()));
    chk!("backup_status", c.backup_status());
    chk!("audit_status", c.audit_status());
    chk!("verify_audit_now", c.verify_audit_now());
    chk!("system_info", c.system_info());
    chk!("verify_archive", c.verify_archive(|_, _| {}));
    chk!("list_quarantine", c.list_quarantine());
    chk!("open_quarantined", c.open_quarantined("x.enc"));
    chk!("restore_quarantined", c.restore_quarantined("x.enc", &pid, "a.jpg", "Foto"));
    chk!("export_logs", c.export_logs(&out.join("log.zip")));
    chk!("keep_alive", c.keep_alive());
    chk!("regenerate_recovery_key", c.regenerate_recovery_key(PW));
    chk!("confirm_recovery_key", c.confirm_recovery_key());
    chk!("change_password", c.change_password(PW, "un'altra password lunga"));
    chk!("phone_start", c.phone_start(|_| {}, || {}));
    chk!("phone_patient", c.phone_patient(Some(&pid)));
    let wrong: Vec<_> = got.iter().filter(|(_, e)| *e != ErrorCode::Locked).collect();
    assert!(wrong.is_empty(), "comandi che non rispondono LOCKED ad archivio bloccato: {wrong:?}");
    assert!(!out.join("a.jpg").exists() && !out.join("a.zip").exists() && !out.join("tutto.zip").exists());
    assert!(!dir.join(crate::commands::uninstall::DELETE_DATA_MARKER).exists());
    c.unlock(PW).unwrap();
    assert_eq!(c.list_documents(&pid, None).unwrap().len(), 1, "nulla è cambiato");
    assert_eq!(c.get_patient(&pid).unwrap().first_name, "Mario");
}

/// Nomi con caratteri strani, lunghezze e date di nascita ai limiti.
#[test]
fn audit_dati_del_paziente_ai_margini() {
    let (_dir, c) = core();
    c.setup_vault(PW).unwrap();
    let new = |first: &str, last: &str, birth: &str, cf: Option<&str>| c.create_patient(&PatientFields::new(first, last, birth, cf));
    // obbligatori: vuoti o solo spazi
    assert_eq!(code(new("", "Rossi", "1980-01-01", None)), ErrorCode::InvalidInput);
    assert_eq!(code(new(" \t\n", "Rossi", "1980-01-01", None)), ErrorCode::InvalidInput);
    // lunghezza: 100 caratteri sì, 101 no, 10k e 1 MB no
    assert!(new(&"a".repeat(100), "Rossi", "1980-01-01", None).is_ok());
    assert_eq!(code(new(&"a".repeat(101), "Rossi", "1980-01-01", None)), ErrorCode::InvalidInput);
    assert_eq!(code(new(&"a".repeat(10_000), "Rossi", "1980-01-01", None)), ErrorCode::InvalidInput);
    assert_eq!(code(new("Mario", &"é".repeat(1 << 20), "1980-01-01", None)), ErrorCode::InvalidInput);
    // date: 29 febbraio solo negli anni bisestili; dal 1900 a oggi
    assert!(new("Bis", "Sesto", "2024-02-29", None).is_ok());
    for bad in ["2023-02-29", "1900-02-29", "1899-12-31", "9999-12-31", "2024-13-01", "2024-1-1", "", "oggi"] {
        assert_eq!(code(new("Data", "Errata", bad, None)), ErrorCode::InvalidInput, "{bad}");
    }
    assert!(new("Primo", "Novecento", "1900-01-01", None).is_ok());
    let tomorrow = audit_day(&c, 1);
    assert_eq!(code(new("Non", "Nato", &tomorrow, None)), ErrorCode::InvalidInput);
    assert!(new("Nato", "Oggi", &audit_day(&c, 0), None).is_ok());
    // codice fiscale: normalizzato, 16 alfanumerici; il carattere di controllo non è verificato
    // (né qui né nell'interfaccia, `patientValidation.ts:171`)
    let id = new("Mario", "Verdi", "1980-01-01", Some(" rss mra 80a01 h501u ")).unwrap();
    assert_eq!(c.get_patient(&id).unwrap().fiscal_code.as_deref(), Some("RSSMRA80A01H501U"));
    assert!(new("Mario", "Neri", "1980-01-01", Some("RSSMRA80A01H501A")).is_ok(), "controllo sbagliato, accettato come in UI");
    assert_eq!(code(new("Mario", "Gialli", "1980-01-01", Some("RSSMRA80A01H501"))), ErrorCode::InvalidInput);
    assert_eq!(code(new("Mario", "Gialli", "1980-01-01", Some("RSSMRA80A01H50-U"))), ErrorCode::InvalidInput);
    // UUID non validi o di nessuno
    assert_eq!(code(c.get_patient("non-un-uuid")), ErrorCode::NotFound);
    assert_eq!(code(c.get_patient(&uuid::Uuid::new_v4().to_string())), ErrorCode::NotFound);
    assert_eq!(code(c.delete_patient("")), ErrorCode::NotFound);
}

/// NUL, caratteri di controllo, segni di direzione e emoji nei nomi e nelle note.
#[test]
fn audit_caratteri_di_controllo_nei_nomi_e_nelle_note() {
    let (_dir, c) = core();
    c.setup_vault(PW).unwrap();
    let mut accepted = Vec::new();
    for (label, name) in [("NUL", "Ma\0rio"), ("ESC", "Ma\u{1b}[31mrio"), ("CR", "Ma\rrio"), ("RLO", "Ma\u{202e}oir"), ("BOM", "\u{feff}Mario")] {
        if c.create_patient(&PatientFields::new(name, "Rossi", "1980-01-01", None)).is_ok() {
            accepted.push(label);
        }
    }
    let emoji = c.create_patient(&PatientFields::new("Mario 😀", "Rossi", "1980-01-01", None)).unwrap();
    assert_eq!(c.get_patient(&emoji).unwrap().first_name, "Mario 😀");
    let n = c.add_note(&emoji, &NoteFields { body: "riga\0nascosta\u{202e}", ..audit_note("2020-01-01", None) });
    eprintln!("nomi accettati con caratteri di controllo: {accepted:?}; nota con NUL: {:?}", n.as_ref().map(|_| "accettata"));
    assert!(accepted.is_empty(), "nomi con caratteri di controllo accettati: {accepted:?}");
}

/// Agenda: mezzanotte, durate, stati e richiami che spariscono e tornano (README, riga 70).
#[test]
fn audit_agenda_margini_stati_e_richiami() {
    let (_dir, c) = core();
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let today = audit_day(&c, 0);
    let soon = audit_day(&c, 10);
    let later = audit_day(&c, 5);
    // ai margini
    assert_eq!(code(c.add_appointment(&audit_appt(Some(&pid), "", &later, 1435, 10))), ErrorCode::InvalidInput, "oltre la mezzanotte");
    assert!(c.add_appointment(&audit_appt(Some(&pid), "", &later, 1435, 5)).is_ok(), "finisce a mezzanotte");
    assert_eq!(code(c.add_appointment(&audit_appt(Some(&pid), "", &later, 600, 0))), ErrorCode::InvalidInput, "durata zero");
    assert_eq!(code(c.add_appointment(&audit_appt(Some(&pid), "", &later, 1440, 5))), ErrorCode::InvalidInput);
    assert_eq!(code(c.add_appointment(&audit_appt(Some(&pid), "", &later, u16::MAX, 5))), ErrorCode::InvalidInput);
    assert_eq!(code(c.add_appointment(&audit_appt(Some(&pid), "", "2023-02-29", 600, 30))), ErrorCode::InvalidInput);
    assert_eq!(code(c.add_appointment(&audit_appt(None, "  ", &later, 600, 30))), ErrorCode::InvalidInput, "senza nome né scheda");
    assert_eq!(code(c.add_appointment(&audit_appt(Some(&pid), "Tizio", &later, 600, 30))), ErrorCode::InvalidInput, "tutte e due");
    assert_eq!(code(c.add_appointment(&audit_appt(Some("nessuno"), "", &later, 600, 30))), ErrorCode::NotFound);
    for a in c.list_appointments(&later).unwrap() {
        c.delete_appointment(&a.id).unwrap();
    }
    // stati: futuro mai completato o assente
    let fut = c.add_appointment(&audit_appt(Some(&pid), "", &later, 600, 30)).unwrap().id;
    assert_eq!(code(c.set_appointment_status(&fut, "completato")), ErrorCode::InvalidInput);
    assert_eq!(code(c.set_appointment_status(&fut, "assente")), ErrorCode::InvalidInput);
    assert_eq!(code(c.set_appointment_status(&fut, "boh")), ErrorCode::InvalidInput);
    c.set_appointment_status(&fut, "annullato").unwrap();
    c.set_appointment_status(&fut, "fissato").unwrap();
    // update e delete (pass 1: senza test)
    let moved = c.update_appointment(&fut, &audit_appt(None, "Telefonata", &later, 900, 15)).unwrap();
    assert_eq!((moved.patient_id, moved.name.as_str(), moved.start_min), (None, "Telefonata", 900));
    c.delete_appointment(&fut).unwrap();
    assert_eq!(code(c.delete_appointment(&fut)), ErrorCode::NotFound, "doppia eliminazione");
    assert_eq!(code(c.update_appointment(&fut, &audit_appt(None, "X", &later, 900, 15))), ErrorCode::NotFound);

    // richiami
    c.add_note(&pid, &audit_note(&today, Some(&soon))).unwrap();
    let due = |c: &AppCore| c.list_recalls().unwrap().iter().any(|r| r.patient_id == pid);
    assert!(due(&c), "richiamo da fare");
    let a = c.add_appointment(&audit_appt(Some(&pid), "", &later, 600, 30)).unwrap().id;
    assert!(!due(&c), "con un appuntamento fissato esce dai richiami");
    c.set_appointment_status(&a, "annullato").unwrap();
    assert!(due(&c), "annullato: il richiamo torna");
    let t = c.add_appointment(&audit_appt(Some(&pid), "", &today, 1430, 5)).unwrap().id;
    assert!(!due(&c));
    c.set_appointment_status(&t, "assente").unwrap();
    assert!(due(&c), "assente: il richiamo torna");
    // un paziente nel cestino non compare, e il suo appuntamento non si modifica
    c.delete_patient(&pid).unwrap();
    assert!(!due(&c));
    assert_eq!(code(c.set_appointment_status(&a, "fissato")), ErrorCode::PatientInTrash);
}

/// Cestino: doppie operazioni, riassegnazione verso il cestino, eliminazione definitiva.
#[test]
fn audit_cestino_doppie_operazioni_e_definitivo() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    c.set_trash_settings(PW, None, false).unwrap(); // svuotamento senza password
    let a = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let b = c.create_patient(&PatientFields::new("Anna", "Bianchi", "1990-01-01", None)).unwrap();
    let f = dir.join("rx.jpg");
    fs::write(&f, data(100)).unwrap();
    c.upload_documents(&a, &items(&[s(&f)], "Panoramica"), |_, _| {}).unwrap();
    let doc = c.list_documents(&a, None).unwrap()[0].id.clone();

    c.delete_document(&doc).unwrap();
    let again = c.delete_document(&doc);
    c.restore_document(&doc).unwrap();
    let restore_again = c.restore_document(&doc);
    eprintln!("doppia eliminazione: {:?}; doppio ripristino: {:?}", again.as_ref().err().map(|e| e.code), restore_again.as_ref().err().map(|e| e.code));
    assert!(again.is_err() && restore_again.is_err(), "le operazioni ripetute non devono riuscire in silenzio");

    c.delete_patient(&b).unwrap();
    assert_eq!(code(c.reassign_document(&doc, &b)), ErrorCode::PatientInTrash);
    assert_eq!(code(c.reassign_document(&doc, &a)), ErrorCode::InvalidState, "stesso paziente");
    assert_eq!(code(c.reassign_document(&doc, "nessuno")), ErrorCode::NotFound);
    c.restore_patient(&b).unwrap();
    assert!(c.restore_patient(&b).is_err(), "doppio ripristino del paziente");

    // documento dell'informativa poi eliminato definitivamente: il riferimento si svuota
    c.set_privacy(&a, Some("2020-01-01"), Some(&doc)).unwrap();
    assert_eq!(code(c.set_privacy(&b, Some("2020-01-01"), Some(&doc))), ErrorCode::InvalidInput, "documento di un altro");
    c.delete_document(&doc).unwrap();
    c.purge_trash(None, std::slice::from_ref(&doc), &[]).unwrap();
    assert_eq!(c.get_patient(&a).unwrap().privacy.document_id, None);
    assert_eq!(code(c.restore_document(&doc)), ErrorCode::NotFound, "dopo l'eliminazione definitiva");
    assert_eq!(code(c.open_document(&doc)), ErrorCode::NotFound);
    let again = c.purge_trash(None, std::slice::from_ref(&doc), &[]);
    eprintln!("eliminazione definitiva ripetuta: {again:?}");
}

/// Odontogramma, denti dei documenti e modelli di stampa (pass 1: senza test).
#[test]
fn audit_denti_e_modelli_di_stampa() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    for t in [0u8, 9, 10, 19, 29, 49, 50, 56, 66, 86, 91, 255] {
        assert_eq!(code(c.set_tooth(&pid, t, &["carie".into()])), ErrorCode::InvalidInput, "dente {t}");
    }
    for t in [11u8, 18, 48, 51, 55, 85] {
        assert!(c.set_tooth(&pid, t, &["carie".into()]).is_ok(), "dente {t}");
    }
    assert_eq!(code(c.set_tooth(&pid, 36, &["rotto".into()])), ErrorCode::InvalidInput);
    assert_eq!(c.set_tooth(&pid, 36, &["corona".into(), "carie".into(), "carie".into()]).unwrap(), vec!["carie", "corona"]);
    assert!(c.set_tooth(&pid, 36, &[]).unwrap().is_empty(), "sano");
    assert_eq!(code(c.set_tooth("nessuno", 36, &[])), ErrorCode::NotFound);
    let f = dir.join("rx.jpg");
    fs::write(&f, data(100)).unwrap();
    c.upload_documents(&pid, &items(&[s(&f)], "Panoramica"), |_, _| {}).unwrap();
    let doc = c.list_documents(&pid, None).unwrap()[0].id.clone();
    assert_eq!(c.set_document_teeth(&doc, &[37, 36, 36]).unwrap(), vec![36, 37]);
    assert_eq!(code(c.set_document_teeth(&doc, &[99])), ErrorCode::InvalidInput);
    // privacy: date ai margini
    assert_eq!(code(c.set_privacy(&pid, Some("1989-12-31"), None)), ErrorCode::InvalidInput);
    assert_eq!(code(c.set_privacy(&pid, Some(&audit_day(&c, 2)), None)), ErrorCode::InvalidInput);
    assert_eq!(code(c.set_privacy(&pid, None, Some(&doc))), ErrorCode::InvalidInput, "documento senza data");
    // modelli
    assert_eq!(c.print_templates().unwrap(), PrintTemplates::default());
    let t = c.set_print_templates(PrintTemplates { consent: Some("Io sottoscritto…".into()), privacy: Some("   ".into()) }).unwrap();
    assert_eq!(t, PrintTemplates { consent: Some("Io sottoscritto…".into()), privacy: None });
    assert_eq!(c.print_templates().unwrap(), t, "riletto dal file");
    assert!(c.set_print_templates(PrintTemplates { consent: Some("x".repeat(20_000)), privacy: None }).is_ok());
    assert_eq!(code(c.set_print_templates(PrintTemplates { consent: Some("x".repeat(20_001)), privacy: None })), ErrorCode::InvalidInput);
    assert_eq!(c.print_templates().unwrap().consent.unwrap().len(), 20_000, "il rifiuto non tocca il file");
    // file rovinato: si torna ai modelli di serie, senza errori
    fs::write(dir.join(TEMPLATES_FILE), b"{rotto").unwrap();
    assert_eq!(c.print_templates().unwrap(), PrintTemplates::default());
}

/// Che cosa succede a un nome con caratteri di controllo quando esce dall'archivio.
#[test]
fn audit_nomi_con_caratteri_di_controllo_negli_export() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let out = outdir(&dir);
    // oggi un nome così si rifiuta; un archivio di prima può però averlo già
    assert_eq!(code(c.create_patient(&PatientFields::new("Ma\0rio\u{202e}", "Ros\rsi\u{1b}[2J", "1980-01-01", None))), ErrorCode::InvalidInput);
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-01-01", None)).unwrap();
    c.with_db(|db| {
        db.conn()
            .execute("UPDATE patients SET first_name = ?1, last_name = ?2 WHERE id = ?3", rusqlite::params!["Ma\0rio\u{202e}", "Ros\rsi\u{1b}[2J", pid])
            .unwrap();
        Ok(())
    })
    .unwrap();
    let f = dir.join("rx.jpg");
    fs::write(&f, data(100)).unwrap();
    c.upload_documents(&pid, &items(&[s(&f)], "Panoramica"), |_, _| {}).unwrap();
    let zip = out.join("p.zip");
    let r = c.export_patient_zip(&pid, &zip);
    eprintln!("export ZIP: {:?}", r.as_ref().map(|_| ()).map_err(|e| e.code));
    assert!(r.is_ok(), "export del paziente fallito");
    let mut a = zip::ZipArchive::new(File::open(&zip).unwrap()).unwrap();
    let names: Vec<String> = (0..a.len()).map(|i| a.by_index(i).unwrap().name().unwrap().to_string()).collect();
    eprintln!("voci del ZIP: {names:?}");
    let mut txt = String::new();
    std::io::Read::read_to_string(&mut a.by_name("00_Scheda_paziente.txt").unwrap(), &mut txt).unwrap();
    eprintln!("scheda: {:?}", txt.chars().take(300).collect::<String>());
    assert!(!names.iter().any(|n| n.chars().any(char::is_control)), "nomi di file con caratteri di controllo");
    assert!(!txt.contains('\0') && !txt.contains('\u{1b}'), "caratteri di controllo nella scheda esportata");
}

/// Il telefono non scrive su una scheda mai aperta sul PC, nemmeno se ne conosce l'id.
#[test]
fn audit_telefono_su_scheda_non_aperta() {
    let (dir, c) = core();
    let c = Arc::new(c.with_phone_ip(std::net::Ipv4Addr::LOCALHOST));
    c.setup_vault(PW).unwrap();
    let a = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let b = c.create_patient(&PatientFields::new("Anna", "Bianchi", "1990-01-01", None)).unwrap();
    let mut phone = PhoneClient::pair(&c.phone_start(|_| {}, || {}).unwrap(), &a);
    c.phone_patient(Some(&a)).unwrap();
    phone.patient = b.clone();
    let note = r#"{"op":"note","visitDate":"2020-01-10","reason":"Igiene","body":"","nextVisitDate":null}"#;
    let (status, _) = phone.record(note);
    assert_ne!(status, 200, "nota su una scheda non aperta");
    assert_ne!(phone.record(r#"{"op":"read"}"#).0, 200, "lettura di una scheda non aperta");
    assert_ne!(phone.send(1, "foto.jpg", &[0xFF, 0xD8, 0xFF, 0xE0, 0, 0, 0xFF, 0xD9]), 200);
    assert!(c.list_notes(&b).unwrap().is_empty());
    assert!(c.list_documents(&b, None).unwrap().is_empty());
    // aperta e poi chiusa sul PC (un'altra scheda in primo piano): resta tra quelle ammesse
    c.phone_patient(Some(&b)).unwrap();
    c.phone_patient(Some(&a)).unwrap();
    let (status, _) = phone.record(note);
    eprintln!("scheda aperta prima e ora non più in primo piano: {status}");
    drop(dir);
}

/// Stesso numero d'invio con un file diverso: il PC risponde come la prima volta e non salva.
#[test]
fn audit_telefono_stesso_invio_file_diverso() {
    let (_dir, c) = core();
    let c = Arc::new(c.with_phone_ip(std::net::Ipv4Addr::LOCALHOST));
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let mut phone = PhoneClient::pair(&c.phone_start(|_| {}, || {}).unwrap(), &pid);
    c.phone_patient(Some(&pid)).unwrap();
    let id = pid.as_bytes();
    let file = |n: u8| [&[0xFF, 0xD8, 0xFF, 0xE0][..], &[n; 64], &[0xFF, 0xD9]].concat();
    let req = |f: &[u8]| [&[7u8; 16][..], &[1, id.len() as u8], id, &[8], b"foto.jpg", f].concat();
    assert_eq!(phone.post("/file", &req(&file(1))), 200);
    assert_eq!(phone.post("/file", &req(&file(2))), 200, "stesso numero, contenuto diverso");
    let docs = c.list_documents(&pid, None).unwrap();
    assert_eq!(docs.len(), 1, "salvato una volta sola");
    let (_, bytes) = c.open_document(&docs[0].id).unwrap();
    assert_eq!(&bytes[..], &file(1)[..], "resta il primo: il secondo è stato scartato senza dirlo");
}

/// Dal telefono valgono gli stessi limiti di testo del PC.
#[test]
fn audit_telefono_limiti_di_testo() {
    let (_dir, c) = core();
    let c = Arc::new(c.with_phone_ip(std::net::Ipv4Addr::LOCALHOST));
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let mut phone = PhoneClient::pair(&c.phone_start(|_| {}, || {}).unwrap(), &pid);
    c.phone_patient(Some(&pid)).unwrap();
    let base = serde_json::to_string(&c.get_patient(&pid).unwrap().data_version).unwrap();
    let long = "a".repeat(10_000);
    let req = format!(r#"{{"op":"contacts","base":{base},"lastName":"Rossi","firstName":"{long}","phone":"","email":"","address":""}}"#);
    let (status, msg) = phone.record(&req);
    eprintln!("nome di 10k caratteri dal telefono: {status} {}", msg.chars().take(80).collect::<String>());
    assert_ne!(status, 200, "nome di 10k caratteri accettato dal telefono");
    assert_eq!(c.get_patient(&pid).unwrap().first_name, "Mario");
    // il PC lo rifiuta
    assert_eq!(code(c.update_patient(&pid, None, &PatientFields::new(&long, "Rossi", "1980-05-12", None))), ErrorCode::InvalidInput);
    // campi sconosciuti e tipi sbagliati
    let odd = [
        phone.record(r#"{"op":"read","extra":1}"#).0,
        phone.record(r#"{"op":"note","visitDate":20200110,"reason":"x","body":""}"#).0,
        phone.record(r#"{"op":"boh"}"#).0,
    ];
    eprintln!("campo in più, tipo sbagliato, operazione sconosciuta: {odd:?}");
    assert!(odd.iter().all(|s| (400..500).contains(s)), "richieste malformate accettate: {odd:?}");
    assert_eq!(c.list_notes(&pid).unwrap().len(), 0);
    // corpo oltre 256 KB
    let big = format!(r#"{{"op":"note","visitDate":"2020-01-10","reason":"x","body":"{}"}}"#, "b".repeat(300 * 1024));
    assert_eq!(phone.record(&big).0, 413);
    assert!(c.phone_status().active, "rifiuti di contenuto non chiudono il collegamento");
}

/// Telefono e PC che salvano la stessa scheda nello stesso momento: niente errori inattesi
/// e registro integro.
#[test]
fn audit_telefono_e_pc_insieme_sulla_stessa_scheda() {
    let (_dir, c) = core();
    let c = Arc::new(c.with_phone_ip(std::net::Ipv4Addr::LOCALHOST));
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let mut phone = PhoneClient::pair(&c.phone_start(|_| {}, || {}).unwrap(), &pid);
    c.phone_patient(Some(&pid)).unwrap();
    let pc = {
        let c = c.clone();
        let pid = pid.clone();
        std::thread::spawn(move || {
            let mut errors = Vec::new();
            for i in 0..40 {
                let note = format!("PC {i}");
                if let Err(e) = c.add_note(&pid, &NoteFields { reason: &note, ..audit_note("2020-01-10", None) }) {
                    errors.push(e.code);
                }
            }
            errors
        })
    };
    let mut statuses = Vec::new();
    for i in 0..40 {
        let s = phone.record(&format!(r#"{{"op":"note","visitDate":"2020-01-11","reason":"Tel {i}","body":""}}"#)).0;
        statuses.push(s);
    }
    let errors = pc.join().unwrap();
    assert!(errors.is_empty(), "errori del PC: {errors:?}");
    assert!(statuses.iter().all(|s| *s == 200), "risposte al telefono: {statuses:?}");
    assert_eq!(c.list_notes(&pid).unwrap().len(), 80);
    assert!(c.verify_audit_now().unwrap().ok, "registro integro");
}

/// Snapshot periodico durante un caricamento lungo, e blocco durante un export.
#[test]
fn audit_snapshot_durante_il_caricamento_e_blocco_durante_l_export() {
    let (dir, c) = core();
    let c = Arc::new(c.with_snapshot_dir(&dir.join("staging")));
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let files: Vec<String> = (0..6)
        .map(|i| {
            let f = dir.join(format!("scan{i}.bin"));
            fs::write(&f, data(8 << 20)).unwrap();
            s(&f)
        })
        .collect();
    let up = {
        let c = c.clone();
        let pid = pid.clone();
        let files = files.clone();
        std::thread::spawn(move || c.upload_documents(&pid, &items(&files, "Panoramica"), |_, _| {}))
    };
    let mut snaps = 0;
    while !up.is_finished() {
        c.snapshot_db().unwrap();
        snaps += 1;
    }
    let rep = up.join().unwrap().unwrap();
    eprintln!("snapshot durante il caricamento: {snaps}");
    eprintln!("caricamento: {} ok, falliti {:?}", rep.uploaded.len(), rep.failed);
    assert_eq!((rep.uploaded.len(), rep.failed.len()), (6, 0));
    let r = c.verify_archive(|_, _| {}).unwrap();
    assert!(r.problems.is_empty() && r.checked == 6, "{r:?}");

    // blocco mentre l'export ZIP è in corso: niente file in chiaro a metà
    let out = outdir(&dir);
    let zip = out.join("p.zip");
    let ex = {
        let c = c.clone();
        let pid = pid.clone();
        let zip = zip.clone();
        std::thread::spawn(move || c.export_patient_zip(&pid, &zip))
    };
    std::thread::sleep(Duration::from_millis(30));
    c.lock().unwrap();
    let res = ex.join().unwrap();
    eprintln!("export con blocco a metà: {:?}", res.as_ref().map(|_| ()).map_err(|e| e.code));
    if res.is_err() {
        assert!(!zip.exists(), "export interrotto ma il file in chiaro resta");
        let leftovers: Vec<_> = fs::read_dir(&out).unwrap().flatten().map(|e| e.file_name()).collect();
        assert!(leftovers.is_empty(), "file parziali rimasti: {leftovers:?}");
    }
}

/// Destinazioni degli export che girano intorno al controllo: prefisso `\\?\` e giunzioni.
#[test]
fn audit_export_verso_la_cartella_dei_dati_per_vie_traverse() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let verbatim = PathBuf::from(format!(r"\\?\{}", dir.join("vault").display()));
    assert_eq!(code(c.export_patient_zip(&pid, &verbatim.join("x.zip"))), ErrorCode::InvalidInput, "prefisso \\\\?\\");
    let upper = PathBuf::from(dir.to_string_lossy().to_uppercase()).join("x.zip");
    assert_eq!(code(c.export_patient_zip(&pid, &upper)), ErrorCode::InvalidInput, "maiuscole");
    let dotted = dir.join("vault").join("..").join("x.zip");
    assert_eq!(code(c.export_patient_zip(&pid, &dotted)), ErrorCode::InvalidInput, "..");
    // giunzione fuori dalla cartella dei dati che punta dentro (non servono privilegi)
    let out = outdir(&dir);
    let link = out.join("ponte");
    let ok = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&link).arg(&dir).output().map(|o| o.status.success()).unwrap_or(false);
    if ok {
        assert_eq!(code(c.export_patient_zip(&pid, &link.join("x.zip"))), ErrorCode::InvalidInput, "giunzione");
        assert!(!dir.join("x.zip").exists());
        fs::remove_dir(&link).ok();
    } else {
        eprintln!("mklink /J non disponibile: giunzione non provata");
    }
}

/// Caricamenti di 0 byte e ai multipli di 1 MiB ± 1 (dimensione dei blocchi cifrati).
#[test]
fn audit_caricamenti_ai_confini_dei_blocchi() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let mib = 1 << 20;
    let sizes = [0usize, 1, mib - 1, mib, mib + 1, 2 * mib - 1, 2 * mib, 2 * mib + 1];
    let paths: Vec<String> = sizes
        .iter()
        .map(|n| {
            let f = dir.join(format!("f{n}.bin"));
            fs::write(&f, data(*n)).unwrap();
            s(&f)
        })
        .collect();
    let rep = c.upload_documents(&pid, &items(&paths, "Panoramica"), |_, _| {}).unwrap();
    eprintln!("caricati {}, rifiutati {:?}", rep.uploaded.len(), rep.failed.iter().map(|f| (&f.name, f.code)).collect::<Vec<_>>());
    let out = outdir(&dir);
    for d in c.list_documents(&pid, None).unwrap() {
        let dest = out.join(&d.original_filename);
        c.export_document(&d.id, &dest).unwrap();
        let bytes = fs::read(&dest).unwrap();
        let n: usize = d.original_filename.trim_start_matches('f').trim_end_matches(".bin").parse().unwrap();
        assert_eq!(&bytes[..], &data(n)[..], "{}", d.original_filename);
    }
    assert_eq!(rep.uploaded.len() + rep.failed.len(), sizes.len());
    assert!(rep.failed.iter().all(|f| f.name == "f0.bin"), "solo il file vuoto può essere rifiutato");
    let r = c.verify_archive(|_, _| {}).unwrap();
    assert!(r.problems.is_empty(), "{r:?}");
}

// ───── audit, passata 3: confini di sicurezza ─────

/// `\\localhost\C$\...`: la stessa cartella dei dati vista da una condivisione amministrativa.
fn audit_admin_share(p: &Path) -> Option<PathBuf> {
    let full = fs::canonicalize(p).ok()?;
    let s = full.to_string_lossy().trim_start_matches(r"\\?\").to_string();
    let (drive, rest) = s.split_once(":\\")?;
    let unc = PathBuf::from(format!(r"\\localhost\{drive}$\{rest}"));
    fs::metadata(&unc).ok().map(|_| unc)
}

/// Le destinazioni in chiaro non devono finire nella cartella dei dati, comunque la si scriva.
#[test]
fn audit_p3_export_nella_cartella_dei_dati_da_una_condivisione() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let f = dir.join("rx.jpg");
    fs::write(&f, data(100)).unwrap();
    c.upload_documents(&pid, &items(&[s(&f)], "Panoramica"), |_, _| {}).unwrap();
    let doc = c.list_documents(&pid, None).unwrap()[0].id.clone();
    let Some(unc) = audit_admin_share(&dir) else {
        eprintln!("condivisione amministrativa non raggiungibile: caso non provato");
        return;
    };
    eprintln!("cartella dei dati come condivisione: {}", unc.display());
    let r1 = c.export_patient_zip(&pid, &unc.join("vault").join("paziente.zip"));
    let r2 = c.export_document(&doc, &unc.join("logs-rx.jpg"));
    let leaked: Vec<_> = [dir.join("vault").join("paziente.zip"), dir.join("logs-rx.jpg")].into_iter().filter(|p| p.exists()).collect();
    eprintln!("export via UNC: zip {:?}, documento {:?}, file in chiaro nella cartella dei dati: {leaked:?}", r1.as_ref().err().map(|e| e.code), r2.as_ref().err().map(|e| e.code));
    assert!(leaked.is_empty(), "file in chiaro scritti nella cartella dei dati: {leaked:?}");
}

/// Destinazioni di dispositivo, percorsi lunghi e nomi riservati: errori puliti, mai un panic.
#[test]
fn audit_p3_destinazioni_strane() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    for dest in [r"\\.\NUL", r"\\.\PhysicalDrive0\x.zip", r"\\nessun-server-xyz\share\x.zip", "NUL", "CON.zip", ""] {
        let r = c.export_patient_zip(&pid, Path::new(dest));
        eprintln!("{dest:?} → {:?}", r.as_ref().map(|_| ()).map_err(|e| e.code));
        assert!(r.is_err() || dest.contains("NUL") || dest.starts_with("CON"), "{dest}");
    }
    // oltre 260 caratteri
    let mut deep = PathBuf::from(format!(r"\\?\{}", outdir(&dir).display()));
    for _ in 0..30 {
        deep.push("cartella-annidata");
    }
    fs::create_dir_all(&deep).unwrap();
    let r = c.export_patient_zip(&pid, &deep.join("p.zip"));
    eprintln!("percorso di {} caratteri → {:?}", deep.as_os_str().len(), r.as_ref().map(|_| ()).map_err(|e| e.code));
}

/// I nomi della quarantena non diventano percorsi.
#[test]
fn audit_p3_quarantena_con_nomi_che_sono_percorsi() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let abs = s(&dir.join("vault").join("vault.meta"));
    for name in [r"..\vault.meta", "../vault.meta", r"..\..\gestionale.db", abs.as_str(), "", ".enc", "vault.meta"] {
        assert!(c.open_quarantined(name).is_err(), "{name}");
        assert!(c.restore_quarantined(name, &pid, "x.jpg", "Foto").is_err(), "{name}");
    }
    assert!(dir.join("vault").join("vault.meta").exists());
}

/// Le operazioni distruttive controllano la password in Rust, non solo nell'interfaccia.
#[test]
fn audit_p3_password_ricontrollata_in_rust() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    c.confirm_recovery_key().unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    c.delete_patient(&pid).unwrap();
    let out = outdir(&dir);
    let wrong = "non è la password";
    assert_eq!(code(c.purge_trash(Some(wrong), &[], std::slice::from_ref(&pid))), ErrorCode::WrongPassword);
    assert_eq!(code(c.purge_trash(None, &[], std::slice::from_ref(&pid))), ErrorCode::WrongPassword, "senza password, con l'impostazione di serie");
    assert_eq!(code(c.set_trash_settings(wrong, Some(30), false)), ErrorCode::WrongPassword);
    assert_eq!(code(c.export_archive_zip(wrong, &out.join("a.zip"))), ErrorCode::WrongPassword);
    c.set_trash_settings(PW, None, true).unwrap(); // password giusta: azzera il contatore comune
    assert_eq!(code(c.prepare_uninstall(true, Some(wrong))), ErrorCode::WrongPassword);
    assert_eq!(code(c.prepare_uninstall(true, None)), ErrorCode::WrongPassword);
    c.set_trash_settings(PW, None, true).unwrap();
    assert_eq!(code(c.change_password(wrong, "nuova password lunga")), ErrorCode::WrongPassword);
    assert_eq!(code(c.regenerate_recovery_key(wrong)), ErrorCode::WrongPassword);
    // niente è cambiato
    assert_eq!(c.list_trash().unwrap().patients.len(), 1);
    assert_eq!(c.trash_settings().unwrap().retention_days, None);
    assert!(!out.join("a.zip").exists());
    assert!(!dir.join(crate::commands::uninstall::DELETE_DATA_MARKER).exists());
    c.lock().unwrap();
    c.unlock(PW).unwrap();
}

/// Il limite ai tentativi sta in `vault/unlock.throttle`: chi può cancellarlo lo azzera.
/// Atteso dal modello delle minacce (chi ha il disco copia `vault.meta` e prova fuori dall'app).
#[test]
fn audit_p3_limite_ai_tentativi_e_il_suo_file() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    c.lock().unwrap();
    for _ in 0..5 {
        assert_eq!(code(c.unlock("sbagliata sbagliata")), ErrorCode::WrongPassword);
    }
    assert_eq!(code(c.unlock(PW)), ErrorCode::TooManyAttempts);
    drop(c);
    // riavvio: l'attesa resta
    let c = AppCore::new(&dir.join("vault"), &dir.join("gestionale.db"), Duration::from_secs(600)).unwrap().with_kdf_params(KdfParams { m_kib: 8, t: 2, p: 1 });
    assert_eq!(code(c.unlock(PW)), ErrorCode::TooManyAttempts, "l'attesa sopravvive al riavvio");
    drop(c);
    // file illeggibile o cancellato
    let t = dir.join("vault").join("unlock.throttle");
    let saved = fs::read(&t).unwrap();
    fs::write(&t, b"rovinato").unwrap();
    let c = AppCore::new(&dir.join("vault"), &dir.join("gestionale.db"), Duration::from_secs(600)).unwrap().with_kdf_params(KdfParams { m_kib: 8, t: 2, p: 1 });
    let corrupted = c.unlock(PW).map(|_| ()).map_err(|e| e.code);
    drop(c);
    fs::write(&t, &saved).unwrap();
    fs::remove_file(&t).unwrap();
    let c = AppCore::new(&dir.join("vault"), &dir.join("gestionale.db"), Duration::from_secs(600)).unwrap().with_kdf_params(KdfParams { m_kib: 8, t: 2, p: 1 });
    let deleted = c.unlock(PW).map(|_| ()).map_err(|e| e.code);
    eprintln!("file del limite rovinato: {corrupted:?}; cancellato: {deleted:?}");
}

/// Dal telefono non si cambiano data di nascita, codice fiscale o tutore, e senza agenda niente
/// appuntamenti.
#[test]
fn audit_p3_telefono_campi_riservati_e_agenda_spenta() {
    let (_dir, c) = core();
    let c = Arc::new(c.with_phone_ip(std::net::Ipv4Addr::LOCALHOST));
    c.setup_vault(PW).unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", Some("RSSMRA80E12H501U"))).unwrap();
    let mut phone = PhoneClient::pair(&c.phone_start(|_| {}, || {}).unwrap(), &pid);
    c.phone_patient(Some(&pid)).unwrap();
    let base = serde_json::to_string(&c.get_patient(&pid).unwrap().data_version).unwrap();
    for extra in [r#""birthDate":"1900-01-01""#, r#""fiscalCode":"BNCNNA90A41H501X""#, r#""guardian":{"role":"genitore","name":"X"}"#, r#""patientId":"altro""#] {
        let req = format!(r#"{{"op":"contacts","base":{base},"lastName":"Rossi","firstName":"Mario","phone":"","email":"","address":"",{extra}}}"#);
        assert_eq!(phone.record(&req).0, 422, "{extra}");
    }
    let p = c.get_patient(&pid).unwrap();
    assert_eq!((p.birth_date.as_str(), p.fiscal_code.as_deref(), p.guardian.is_none()), ("1980-05-12", Some("RSSMRA80E12H501U"), true));
    // cosa riceve il telefono leggendo la scheda
    let (_, card) = phone.record(r#"{"op":"read"}"#);
    eprintln!("campi ricevuti dal telefono: {card}");
    assert!(!card.contains("RSSMRA80E12H501U"), "il codice fiscale arriva al telefono");
    // docs/sicurezza.md: la data di nascita la vede (omonimi), tutore e codice fiscale no
    assert!(card.contains("\"birthDate\":\"1980-05-12\""), "data di nascita non più inviata: aggiorna docs/sicurezza.md");
    assert!(!card.contains("guardian"), "il tutore arriva al telefono");
    // agenda spenta
    let mut prefs = c.get_preferences();
    prefs.agenda = false;
    c.set_preferences(prefs).unwrap();
    let day = audit_day(&c, 3);
    let (status, _) = phone.record(&format!(r#"{{"op":"appointment","day":"{day}","startMin":600,"durationMin":30,"reason":""}}"#));
    assert_eq!(status, 422);
    assert_eq!(phone.record(&format!(r#"{{"op":"day","day":"{day}"}}"#)).0, 422);
    assert!(c.list_appointments(&day).unwrap().is_empty());
}

// ───── audit, passata 4: dati e affidabilità ─────

/// Prova di scala: 5.000 pazienti, 50.000 documenti (solo righe), 20.000 visite, 3.000
/// appuntamenti e 20.000 righe del registro. Misura, non verifica: si lancia a mano.
/// `cargo test --locked audit_p4_scala -- --ignored --nocapture`
#[test]
#[ignore = "audit misura: lenta"]
fn audit_p4_scala_liste_e_ricerche() {
    use std::time::Instant;
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    let names = ["Rossi", "Russo", "Ferrari", "Esposito", "Bianchi", "Romano", "Colombo", "Ricci", "Marino", "Greco"];
    let firsts = ["Mario", "Anna", "Luca", "Giulia", "Paolo", "Sara", "Marco", "Elena"];
    let today = audit_day(&c, 0);
    let t0 = Instant::now();
    let mut pids = Vec::new();
    c.with_db(|db| {
        let tx = db.conn().unchecked_transaction().unwrap();
        for i in 0..5000usize {
            let id = uuid::Uuid::new_v4().to_string();
            let birth = format!("{}-{:02}-{:02}", 1930 + i % 90, 1 + i % 12, 1 + i % 28);
            let phone = if i % 7 == 0 { None } else { Some(format!("333 {:07}", i)) };
            tx.execute(
                "INSERT INTO patients (id, first_name, last_name, birth_date, phone, deleted_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, CASE WHEN ?6 THEN strftime('%Y-%m-%dT%H:%M:%fZ','now') END)",
                rusqlite::params![id, firsts[i % 8], format!("{}{}", names[i % 10], i), birth, phone, i % 50 == 0],
            ).unwrap();
            for d in 0..10 {
                let did = uuid::Uuid::new_v4().to_string();
                tx.execute(
                    "INSERT INTO documents (id, patient_id, original_filename, mime_type, category_tag, encrypted_path, size_bytes, sha256)
                     VALUES (?1, ?2, ?3, 'image/jpeg', ?4, ?1 || '.enc', 100000, ?5)",
                    rusqlite::params![did, id, format!("rx{d}.jpg"), if d % 2 == 0 { "Panoramica" } else { "Foto" }, "a".repeat(64)],
                ).unwrap();
            }
            for n in 0..4 {
                let visit = format!("{}-{:02}-{:02}", 2020 + n, 1 + i % 12, 1 + i % 28);
                let next: Option<String> = (n == 3).then(|| tx.query_row("SELECT date(?1, ?2)", [today.clone(), format!("{:+} days", (i % 60) as i64 - 20)], |r| r.get(0)).unwrap());
                let next = next.filter(|nx: &String| nx > &visit);
                tx.execute(
                    "INSERT INTO patient_notes (id, patient_id, visit_date, reason, next_visit_date) VALUES (?1, ?2, ?3, 'Controllo', ?4)",
                    rusqlite::params![uuid::Uuid::new_v4().to_string(), id, visit, next],
                ).unwrap();
            }
            if i < 3000 {
                let day: String = tx.query_row("SELECT date(?1, ?2)", [today.clone(), format!("+{} days", i % 30)], |r| r.get(0)).unwrap();
                tx.execute(
                    "INSERT INTO appointments (id, patient_id, day, start_min, duration_min) VALUES (?1, ?2, ?3, ?4, 30)",
                    rusqlite::params![uuid::Uuid::new_v4().to_string(), id, day, 480 + (i % 20) * 30],
                ).unwrap();
            }
            pids.push(id);
        }
        tx.commit().unwrap();
        Ok(())
    }).unwrap();
    let seeded = t0.elapsed();
    let t1 = Instant::now();
    for i in 0..20_000 {
        c.with_db(|db| db.log_audit("VIEW_PATIENT", Some(&pids[i % 5000]), None)).unwrap();
    }
    let audit_seed = t1.elapsed();
    let pid = pids[1].clone();
    let mut rows: Vec<(String, u128)> = Vec::new();
    macro_rules! time { ($label:expr, $e:expr) => {{ let t = Instant::now(); let r = $e; rows.push(($label.to_string(), t.elapsed().as_millis())); r }}; }
    time!("search_patients \"ros\"", c.search_patients("ros", 50).unwrap());
    time!("search_patients \"a\" (1 carattere)", c.search_patients("a", 50).unwrap());
    time!("search_patients \"333 0004\"", c.search_patients("333 0004", 50).unwrap());
    for sort in ["name", "created", "lastOpened", "youngest", "oldest"] {
        time!(format!("list_patients {sort} pagina 1"), c.list_patients(sort, 50, 0).unwrap());
    }
    time!("list_patients name ultima pagina", c.list_patients("name", 50, 4900).unwrap());
    let f = |m: fn(&mut crate::db::PatientFilters)| { let mut f = crate::db::PatientFilters::default(); m(&mut f); f };
    time!("filter not_seen_months=12", c.filter_patients("", &f(|f| f.not_seen_months = Some(12)), "name", 50, 0).unwrap());
    time!("filter never_visited", c.filter_patients("", &f(|f| f.never_visited = true), "name", 50, 0).unwrap());
    time!("filter recall=Next30", c.filter_patients("", &crate::db::PatientFilters { recall: serde_json::from_str(r#""next30""#).unwrap(), ..Default::default() }, "name", 50, 0).unwrap());
    time!("filter age 18-65 + missing phone", c.filter_patients("", &crate::db::PatientFilters { age_min: Some(18), age_max: Some(65), missing_contact: serde_json::from_str(r#""phone""#).unwrap(), ..Default::default() }, "name", 50, 0).unwrap());
    time!("filter document_category=Foto", c.filter_patients("", &f(|f| f.document_category = Some("Foto".into())), "name", 50, 0).unwrap());
    time!("filter document_missing", c.filter_patients("", &f(|f| f.document_missing = true), "name", 50, 0).unwrap());
    time!("filter privacy_missing + ricerca", c.filter_patients("ros", &f(|f| f.privacy_missing = true), "name", 50, 0).unwrap());
    time!("list_recalls", c.list_recalls().unwrap());
    time!("list_appointments oggi", c.list_appointments(&today).unwrap());
    time!("get_stats", c.get_stats().unwrap());
    time!("get_patient", c.get_patient(&pid).unwrap());
    time!("list_documents (10)", c.list_documents(&pid, None).unwrap());
    time!("list_trash (100 pazienti, 1000 documenti)", c.list_trash().unwrap());
    let out = outdir(&dir);
    time!("export_audit_csv (20k righe)", c.export_audit_csv(&out.join("r.csv"), None, None).unwrap());
    time!("verify_audit_now (completo)", c.verify_audit_now().unwrap());
    time!("lock", c.lock().unwrap());
    time!("unlock (con verifica del registro)", c.unlock(PW).unwrap());
    eprintln!("seed: righe {seeded:?}, registro {audit_seed:?}");
    eprintln!("| Operazione | ms |\n|---|---|");
    for (l, ms) in &rows {
        eprintln!("| {l} | {ms} |");
    }
    let slow: Vec<_> = rows.iter().filter(|(l, ms)| *ms > 1000 && !l.contains("export") && !l.contains("verify") && !l.contains("lock")).collect();
    assert!(slow.is_empty(), "liste interattive oltre 1 s: {slow:?}");
}

#[test]
fn riga_vecchia_alterata_scoperta_dal_controllo_in_sottofondo() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    for first in ["Mario", "Anna", "Luca"] {
        c.create_patient(&PatientFields::new(first, "Rossi", "1980-05-12", None)).unwrap();
    }
    c.lock().unwrap();
    assert!(c.unlock(PW).unwrap().audit_ok); // primo sblocco: controllo completo, che si annota
    assert_eq!(c.audit_background_check().unwrap(), None, "registro sano: nessun avviso");
    c.lock().unwrap();
    tamper_audit_row(&c, 2);
    assert!(c.unlock(PW).unwrap().audit_ok, "lo sblocco guarda solo le righe recenti");
    let info = c.audit_background_check().unwrap().expect("il controllo in sottofondo la trova");
    assert!(!info.audit_ok);
    assert_eq!(info.audit_row_id, Some(2));
    let st = c.audit_status().unwrap().unwrap();
    assert_eq!((st.ok, st.full), (false, true), "anche nelle Impostazioni");
    assert_eq!(c.audit_background_check().unwrap(), None, "una volta sola per sblocco");
    c.lock().unwrap();
    assert_eq!(code(c.audit_background_check()), ErrorCode::Locked);
    fs::remove_dir_all(dir).ok();
}

/// Una data dell'ultimo controllo nel futuro non lo rimanda.
#[test]
fn data_del_controllo_completo_nel_futuro_non_vale() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    for first in ["Mario", "Anna"] {
        c.create_patient(&PatientFields::new(first, "Rossi", "1980-05-12", None)).unwrap();
    }
    let future = (now_ms() / 1000 + 365 * 24 * 3600).to_string();
    c.with_db(|db| db.set_setting(crate::db::SETTING_AUDIT_FULL_CHECK_AT, Some(&future))).unwrap();
    c.lock().unwrap();
    assert!(c.unlock(PW).unwrap().audit_ok);
    assert!(c.audit_status().unwrap().unwrap().full);
    fs::remove_dir_all(dir).ok();
}

/// Archivio con il backup notturno configurato in `dir-out`, senza toccare le attività di Windows.
fn core_with_backup() -> (PathBuf, PathBuf, AppCore) {
    let (dir, c) = core();
    let out = outdir(&dir);
    fs::write(dir.join("backup.json"), serde_json::json!({ "folder": s(&out), "time": "19:00", "enabled": true }).to_string()).unwrap();
    (dir, out, c)
}

#[test]
fn ritorno_indietro_di_database_e_checkpoint_scoperto_dal_backup() {
    let (dir, out, c) = core_with_backup();
    c.setup_vault(PW).unwrap();
    c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    c.lock().unwrap();
    let (db, cp) = (dir.join("gestionale.db"), c.checkpoint_path());
    let old = (fs::read(&db).unwrap(), fs::read(&cp).unwrap());
    c.unlock(PW).unwrap();
    c.create_patient(&PatientFields::new("Anna", "Bianchi", "1975-01-02", None)).unwrap();
    c.lock().unwrap();
    crate::backup::backup_full(&dir, &out).unwrap();
    c.unlock(PW).unwrap();
    assert_eq!(c.audit_background_check().unwrap(), None, "l'archivio più avanti del backup è normale");
    c.lock().unwrap();

    fs::write(&db, old.0).unwrap();
    fs::write(&cp, old.1).unwrap();
    assert!(c.unlock(PW).unwrap().audit_ok, "database e checkpoint sono coerenti tra loro");
    let info = c.audit_background_check().unwrap().expect("il backup ha righe che qui mancano");
    assert!(!info.audit_ok && info.audit_message.unwrap().contains("ultima copia"));
    assert_eq!(audit_details(&c, "AUDIT_ALERT").len(), 1, "resta nel registro");
    assert!(!c.verify_audit_now().unwrap().ok, "anche con Verifica ora");
    fs::remove_dir_all(dir).ok();
    fs::remove_dir_all(out).ok();
}

/// Ripristinare una copia più vecchia del backup è legittimo, e il ripristino ha la sua riga.
#[test]
fn ripristino_di_una_copia_vecchia_non_sembra_un_ritorno_indietro() {
    let (dir, out, c) = core_with_backup();
    c.setup_vault(PW).unwrap();
    c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    c.lock().unwrap();
    let old = tmpdir();
    crate::backup::backup_full(&dir, &old).unwrap();
    c.unlock(PW).unwrap();
    for first in ["Anna", "Luca", "Sara", "Ugo"] {
        c.create_patient(&PatientFields::new(first, "Bianchi", "1975-01-02", None)).unwrap();
    }
    c.lock().unwrap();
    crate::backup::backup_full(&dir, &out).unwrap();
    c.restore_backup(&old, PW).unwrap();
    assert!(c.unlock(PW).unwrap().audit_ok);
    assert_eq!(c.audit_background_check().unwrap(), None);
    assert!(audit_details(&c, "AUDIT_ALERT").is_empty());
    for d in [dir, out, old] {
        fs::remove_dir_all(d).ok();
    }
}

/// Il backup di un altro archivio nella stessa cartella non dice nulla su questo.
#[test]
fn backup_di_un_altro_archivio_non_fa_scattare_l_avviso() {
    let (other, o) = core();
    o.setup_vault(PW).unwrap();
    o.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    o.lock().unwrap();
    let (dir, out, c) = core_with_backup();
    crate::backup::backup_full(&other, &out).unwrap();
    c.setup_vault(PW).unwrap();
    assert_eq!(c.audit_background_check().unwrap(), None);
    for d in [dir, out, other] {
        fs::remove_dir_all(d).ok();
    }
}

#[test]
fn elenchi_di_pazienti_nel_registro_una_volta_per_sessione() {
    let (dir, c) = core();
    c.setup_vault(PW).unwrap();
    c.list_patients("name", 50, 0).unwrap();
    c.list_recalls().unwrap();
    assert!(audit_details(&c, "VIEW_LIST").is_empty(), "un elenco vuoto non mostra nessuno");
    let id = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    for _ in 0..3 {
        c.list_patients("name", 50, 0).unwrap();
        c.search_patients("ros", 20).unwrap();
    }
    assert_eq!(audit_details(&c, "VIEW_LIST"), ["patients=1", "search=1"]);
    c.delete_patient(&id).unwrap();
    c.list_trash().unwrap();
    assert_eq!(audit_details(&c, "VIEW_LIST").last().unwrap(), "trash=1");
    c.lock().unwrap();
    c.unlock(PW).unwrap();
    c.list_trash().unwrap();
    assert_eq!(audit_details(&c, "VIEW_LIST").len(), 4, "sessione nuova, riga nuova");
    fs::remove_dir_all(dir).ok();
}
