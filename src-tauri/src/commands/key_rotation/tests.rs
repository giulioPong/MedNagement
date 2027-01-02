use super::*;
use crate::backup::{backup_full, ARCHIVE_ID_FILE, BACKUP_FOLDER, REPLACED_DIR};
use crate::db::PatientFields;

const PW: &str = "correct horse battery";
const NEW: &str = "una password tutta nuova";

fn tmpdir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("gestionale-chiave-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&d).unwrap();
    d
}

fn open(data: &Path) -> AppCore {
    AppCore::new(&data.join(VAULT_DIR), &data.join(DB_FILE), Duration::from_secs(600))
        .unwrap()
        .with_kdf_params(KdfParams { m_kib: 8, t: 2, p: 1 })
        .with_snapshot_dir(&data.join(STAGING_DIR))
}

fn content(i: usize, len: usize) -> Vec<u8> {
    (0..len).map(|n| ((n * 7 + i) % 251) as u8).collect()
}

/// Archivio aperto con un paziente e un documento per ogni lunghezza.
fn archive(sizes: &[usize]) -> (PathBuf, AppCore, String) {
    let data = tmpdir();
    let c = open(&data);
    c.setup_vault(PW).unwrap();
    c.confirm_recovery_key().unwrap();
    let pid = c.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    for (i, len) in sizes.iter().enumerate() {
        add(&c, &pid, i, *len);
    }
    (data, c, pid)
}

fn add(c: &AppCore, pid: &str, i: usize, len: usize) {
    let src = tmpdir().join(format!("doc{i}.jpg"));
    fs::write(&src, content(i, len)).unwrap();
    let item = UploadItem { path: src.to_string_lossy().into_owned(), category: "Panoramica".into() };
    assert_eq!(c.upload_documents(pid, &[item], |_, _| {}).unwrap().failed.len(), 0);
    fs::remove_dir_all(src.parent().unwrap()).unwrap();
}

/// Ogni documento si apre ed è quello di partenza; il registro e tutti i file sono integri.
fn check_all(c: &AppCore, pid: &str, sizes: &[usize]) {
    let docs = c.list_documents(pid, None).unwrap();
    assert_eq!(docs.len(), sizes.len());
    for (i, len) in sizes.iter().enumerate() {
        let d = docs.iter().find(|d| d.original_filename == format!("doc{i}.jpg")).unwrap();
        assert_eq!(&c.open_document(&d.id).unwrap().1[..], &content(i, *len)[..]);
    }
    assert!(c.verify_archive(|_, _| {}).unwrap().problems.is_empty());
    let g = c.lock_session();
    g.as_ref().unwrap().db.verify_audit_chain(None).unwrap();
}

fn enc(data: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(data.join(VAULT_DIR)).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "enc")).collect();
    v.sort();
    v
}

/// Quanti documenti apre ancora chi ha la vecchia master key.
fn readable_with(data: &Path, keys: &Keys) -> usize {
    enc(data)
        .iter()
        .filter(|p| {
            let id = p.file_stem().unwrap().to_string_lossy().into_owned();
            crate::crypto::decrypt_stream(keys.files_key(), &id, File::open(p).unwrap(), std::io::sink()).is_ok()
        })
        .count()
}

fn rotate(c: &AppCore) -> String {
    let key = c.prepare_key_rotation(PW, NEW).unwrap();
    c.confirm_key_rotation().unwrap();
    key
}

const SIZES: [usize; 4] = [0, 5_000, 1 << 20, 3_000_000];

#[test]
fn giro_completo_con_la_vecchia_password_non_si_apre_piu_nulla() {
    let (data, c, pid) = archive(&SIZES);
    let old = c.storage.unlock(PW).unwrap();
    let old_meta = fs::read(data.join(VAULT_DIR).join("vault.meta")).unwrap();
    let id = fs::read(data.join(VAULT_DIR).join(ARCHIVE_ID_FILE)).unwrap();
    fs::write(data.join("gestionale.db.pre-v3"), b"copia vecchia").unwrap();
    let e = c.estimate_key_rotation().unwrap();
    assert_eq!(e.files, 4);
    assert!(e.seconds >= 1 && e.needed_bytes > 3_000_000);
    assert_eq!(c.key_rotation_status().unwrap().state, "none");

    assert_eq!(c.prepare_key_rotation("sbagliata", NEW).unwrap_err().code, ErrorCode::WrongPassword);
    let recovery = c.prepare_key_rotation(PW, NEW).unwrap();
    assert_eq!(fs::read(data.join(VAULT_DIR).join("vault.meta")).unwrap(), old_meta, "nulla cambia prima della conferma");
    c.confirm_key_rotation().unwrap();
    assert!(!data.join("gestionale.db.pre-v3").exists());
    assert!(!data.join(KEY_SWITCH_DIR).exists());

    // si lavora subito, con i documenti ancora da ricifrare
    check_all(&c, &pid, &SIZES);
    assert_eq!(readable_with(&data, &old), 4);
    let s = c.key_rotation_status().unwrap();
    assert_eq!((s.state, s.done_files, s.total_files), ("running", 0, 4));
    assert_eq!(c.prepare_key_rotation(NEW, "altra").unwrap_err().code, ErrorCode::InvalidState, "una alla volta");

    let lengths: Vec<u64> = enc(&data).iter().map(|p| fs::metadata(p).unwrap().len()).collect();
    c.run_key_rotation().unwrap();
    let s = c.key_rotation_status().unwrap();
    assert_eq!((s.state, s.done_files, s.problems, s.done_bytes), ("finished", 4, 0, s.total_bytes));
    assert_eq!(readable_with(&data, &old), 0);
    assert_eq!(enc(&data).iter().map(|p| fs::metadata(p).unwrap().len()).collect::<Vec<_>>(), lengths);
    check_all(&c, &pid, &SIZES);
    assert!(Db::open(&c.db_path, &old, "t").is_err(), "il database non si apre con la chiave vecchia");
    assert_eq!(fs::read(data.join(VAULT_DIR).join(ARCHIVE_ID_FILE)).unwrap(), id);

    c.lock().unwrap();
    assert_eq!(c.unlock(PW).unwrap_err().code, ErrorCode::WrongPassword);
    let info = c.unlock(NEW).unwrap();
    assert!(info.audit_ok, "{:?}", info.audit_message);
    c.run_key_rotation().unwrap(); // già finita: non fa nulla
    check_all(&c, &pid, &SIZES);
    c.lock().unwrap();
    // la nuova chiave di recupero vale, e dopo di lei le chiavi dei documenti ci sono ancora
    c.recover_vault(&recovery, "terza password").unwrap();
    check_all(&c, &pid, &SIZES);

    // un secondo giro parte da qui
    c.prepare_key_rotation("terza password", "quarta password").unwrap();
    c.confirm_key_rotation().unwrap();
    check_all(&c, &pid, &SIZES);
    c.run_key_rotation().unwrap();
    check_all(&c, &pid, &SIZES);
    fs::remove_dir_all(data).ok();
}

#[test]
fn una_chiave_di_recupero_in_sospeso_non_sopravvive_allo_scambio() {
    let (data, c, _) = archive(&[10]);
    c.prepare_key_rotation(PW, NEW).unwrap();
    c.regenerate_recovery_key(PW).unwrap(); // sigilla la master key di prima
    c.confirm_key_rotation().unwrap();
    assert_eq!(c.confirm_recovery_key().unwrap_err().code, ErrorCode::InvalidState);
    fs::remove_dir_all(data).ok();
}

#[test]
fn bloccare_prima_della_conferma_annulla_tutto() {
    let (data, c, pid) = archive(&[10]);
    c.prepare_key_rotation(PW, NEW).unwrap();
    c.lock().unwrap();
    assert_eq!(c.confirm_key_rotation().unwrap_err().code, ErrorCode::Locked);
    c.unlock(PW).unwrap();
    assert_eq!(c.confirm_key_rotation().unwrap_err().code, ErrorCode::InvalidState);
    check_all(&c, &pid, &[10]);
    fs::remove_dir_all(data).ok();
}

#[test]
fn pausa_chiusura_del_programma_e_ripresa() {
    let sizes = [4_000, 5_000, 12_000_000, 12_000_001, 12_000_002, 12_000_003];
    let (data, c, pid) = archive(&sizes);
    let old = c.storage.unlock(PW).unwrap();
    rotate(&c);
    std::thread::scope(|s| {
        let t = s.spawn(|| c.run_key_rotation());
        while c.key_rotation_status().unwrap().done_files < 3 {
            std::thread::sleep(Duration::from_millis(1));
        }
        c.pause_key_rotation().unwrap();
        t.join().unwrap().unwrap();
    });
    let s = c.key_rotation_status().unwrap();
    assert_eq!(s.state, "paused");
    assert!(s.done_files >= 2 && s.done_files < 6, "{s:?}");
    assert!(s.seconds_left.is_none());
    check_all(&c, &pid, &sizes); // metà vecchi e metà nuovi
    c.shutdown(Duration::from_secs(5)).unwrap();
    drop(c);

    // riaperto: resta in pausa finché non si preme Riprendi
    let c = open(&data);
    c.unlock(NEW).unwrap();
    c.run_key_rotation().unwrap();
    assert_eq!(c.key_rotation_status().unwrap().done_files, s.done_files);
    c.resume_key_rotation().unwrap();
    c.run_key_rotation().unwrap();
    assert_eq!(c.key_rotation_status().unwrap().state, "finished");
    assert_eq!(readable_with(&data, &old), 0);
    check_all(&c, &pid, &sizes);
    fs::remove_dir_all(data).ok();
}

#[test]
fn il_blocco_ferma_il_lavoro_e_lo_sblocco_lo_riprende() {
    let sizes = [12_000_000, 12_000_001, 12_000_002, 12_000_003];
    let (data, c, pid) = archive(&sizes);
    rotate(&c);
    std::thread::scope(|s| {
        let t = s.spawn(|| c.run_key_rotation());
        while c.key_rotation_status().unwrap().done_bytes == 0 {
            std::thread::sleep(Duration::from_millis(1));
        }
        c.shutdown(Duration::from_secs(5)).unwrap(); // chiude senza attendere la fine del lavoro
        let _ = t.join().unwrap();
    });
    assert!(fs::read_dir(data.join(VAULT_DIR).join("tmp")).unwrap().next().is_none(), "niente resti");
    c.unlock(NEW).unwrap();
    assert_eq!(c.key_rotation_status().unwrap().state, "running");
    c.run_key_rotation().unwrap();
    assert_eq!(c.key_rotation_status().unwrap().state, "finished");
    check_all(&c, &pid, &sizes);
    fs::remove_dir_all(data).ok();
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap().flatten() {
        let dest = to.join(e.file_name());
        if e.path().is_dir() { copy_tree(&e.path(), &dest) } else { fs::copy(e.path(), dest).map(|_| ()).unwrap() }
    }
}

#[test]
fn blackout_in_ogni_punto_dello_scambio() {
    let (data, c, pid) = archive(&[10, 5_000]);
    c.prepare_key_rotation(PW, NEW).unwrap();
    {
        let p = c.pending_rotation();
        let g = c.lock_session();
        c.stage_key_switch(&g.as_ref().unwrap().db, &p.as_ref().unwrap().rotation).unwrap();
    }
    let frozen = tmpdir();
    copy_tree(&data, &frozen); // con `-wal` e `-shm` del database di prima ancora lì
    c.lock().unwrap();
    drop(c);

    // senza il segnale non è successo nulla: vale la password di prima
    let d = tmpdir();
    copy_tree(&frozen, &d);
    fs::remove_file(d.join(KEY_SWITCH_DIR).join(KEY_SWITCH_READY)).unwrap();
    let c = open(&d);
    c.unlock(PW).unwrap();
    check_all(&c, &pid, &[10, 5_000]);
    assert!(!d.join(KEY_SWITCH_DIR).exists());
    drop(c);
    fs::remove_dir_all(d).ok();

    let steps = [
        (STAGED_SNAPSHOT, format!("{STAGING_DIR}/{DB_FILE}")),
        (STAGED_SNAPSHOT_CHECKPOINT, format!("{STAGING_DIR}/{CHECKPOINT_FILE}")),
        ("-wal", String::new()),
        (DB_FILE, DB_FILE.to_string()),
        (CHECKPOINT_FILE, format!("{VAULT_DIR}/{CHECKPOINT_FILE}")),
        ("vault.recovery", format!("{VAULT_DIR}/vault.recovery")),
        ("vault.meta", format!("{VAULT_DIR}/vault.meta")),
    ];
    for done in 0..=steps.len() {
        let d = tmpdir();
        copy_tree(&frozen, &d);
        for (name, to) in &steps[..done] {
            if *name == "-wal" {
                for s in ["-wal", "-shm"] {
                    fs::remove_file(with_suffix(&d.join(DB_FILE), s)).ok();
                }
                continue;
            }
            fs::create_dir_all(d.join(to).parent().unwrap()).unwrap();
            fs::rename(d.join(KEY_SWITCH_DIR).join(name), d.join(to)).unwrap();
        }
        let c = open(&d);
        assert_eq!(c.unlock(PW).unwrap_err().code, ErrorCode::WrongPassword, "passo {done}");
        let info = c.unlock(NEW).unwrap();
        assert!(info.audit_ok, "passo {done}: {:?}", info.audit_message);
        c.run_key_rotation().unwrap();
        check_all(&c, &pid, &[10, 5_000]);
        assert!(!d.join(KEY_SWITCH_DIR).exists());
        drop(c);
        fs::remove_dir_all(d).ok();
    }
    fs::remove_dir_all(frozen).ok();
    fs::remove_dir_all(data).ok();
}

#[test]
fn backup_durante_e_dopo_e_ritorno_a_una_copia_di_prima() {
    let sizes = [10, 5_000, 200_000];
    let (data, c, pid) = archive(&sizes);
    let old = c.storage.unlock(PW).unwrap();
    c.lock().unwrap();
    let disk = tmpdir();
    backup_full(&data, &disk).unwrap();
    let before = tmpdir();
    copy_tree(&disk, &before);
    let b = disk.join(BACKUP_FOLDER);

    // a metà: un documento già ricifrato
    c.unlock(PW).unwrap();
    rotate(&c);
    let (keys, _) = c.op_session().unwrap();
    let name = c.storage.rekey_files().unwrap()[0].0.clone();
    assert_eq!(c.storage.rekey_file(&keys, &name, &|| true, &|_| {}).unwrap(), Rekeyed::Done);
    c.lock().unwrap();
    let o = backup_full(&data, &disk).unwrap();
    assert_eq!((o.rekeyed_files, o.replaced_files, o.new_files), (1, 0, 0));
    assert_eq!(readable_with(&b, &old), 2);
    let r = c.verify_backup(&disk, NEW).unwrap();
    assert_eq!((r.documents, r.missing_files, r.corrupted_files, r.audit_ok), (3, 0, 0, true));

    // finito
    c.unlock(NEW).unwrap();
    c.run_key_rotation().unwrap();
    c.lock().unwrap();
    let o = backup_full(&data, &disk).unwrap();
    assert_eq!((o.rekeyed_files, o.replaced_files, o.recently_replaced), (2, 0, 0));
    assert!(!b.join(REPLACED_DIR).exists());
    assert_eq!(readable_with(&b, &old), 0, "nel backup non resta nulla per chi ha la vecchia chiave");
    assert_eq!(backup_full(&data, &disk).unwrap().rekeyed_files, 0, "una volta sola");
    assert_eq!(c.verify_backup(&disk, NEW).unwrap().corrupted_files, 0);

    // ripristino della copia di prima: torna la vecchia password, e il backup torna con lei
    c.restore_backup(&before, PW).unwrap();
    c.unlock(PW).unwrap();
    check_all(&c, &pid, &sizes);
    c.lock().unwrap();
    assert_eq!(backup_full(&data, &disk).unwrap().rekeyed_files, 3);
    let r = c.verify_backup(&disk, PW).unwrap();
    assert_eq!((r.documents, r.corrupted_files), (3, 0));
    for d in [data, disk, before] {
        fs::remove_dir_all(d).ok();
    }
}

#[test]
fn documenti_rovinati_mancanti_ed_eliminati() {
    let (data, c, pid) = archive(&[10, 20, 30, 40]);
    let docs = c.list_documents(&pid, None).unwrap();
    let path = |i: usize| {
        let d = docs.iter().find(|d| d.original_filename == format!("doc{i}.jpg")).unwrap();
        (d.id.clone(), data.join(VAULT_DIR).join(format!("{}.enc", d.id)))
    };
    let mut bad = fs::read(path(0).1).unwrap();
    *bad.last_mut().unwrap() ^= 1;
    fs::write(path(0).1, &bad).unwrap();
    fs::remove_file(path(1).1).unwrap();
    rotate(&c);
    fs::remove_file(path(2).1).unwrap(); // sparito dopo lo scambio
    // eliminato mentre si ricifrava: non deve tornare
    let (keys, _) = c.op_session().unwrap();
    let (_, p) = path(3);
    let saved = fs::read(&p).unwrap();
    let name = p.file_name().unwrap().to_string_lossy().into_owned();
    let gone = c.storage.rekey_file(&keys, &name, &|| { fs::remove_file(&p).ok(); true }, &|_| {}).unwrap();
    assert_eq!(gone, Rekeyed::Gone);
    assert!(!p.exists());
    fs::write(&p, saved).unwrap();

    c.run_key_rotation().unwrap();
    let s = c.key_rotation_status().unwrap();
    assert_eq!((s.state, s.total_files, s.problems), ("finished", 3, 2));
    assert_eq!(fs::read(path(0).1).unwrap(), bad, "un file rovinato resta com'era");
    assert_eq!(&c.open_document(&path(3).0).unwrap().1[..], &content(3, 40)[..]);
    fs::remove_dir_all(data).ok();
}

#[test]
fn lo_scambio_aspetta_le_operazioni_in_corso_e_ferma_quelle_nuove() {
    let (data, c, _) = archive(&[10]);

    let op = c.begin_op();
    std::thread::scope(|s| {
        let gate = s.spawn(|| c.drain_ops(0).map(|g| (Instant::now(), g)));
        std::thread::sleep(Duration::from_millis(200));
        assert!(!gate.is_finished());
        drop(op);
        let (_, g) = gate.join().unwrap().ok().unwrap();
        let late = s.spawn(|| drop(c.begin_op()));
        std::thread::sleep(Duration::from_millis(200));
        assert!(!late.is_finished());
        drop(g);
        late.join().unwrap();
    });
    fs::remove_dir_all(data).ok();
}
