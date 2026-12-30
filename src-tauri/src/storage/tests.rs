use super::*;
#[allow(unused_imports)]
use crate::db::{AnamnesisFields, NoteFields, PatientFields};
use super::export::{sanitize_filename, unique_name};
use std::io::Cursor;

const PW: &str = "correct horse battery";
const PW2: &str = "tutt'altra password 42";

fn tp() -> KdfParams { KdfParams { m_kib: 8, t: 2, p: 1 } }
fn data(n: usize) -> Vec<u8> { (0..n).map(|i| (i % 251) as u8).collect() }
fn tmpdir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("gestionale-st-{}", new_uuid()));
    fs::create_dir_all(&d).unwrap();
    d
}
fn setup() -> (PathBuf, Storage, Db, Keys) {
    let dir = tmpdir();
    let st = Storage::open(&dir.join("vault")).unwrap();
    let keys = st.create_vault_with_params(PW, tp()).unwrap();
    let db = Db::open_in_memory(&keys, "admin").unwrap();
    (dir, st, db, keys)
}
fn only_docs(ids: &[&str]) -> PurgeScope {
    PurgeScope { documents: ids.iter().map(|s| s.to_string()).collect(), ..Default::default() }
}
fn up(st: &Storage, db: &Db, k: &Keys, pid: &str, name: &str, tag: &str, bytes: &[u8]) -> String {
    st.upload_document(
        db, k,
        &UploadRequest { patient_id: pid, original_filename: name, mime_type: "application/octet-stream", category_tag: tag },
        Cursor::new(bytes.to_vec()),
    )
    .unwrap()
}
fn files_in(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into()).collect();
    v.sort();
    v
}
fn enc_files(st: &Storage) -> Vec<String> {
    files_in(st.root()).into_iter().filter(|n| is_enc_name(n)).collect()
}
struct FailingReader(usize);
impl Read for FailingReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.0 == 0 {
            return Err(io::Error::other("disco USB scollegato"));
        }
        let n = buf.len().min(self.0).min(1000);
        buf[..n].fill(7);
        self.0 -= n;
        Ok(n)
    }
}

// ── vault.meta ──

#[test]
fn creazione_e_sblocco_del_vault() {
    let (dir, st, _db, keys) = setup();
    assert!(st.meta_path().exists());
    assert!(!st.meta_tmp().exists());
    let k2 = st.unlock(PW).unwrap();
    assert_eq!(k2.files_key(), keys.files_key());
    assert!(matches!(st.unlock("password sbagliata"), Err(StorageError::Crypto(CryptoError::WrongPasswordOrCorrupted))));
    assert!(matches!(st.create_vault_with_params(PW, tp()), Err(StorageError::VaultAlreadyExists)));
    fs::remove_dir_all(dir).ok();
}

#[test]
fn non_si_crea_un_vault_sopra_file_cifrati_esistenti() {
    let (dir, st, db, keys) = setup();
    let pid = db.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    up(&st, &db, &keys, &pid, "rx.jpg", "Panoramica", &data(100));
    fs::remove_file(st.meta_path()).unwrap(); // vault.meta perso
    assert!(matches!(st.unlock(PW), Err(StorageError::VaultMissing)));
    assert!(matches!(st.create_vault_with_params(PW, tp()), Err(StorageError::VaultNotEmpty)));
    fs::remove_dir_all(dir).ok();
}

#[test]
fn cambio_password_atomico_senza_residui_e_file_ancora_leggibili() {
    let (dir, st, db, keys) = setup();
    let pid = db.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let id = up(&st, &db, &keys, &pid, "rx.jpg", "Panoramica", &data(5000));

    st.change_password(PW, PW2, tp()).unwrap();
    assert!(!st.meta_bak().exists() && !st.meta_tmp().exists());
    assert!(matches!(st.unlock(PW), Err(StorageError::Crypto(CryptoError::WrongPasswordOrCorrupted))));
    let k2 = st.unlock(PW2).unwrap();
    let (_, plain) = st.open_document(&db, &k2, &id, 1 << 20).unwrap();
    assert_eq!(&plain[..], &data(5000)[..]);

    assert!(matches!(st.change_password("sbagliata sbagliata", PW2, tp()), Err(StorageError::Crypto(_))));
    assert!(matches!(st.change_password(PW2, "corta", tp()), Err(StorageError::Crypto(CryptoError::PasswordTooShort))));
    assert!(st.unlock(PW2).is_ok()); // i tentativi falliti non hanno toccato il file
    fs::remove_dir_all(dir).ok();
}

#[test]
fn bak_residuo_viene_eliminato_e_meta_corrotto_si_ripristina_dal_bak() {
    let (dir, st, _db, _k) = setup();
    // crash dopo il rename ma prima di cancellare il .bak: la vecchia password non deve restare valida
    fs::copy(st.meta_path(), st.meta_bak()).unwrap();
    st.unlock(PW).unwrap();
    assert!(!st.meta_bak().exists());

    // vault.meta illeggibile + copia di riserva valida → ripristino
    let good = fs::read(st.meta_path()).unwrap();
    fs::write(st.meta_bak(), &good).unwrap();
    fs::write(st.meta_path(), vec![0u8; good.len()]).unwrap();
    st.unlock(PW).unwrap();
    assert_eq!(fs::read(st.meta_path()).unwrap(), good);
    assert!(!st.meta_bak().exists());

    // password errata non ripristina nulla né cancella il bak
    fs::write(st.meta_bak(), &good).unwrap();
    fs::write(st.meta_path(), vec![0u8; good.len()]).unwrap();
    assert!(st.unlock("password sbagliata").is_err());
    assert!(st.meta_bak().exists());
    fs::remove_dir_all(dir).ok();
}

#[test]
fn unlock_non_ignora_il_fallimento_rimozione_backup() {
    let (dir, st, _db, _k) = setup();
    fs::create_dir(st.meta_bak()).unwrap();

    assert!(matches!(st.unlock(PW), Err(StorageError::Io(_))));
    assert!(st.meta_bak().is_dir());

    fs::remove_dir_all(dir).ok();
}

// ── upload / viewer ──

#[test]
fn upload_e_apertura_con_file_multi_blocco() {
    let (dir, st, db, keys) = setup();
    let pid = db.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let big = data(2 * 1024 * 1024 + 123_456);
    let id = up(&st, &db, &keys, &pid, "C:\\Users\\papa\\scan 3d.stl", "Scan 3D", &big);

    assert_eq!(enc_files(&st), vec![format!("{id}.enc")]);
    assert!(files_in(&st.tmp_dir()).is_empty());
    let rec = db.get_document(&id).unwrap();
    assert_eq!(rec.original_filename, "scan 3d.stl"); // solo il nome, niente percorso
    assert_eq!(rec.size_bytes, big.len() as u64);
    assert_eq!(rec.sha256, hex(&Sha256::digest(&big)));

    let (_, plain) = st.open_document(&db, &keys, &id, 10 << 20).unwrap();
    assert_eq!(&plain[..], &big[..]);
    assert_eq!(db.verify_audit_chain(None).unwrap(), 3); // CREATE_PATIENT, UPLOAD_FILE, OPEN_FILE
    assert!(matches!(st.open_document(&db, &keys, &id, 1000), Err(StorageError::Crypto(CryptoError::TooLarge))));
    fs::remove_dir_all(dir).ok();
}

#[test]
fn upload_fallito_non_lascia_ne_file_ne_righe() {
    let (dir, st, db, keys) = setup();
    let pid = db.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let req = |tag| UploadRequest { patient_id: &pid, original_filename: "rx.jpg", mime_type: "image/jpeg", category_tag: tag };

    // sorgente che si interrompe a metà (chiavetta staccata)
    assert!(st.upload_document(&db, &keys, &req("Altro"), FailingReader(5_000_000)).is_err());
    assert!(files_in(&st.tmp_dir()).is_empty());
    assert!(enc_files(&st).is_empty());
    assert!(st.upload_lock.try_write().is_ok()); // nessun lock rimasto preso

    // input rifiutati prima di cifrare
    assert!(matches!(st.upload_document(&db, &keys, &req("Boh"), Cursor::new(vec![1])), Err(StorageError::InvalidInput(_))));
    let bad_name = UploadRequest { original_filename: "  ", ..req("Altro") };
    assert!(matches!(st.upload_document(&db, &keys, &bad_name, Cursor::new(vec![1])), Err(StorageError::InvalidInput(_))));
    let ghost = UploadRequest { patient_id: &new_uuid(), ..req("Altro") };
    assert!(matches!(st.upload_document(&db, &keys, &ghost, Cursor::new(vec![1])), Err(StorageError::Db(DbError::NotFound))));
    db.soft_delete_patient(&pid).unwrap();
    assert!(matches!(st.upload_document(&db, &keys, &req("Altro"), Cursor::new(vec![1])), Err(StorageError::Db(DbError::PatientInTrash))));
    assert!(enc_files(&st).is_empty() && files_in(&st.tmp_dir()).is_empty());
    assert_eq!(db.all_documents().unwrap().len(), 0);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn open_all_avvio_svuota_tmp() {
    let (dir, st, _db, _k) = setup();
    fs::write(st.tmp_dir().join("residuo.part"), b"parziale").unwrap();
    fs::write(st.tmp_dir().join("altro.part"), b"parziale").unwrap();
    let st2 = Storage::open(st.root()).unwrap();
    assert!(files_in(&st2.tmp_dir()).is_empty());
    assert!(st2.meta_path().exists()); // il resto non si tocca
    fs::remove_dir_all(dir).ok();
}

#[test]
fn apertura_rileva_file_alterati_troncati_scambiati_o_mancanti() {
    let (dir, st, db, keys) = setup();
    let pid = db.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let a = up(&st, &db, &keys, &pid, "a.jpg", "Panoramica", &data(5000));
    let b = up(&st, &db, &keys, &pid, "b.jpg", "Endorale", &data(5000));
    let open = |id: &str| st.open_document(&db, &keys, id, 1 << 20).map(|(_, p)| p.len());
    assert_eq!(open(&a).unwrap(), 5000);

    let good = fs::read(st.enc_path(&a)).unwrap();
    // troncato di 1 byte → scoperto dal controllo O(1), senza decifrare
    fs::write(st.enc_path(&a), &good[..good.len() - 1]).unwrap();
    assert!(matches!(open(&a), Err(StorageError::Crypto(CryptoError::SizeMismatch { .. }))));
    // un byte alterato a lunghezza invariata → scoperto dal tag GCM
    let mut flipped = good.clone();
    flipped[40] ^= 1;
    fs::write(st.enc_path(&a), &flipped).unwrap();
    assert!(matches!(open(&a), Err(StorageError::Crypto(CryptoError::FileCorrupted))));
    // il file di un altro documento (stessa lunghezza) copiato sopra → l'AAD non coincide
    fs::copy(st.enc_path(&b), st.enc_path(&a)).unwrap();
    assert!(matches!(open(&a), Err(StorageError::Crypto(CryptoError::FileCorrupted))));
    // file mancante
    fs::remove_file(st.enc_path(&a)).unwrap();
    assert!(matches!(open(&a), Err(StorageError::FileMissing(_))));
    // il DB non coincide col contenuto (hash diverso)
    db.conn().execute("UPDATE documents SET sha256 = ?1 WHERE id = ?2", rusqlite::params!["f".repeat(64), b]).unwrap();
    assert!(matches!(open(&b), Err(StorageError::IntegrityMismatch(_))));
    // cestinato
    db.soft_delete_document(&b).unwrap();
    assert!(matches!(open(&b), Err(StorageError::Db(DbError::InvalidState(_)))));
    fs::remove_dir_all(dir).ok();
}

// ── export ZIP ──

fn read_zip(path: &Path) -> Vec<(String, Vec<u8>, CompressionMethod)> {
    let mut z = zip::ZipArchive::new(File::open(path).unwrap()).unwrap();
    (0..z.len())
        .map(|i| {
            let mut f = z.by_index(i).unwrap();
            let mut buf = Vec::new();
            f.read_to_end(&mut buf).unwrap();
            (f.name().unwrap().to_string(), buf, f.compression())
        })
        .collect()
}

#[test]
fn export_zip_nomi_contenuti_compressione_e_audit() {
    let (dir, st, db, keys) = setup();
    let pid = db.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let (j1, j2, t, gone) = (data(3000), data(4000), b"referto di testo ".repeat(200), data(10));
    let id1 = up(&st, &db, &keys, &pid, "rx.jpg", "Panoramica", &j1);
    up(&st, &db, &keys, &pid, "RX.JPG", "Panoramica", &j2); // stesso nome (maiuscole diverse)
    up(&st, &db, &keys, &pid, "../../etc/passwd", "Consenso", &t);
    let trashed = up(&st, &db, &keys, &pid, "scartato.png", "Altro", &gone);
    db.soft_delete_document(&trashed).unwrap();
    let date = db.get_document(&id1).unwrap().created_at[..10].to_string();

    let dest = dir.join("export.zip");
    let rep = st.export_patient_zip(&db, &keys, &pid, &dest).unwrap();
    assert_eq!(rep, ExportReport { documents: 3, plain_bytes: (j1.len() + j2.len() + t.len()) as u64 });
    assert!(!dir.join("export.zip.part").exists());

    let mut entries = read_zip(&dest);
    // in testa la scheda del paziente (testo e JSON), poi i documenti
    assert_eq!((entries[0].0.as_str(), entries[1].0.as_str()), ("00_Scheda_paziente.txt", "00_Scheda_paziente.json"));
    let record: Vec<_> = entries.drain(..2).collect();
    let txt = String::from_utf8(record[0].1.clone()).unwrap();
    assert!(txt.starts_with('\u{feff}') && txt.contains("\r\n"));
    assert!(txt.contains("Rossi") && txt.contains("12/05/1980") && txt.contains("DOCUMENTI (3)"));
    assert!(!txt.contains("scartato.png"), "i documenti nel cestino non ci sono");
    let json: serde_json::Value = serde_json::from_slice(&record[1].1).unwrap();
    assert_eq!(json["format"], "mednagement-patient-record");
    assert_eq!(json["patient"]["lastName"], "Rossi");
    assert_eq!(json["documents"].as_array().unwrap().len(), 3);
    let in_zip: Vec<&str> = entries.iter().map(|e| e.0.as_str()).collect();
    for d in json["documents"].as_array().unwrap() {
        assert!(in_zip.contains(&d["fileInZip"].as_str().unwrap()));
        assert_eq!(d["sha256"].as_str().unwrap().len(), 64);
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let names: Vec<&str> = entries.iter().map(|e| e.0.as_str()).collect();
    // i due file con lo stesso nome (maiuscole a parte) hanno lo stesso created_at:
    // quale dei due riceve il suffisso "-2" dipende dall'ordine, quindi si confronta in minuscolo
    let mut got: Vec<String> = names.iter().map(|s| s.to_lowercase()).collect();
    got.sort();
    let mut expected = vec![
        format!("{date}_consenso_passwd").replace("consenso", "Consenso").to_lowercase(),
        format!("{date}_panoramica_rx.jpg"),
        format!("{date}_panoramica_rx-2.jpg"),
    ];
    expected.sort();
    assert_eq!(got, expected);
    for (name, content, method) in &entries {
        if name.ends_with("passwd") {
            assert_eq!(content, &t);
            assert_eq!(*method, CompressionMethod::Deflated);
        } else {
            assert_eq!(*method, CompressionMethod::Stored); // jpg già compresso
            assert!(content == &j1 || content == &j2);
        }
    }
    assert!(db.verify_audit_chain(None).unwrap() > 0);
    let n: i64 = db.conn().query_row("SELECT count(*) FROM audit_log WHERE action='EXPORT_ZIP'", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1);

    // non sovrascrive
    assert!(matches!(st.export_patient_zip(&db, &keys, &pid, &dest), Err(StorageError::DestinationExists)));
    fs::remove_dir_all(dir).ok();
}

#[test]
fn export_zip_scheda_completa_anche_senza_documenti() {
    let (dir, st, db, keys) = setup();
    let pid = db
        .create_patient(&PatientFields {
            phone: Some("333 1234567"),
            email: Some("luca@example.it"),
            address: Some("Via Roma 1, Città"),
            ..PatientFields::new("Luca", "Bianchi", "1975-01-02", Some("BNCLCU75A02H501X"))
        })
        .unwrap();
    db.save_anamnesis(
        &pid,
        &AnamnesisFields { allergies: "Allergia alla penicillina", conditions: "Ipertensione", medications: "Ramipril", clinical_notes: "Protesi superiore" },
    )
    .unwrap();
    db.add_note(&pid, &NoteFields { visit_date: "2026-01-10", reason: "Prima visita", body: "Prima visita: carie 36", next_visit_date: Some("2026-07-10"), teeth: &[36], ..Default::default() }).unwrap();
    db.set_tooth(&pid, 36, &["impianto"]).unwrap();
    db.set_privacy(&pid, Some("2026-03-01"), None).unwrap();
    db.add_note(&pid, &NoteFields { visit_date: "2026-02-01", body: "Controllo dopo 6 mesi", ..Default::default() }).unwrap();
    let a = db.add_appointment(&crate::db::AppointmentFields { patient_id: Some(&pid), day: "2026-02-01", start_min: 570, duration_min: 45, reason: "Igiene", ..Default::default() }).unwrap();
    db.set_appointment_status(&a.id, "assente").unwrap();
    let dest = dir.join("scheda.zip");
    assert_eq!(st.export_patient_zip(&db, &keys, &pid, &dest).unwrap(), ExportReport { documents: 0, plain_bytes: 0 });
    let entries = read_zip(&dest);
    assert_eq!(entries.len(), 2);
    let txt = String::from_utf8(entries[0].1.clone()).unwrap();
    for want in [
        "Bianchi", "Luca", "02/01/1975", "BNCLCU75A02H501X", "333 1234567", "luca@example.it", "Via Roma 1, Città",
        "Allergia alla penicillina", "Ipertensione", "Ramipril", "Protesi superiore", "DIARIO CLINICO (2",
        "Visita del 10/01/2026 — Prima visita", "Prima visita: carie 36", "Richiamo: 10/07/2026", "Controllo dopo 6 mesi",
        "Nessun documento.", "Informativa privacy: firmata il 01/03/2026", "ODONTOGRAMMA", "36: impianto", "Denti: 36",
        "APPUNTAMENTI (1", "01/02/2026 09:30, 45 minuti — Igiene [assente]",
    ] {
        assert!(txt.contains(want), "manca {want:?}");
    }
    let json: serde_json::Value = serde_json::from_slice(&entries[1].1).unwrap();
    assert_eq!(json["patient"]["fiscalCode"], "BNCLCU75A02H501X");
    assert_eq!(json["version"], 4);
    assert_eq!((&json["appointments"][0]["time"], &json["appointments"][0]["status"]), (&"09:30".into(), &"assente".into()));
    assert_eq!(json["dentalChart"][0]["tooth"], 36);
    assert_eq!(json["dentalChart"][0]["conditions"][0], "impianto");
    assert_eq!(json["patient"]["privacySignedOn"], "2026-03-01");
    assert_eq!(json["clinicalDiary"][1]["teeth"][0], 36);
    assert_eq!(json["anamnesis"]["allergies"], "Allergia alla penicillina");
    assert_eq!(json["anamnesis"]["medications"], "Ramipril");
    assert_eq!(json["clinicalDiary"].as_array().unwrap().len(), 2);
    assert_eq!(json["clinicalDiary"][0]["visitDate"], "2026-02-01", "dalla visita più recente");
    assert_eq!(json["clinicalDiary"][1]["nextVisitDate"], "2026-07-10");
    assert!(json["documents"].as_array().unwrap().is_empty());
    let n: i64 = db.conn().query_row("SELECT count(*) FROM audit_log WHERE action='EXPORT_ZIP' AND details='documents=0'", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn export_fallito_non_lascia_zip_parziali() {
    let (dir, st, db, keys) = setup();
    let pid = db.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let a = up(&st, &db, &keys, &pid, "a.jpg", "Panoramica", &data(5000));
    up(&st, &db, &keys, &pid, "b.jpg", "Endorale", &data(5000));
    let dest = dir.join("out.zip");

    // alterazione a lunghezza invariata: si scopre solo durante la decifratura
    let mut bytes = fs::read(st.enc_path(&a)).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    fs::write(st.enc_path(&a), &bytes).unwrap();
    assert!(st.export_patient_zip(&db, &keys, &pid, &dest).is_err());
    assert!(!dest.exists() && !dir.join("out.zip.part").exists());

    // file troncato: scoperto prima ancora di creare lo ZIP
    fs::write(st.enc_path(&a), &bytes[..bytes.len() - 3]).unwrap();
    assert!(matches!(st.export_patient_zip(&db, &keys, &pid, &dest), Err(StorageError::Crypto(CryptoError::SizeMismatch { .. }))));
    assert!(!dest.exists() && !dir.join("out.zip.part").exists());

    // paziente nel cestino
    db.soft_delete_patient(&pid).unwrap();
    assert!(matches!(st.export_patient_zip(&db, &keys, &pid, &dest), Err(StorageError::Db(DbError::PatientInTrash))));
    fs::remove_dir_all(dir).ok();
}

#[test]
fn sanitizzazione_nomi_file() {
    let s = |x: &str| sanitize_filename(x, 120);
    assert_eq!(s("../../etc/passwd"), "passwd");
    assert_eq!(s("C:\\Users\\papa\\rx.jpg"), "rx.jpg");
    assert_eq!(s("a<b>c:d\"e|f?g*h.jpg"), "a_b_c_d_e_f_g_h.jpg");
    assert_eq!(s("referto.pdf. . "), "referto.pdf");
    assert_eq!(s("  rx.jpg  "), "rx.jpg");
    assert_eq!(s(""), "file");
    assert_eq!(s(".."), "file");
    assert_eq!(s("..."), "file");
    assert_eq!(s("tab\there\n.txt"), "tab_here_.txt");
    // nomi riservati di Windows, anche con estensione e in qualsiasi maiuscola
    for n in ["CON", "con.pdf", "NUL.jpg", "Com1.txt", "LPT9.png", "aux", "PRN.tar.gz", "CON .txt"] {
        assert!(s(n).starts_with('_'), "{n} → {}", s(n));
    }
    assert_eq!(s("CONSENSO.pdf"), "CONSENSO.pdf");
    assert_eq!(s("COM10.txt"), "COM10.txt");
    // lunghezza: si accorcia il nome, non l'estensione
    let long = format!("{}.jpg", "è".repeat(200));
    let out = sanitize_filename(&long, 50);
    assert!(out.len() <= 50 && out.ends_with(".jpg") && out.is_char_boundary(out.len()));
    assert!(sanitize_filename(&"x".repeat(500), 40).len() <= 40);
}

#[test]
fn nomi_duplicati_nello_zip() {
    let mut used = HashSet::new();
    assert_eq!(unique_name(&mut used, "a.jpg".into()), "a.jpg");
    assert_eq!(unique_name(&mut used, "A.JPG".into()), "A-2.JPG");
    assert_eq!(unique_name(&mut used, "a.jpg".into()), "a-3.jpg");
    assert_eq!(unique_name(&mut used, "senza_estensione".into()), "senza_estensione");
    assert_eq!(unique_name(&mut used, "senza_estensione".into()), "senza_estensione-2");
}

// ── coerenza, quarantena, purge ──

#[test]
fn coerenza_orfani_mancanti_e_quarantena() {
    let (dir, st, db, keys) = setup();
    let pid = db.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let ok = up(&st, &db, &keys, &pid, "ok.jpg", "Altro", &data(2000));
    let missing = up(&st, &db, &keys, &pid, "manca.jpg", "Altro", &data(2000));
    let short = up(&st, &db, &keys, &pid, "corto.jpg", "Altro", &data(2000));
    fs::remove_file(st.enc_path(&missing)).unwrap();
    let b = fs::read(st.enc_path(&short)).unwrap();
    fs::write(st.enc_path(&short), &b[..b.len() - 4]).unwrap();
    let orphan = new_uuid();
    fs::copy(st.enc_path(&ok), st.enc_path(&orphan)).unwrap(); // simula un upload il cui DB è stato perso
    fs::write(st.root().join("note.txt"), b"altro").unwrap(); // file estranei ignorati

    let rep = st.check_consistency(&db).unwrap();
    assert_eq!(rep, ConsistencyReport {
        orphan_files: vec![orphan.clone()], missing_files: vec![missing.clone()], size_mismatch: vec![short.clone()],
        unreadable: vec![],
    });

    {
        let _busy = st.read_lock(); // upload in corso: non si tocca nulla
        assert!(st.quarantine_orphans(&db, Duration::ZERO).unwrap().is_empty());
        assert!(st.enc_path(&orphan).exists());
    }
    assert!(st.quarantine_orphans(&db, Duration::from_secs(3600)).unwrap().is_empty()); // troppo recente
    assert!(st.enc_path(&orphan).exists());

    assert_eq!(st.quarantine_orphans(&db, Duration::ZERO).unwrap(), vec![orphan.clone()]);
    assert!(!st.enc_path(&orphan).exists());
    assert!(st.quarantine_dir().join(format!("{orphan}.enc")).exists()); // spostato, non cancellato
    assert!(st.check_consistency(&db).unwrap().orphan_files.is_empty());
    fs::remove_dir_all(dir).ok();
}

#[test]
fn purge_elimina_prima_il_file_poi_la_riga() {
    let (dir, st, db, keys) = setup();
    let pid = db.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let old = up(&st, &db, &keys, &pid, "vecchio.jpg", "Altro", &data(500));
    let recent = up(&st, &db, &keys, &pid, "recente.jpg", "Altro", &data(500));
    let live = up(&st, &db, &keys, &pid, "attivo.jpg", "Altro", &data(500));
    db.soft_delete_document(&old).unwrap();
    db.soft_delete_document(&recent).unwrap();
    db.conn()
        .execute(
            "UPDATE documents SET deleted_at = strftime('%Y-%m-%dT%H:%M:%fZ','now','-40 days') WHERE id = ?1",
            rusqlite::params![old],
        )
        .unwrap();
    let rep = st.purge_checked(&db, &only_docs(&[&old]), &|| true).unwrap();
    assert_eq!(rep, PurgeReport { documents: 1, ..Default::default() });
    assert!(!st.enc_path(&old).exists());
    assert!(st.enc_path(&recent).exists() && st.enc_path(&live).exists());
    assert_eq!(st.check_consistency(&db).unwrap(), ConsistencyReport::default());
    assert!(db.verify_audit_chain(None).is_ok());
    fs::remove_dir_all(dir).ok();
}

#[test]
fn quarantena_non_sovrascrive_file_gia_presenti() {
    let (dir, st, db, _k) = setup();
    let orphan = new_uuid();
    fs::write(st.enc_path(&orphan), b"nuovo").unwrap();
    fs::write(st.quarantine_dir().join(format!("{orphan}.enc")), b"vecchio").unwrap();
    assert_eq!(st.quarantine_orphans(&db, Duration::ZERO).unwrap(), vec![orphan.clone()]);
    assert_eq!(fs::read(st.quarantine_dir().join(format!("{orphan}.enc"))).unwrap(), b"vecchio");
    assert_eq!(fs::read(st.quarantine_dir().join(format!("{orphan}-2.enc"))).unwrap(), b"nuovo");
    assert!(!st.enc_path(&orphan).exists());
    fs::remove_dir_all(dir).ok();
}

#[test]
fn creazione_vault_rifiutata_anche_con_file_in_quarantena() {
    let (dir, st, _db, _k) = setup();
    fs::remove_file(st.meta_path()).unwrap();
    fs::write(st.quarantine_dir().join(format!("{}.enc", new_uuid())), b"x").unwrap();
    assert!(matches!(st.create_vault_with_params(PW, tp()), Err(StorageError::VaultNotEmpty)));
    fs::remove_dir_all(dir).ok();
}

#[test]
fn rename_senza_sovrascrittura() {
    let dir = tmpdir();
    let (src, dest) = (dir.join("a.part"), dir.join("a.enc"));
    fs::write(&src, b"nuovo").unwrap();
    fs::write(&dest, b"esistente").unwrap();
    let e = rename_no_clobber(&src, &dest).unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(&dest).unwrap(), b"esistente"); // intatto
    assert!(src.exists()); // la sorgente resta
    fs::remove_file(&dest).unwrap();
    rename_no_clobber(&src, &dest).unwrap();
    assert_eq!(fs::read(&dest).unwrap(), b"nuovo");
    assert!(!src.exists());
    fs::remove_dir_all(dir).ok();
}

#[test]
fn errori_di_pulizia_non_vengono_ignorati() {
    let dir = tmpdir();
    assert!(remove_checked(&dir.join("non-esiste")).is_ok());
    let blocked = dir.join("export.zip.part");
    fs::create_dir_all(blocked.join("dentro")).unwrap(); // una cartella non si rimuove con remove_file
    assert!(remove_checked(&blocked).is_err());
    match fail_with_cleanup(&blocked, StorageError::VaultMissing) {
        StorageError::CleanupFailed { path, cause, .. } => {
            assert_eq!(path, blocked);
            assert!(cause.contains("vault.meta"));
        }
        other => panic!("atteso CleanupFailed, trovato {other:?}"),
    }
    assert!(matches!(fail_with_cleanup(&dir.join("x"), StorageError::VaultMissing), StorageError::VaultMissing));
    fs::remove_dir_all(dir).ok();
}

#[test]
fn senza_audit_ne_viewer_ne_export_consegnano_dati() {
    let (dir, st, db, keys) = setup();
    let pid = db.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let id = up(&st, &db, &keys, &pid, "rx.jpg", "Panoramica", &data(3000));
    db.conn().execute_batch("DROP TABLE audit_log;").unwrap(); // l'audit non può più scrivere

    assert!(matches!(st.open_document(&db, &keys, &id, 1 << 20), Err(StorageError::Db(_))));
    let dest = dir.join("out.zip");
    assert!(st.export_patient_zip(&db, &keys, &pid, &dest).is_err());
    assert!(!dest.exists() && !dir.join("out.zip.part").exists()); // nessuno ZIP in chiaro rimasto
    fs::remove_dir_all(dir).ok();
}

#[test]
fn nomi_enc_validi() {
    assert!(is_enc_name(&format!("{}.enc", new_uuid())));
    for bad in ["abc.enc", "vault.meta", "../x.enc", &format!("{}.enc", new_uuid().to_uppercase()),
                &format!("{}.enc.part", new_uuid()), &format!("{{{}}}.enc", new_uuid())] {
        assert!(!is_enc_name(bad), "{bad}");
    }
}

#[test]
fn purge_con_errore_del_database_rimette_il_file_al_suo_posto() {
    let (dir, st, db, keys) = setup();
    let pid = db.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let old = up(&st, &db, &keys, &pid, "vecchio.jpg", "Altro", &data(500));
    db.soft_delete_document(&old).unwrap();
    db.conn()
        .execute(
            "UPDATE documents SET deleted_at = strftime('%Y-%m-%dT%H:%M:%fZ','now','-40 days') WHERE id = ?1",
            rusqlite::params![old],
        )
        .unwrap();
    // la transazione di purge fallisce
    db.conn()
        .execute_batch("CREATE TRIGGER blocca_purge BEFORE DELETE ON documents BEGIN SELECT RAISE(ABORT, 'disco pieno'); END;")
        .unwrap();
    assert!(st.purge_checked(&db, &only_docs(&[&old]), &|| true).is_err());
    assert!(st.enc_path(&old).exists(), "il file deve tornare al suo posto");
    assert!(files_in(&st.purging_dir()).is_empty());
    assert_eq!(st.check_consistency(&db).unwrap(), ConsistencyReport::default());

    // risolto il problema, il purge successivo va a buon fine
    db.conn().execute_batch("DROP TRIGGER blocca_purge;").unwrap();
    assert_eq!(st.purge_checked(&db, &only_docs(&[&old]), &|| true).unwrap().documents, 1);
    assert!(!st.enc_path(&old).exists());
    assert!(files_in(&st.purging_dir()).is_empty());
    fs::remove_dir_all(dir).ok();
}

/// `rename_no_clobber` crea un segnaposto vuoto e poi ci sposta sopra il file: un blackout nel mezzo.
#[test]
fn purge_interrotto_sul_segnaposto_vuoto() {
    let (dir, st, db, keys) = setup();
    let pid = db.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    // mentre usciva: l'originale è al suo posto, in purging/ c'è un file vuoto
    let leaving = up(&st, &db, &keys, &pid, "esce.jpg", "Altro", &data(500));
    fs::write(st.purging_dir().join(format!("{leaving}.enc")), b"").unwrap();
    // mentre rientrava: l'originale è in purging/, al suo posto c'è un file vuoto
    let back = up(&st, &db, &keys, &pid, "rientra.jpg", "Altro", &data(700));
    fs::rename(st.enc_path(&back), st.purging_dir().join(format!("{back}.enc"))).unwrap();
    fs::write(st.enc_path(&back), b"").unwrap();

    st.purge_checked(&db, &PurgeScope::default(), &|| true).unwrap();
    assert!(files_in(&st.purging_dir()).is_empty());
    assert_eq!(st.open_document(&db, &keys, &leaving, 1 << 20).unwrap().1.len(), 500);
    assert_eq!(st.open_document(&db, &keys, &back, 1 << 20).unwrap().1.len(), 700);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn purge_interrotto_si_recupera_alla_volta_successiva() {
    let (dir, st, db, keys) = setup();
    let pid = db.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    // crash dopo lo spostamento ma PRIMA del commit: la riga c'è ancora → il file torna
    let alive = up(&st, &db, &keys, &pid, "ancora.jpg", "Altro", &data(500));
    fs::rename(st.enc_path(&alive), st.purging_dir().join(format!("{alive}.enc"))).unwrap();
    // crash DOPO il commit: la riga non c'è più → il file si cancella
    let gone = new_uuid();
    fs::write(st.purging_dir().join(format!("{gone}.enc")), b"resto").unwrap();
    // altro nella cartella: non si tocca
    fs::write(st.purging_dir().join("leggimi.txt"), b"x").unwrap();

    assert_eq!(st.purge_checked(&db, &PurgeScope::default(), &|| true).unwrap(), PurgeReport::default());
    assert!(st.enc_path(&alive).exists());
    assert_eq!(files_in(&st.purging_dir()), vec!["leggimi.txt".to_string()]);
    assert_eq!(st.open_document(&db, &keys, &alive, 1 << 20).unwrap().1.len(), 500);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn viewer_ed_export_non_consegnano_nulla_se_la_sessione_finisce() {
    let (dir, st, db, keys) = setup();
    let pid = db.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let id = up(&st, &db, &keys, &pid, "rx.jpg", "Panoramica", &data(5000));
    up(&st, &db, &keys, &pid, "rx2.jpg", "Panoramica", &data(5000));
    let opens = || -> i64 {
        db.conn().query_row("SELECT count(*) FROM audit_log WHERE action = 'OPEN_FILE'", [], |r| r.get(0)).unwrap()
    };
    assert!(matches!(st.open_document_checked(&db, &keys, &id, 1 << 20, &|| false), Err(StorageError::Cancelled)));
    assert_eq!(opens(), 0); // niente OPEN_FILE per un documento non consegnato

    // l'archivio si blocca dopo il primo documento dello ZIP
    let calls = std::cell::Cell::new(0);
    let dest = dir.join("export.zip");
    let r = st.export_patient_zip_checked(&db, &keys, &pid, &dest, &|| {
        calls.set(calls.get() + 1);
        calls.get() <= 1
    });
    assert!(matches!(r, Err(StorageError::Cancelled)));
    assert!(!dest.exists());
    assert!(files_in(&dir).iter().all(|n| !n.ends_with(".part")));
    // ...e anche se si blocca solo alla fine, prima del rename
    let calls = std::cell::Cell::new(0);
    let r = st.export_patient_zip_checked(&db, &keys, &pid, &dest, &|| {
        calls.set(calls.get() + 1);
        calls.get() <= 2
    });
    assert!(matches!(r, Err(StorageError::Cancelled)));
    assert!(!dest.exists());
    fs::remove_dir_all(dir).ok();
}

#[test]
fn coerenza_segnala_file_illeggibili_e_purge_riporta_pulizie_in_sospeso() {
    let (dir, st, db, keys) = setup();
    let pid = db.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let id = up(&st, &db, &keys, &pid, "rx.jpg", "Altro", &data(500));
    // intestazione rovinata, lunghezza invariata
    let mut bytes = fs::read(st.enc_path(&id)).unwrap();
    bytes[0] ^= 0xFF;
    fs::write(st.enc_path(&id), &bytes).unwrap();
    let rep = st.check_consistency(&db).unwrap();
    assert_eq!(rep.unreadable, vec![id.clone()]);
    assert!(rep.size_mismatch.is_empty() && rep.missing_files.is_empty());

    // purge interrotto dal blocco: nulla viene spostato
    let old = up(&st, &db, &keys, &pid, "vecchio.jpg", "Altro", &data(500));
    db.soft_delete_document(&old).unwrap();
    db.conn()
        .execute(
            "UPDATE documents SET deleted_at = strftime('%Y-%m-%dT%H:%M:%fZ','now','-40 days') WHERE id = ?1",
            rusqlite::params![old],
        )
        .unwrap();
    let r = st.purge_checked(&db, &only_docs(&[&old]), &|| false).unwrap();
    assert!(r.interrupted && r.documents == 0);
    assert!(st.enc_path(&old).exists());
    assert!(st.quarantine_orphans_checked(&db, Duration::ZERO, &|| false).unwrap().is_empty());
    fs::remove_dir_all(dir).ok();
}


#[test]
fn recupero_anche_con_vault_meta_perso_e_pulizia_dei_residui() {
    let (dir, st, _db, keys) = setup();
    let (key, sealed) = st.prepare_recovery(PW).unwrap();
    st.commit_recovery(&sealed).unwrap();
    assert!(st.has_recovery());
    assert!(matches!(st.prepare_recovery("password sbagliata"), Err(StorageError::Crypto(CryptoError::WrongPasswordOrCorrupted))));
    assert!(st.has_recovery()); // il tentativo fallito non tocca il file esistente

    // vault.meta perso: la chiave di recupero lo ricrea, con le stesse chiavi
    fs::remove_file(st.meta_path()).unwrap();
    let k2 = st.recover(&key, PW2, tp()).unwrap();
    assert_eq!(k2.files_key(), keys.files_key());
    assert_eq!(st.unlock(PW2).unwrap().files_key(), keys.files_key());
    // vault.meta rovinato: idem
    fs::write(st.meta_path(), b"rovinato").unwrap();
    st.recover(&key, PW, tp()).unwrap();
    assert!(st.unlock(PW).is_ok());

    // crash durante una rigenerazione: il .bak con la chiave vecchia sparisce allo sblocco
    fs::copy(st.recovery_path(), st.recovery_bak()).unwrap();
    st.unlock(PW).unwrap();
    assert!(!st.recovery_bak().exists());
    assert!(files_in(st.root()).iter().all(|n| !n.ends_with(".tmp")));
    fs::remove_dir_all(dir).ok();
}

/// `proceed()` che risponde sì le prime `n` volte, poi no (l'archivio si blocca a metà).
fn proceed_for(n: u32) -> impl Fn() -> bool {
    let calls = std::cell::Cell::new(0u32);
    move || {
        calls.set(calls.get() + 1);
        calls.get() <= n
    }
}

#[test]
fn verifica_interrotta_a_meta_file_non_segnala_alterazioni() {
    let (dir, st, db, keys) = setup();
    let pid = db.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    up(&st, &db, &keys, &pid, "grande.bin", "Altro", &data(9 * 1024 * 1024));
    // sì al controllo prima del file, no a quello a 8 MiB: bloccato a metà file
    let rep = st.verify_all_checked(&db, &keys, &proceed_for(1), &mut |_, _| {}).unwrap();
    assert!(rep.interrupted);
    assert!(rep.problems.is_empty(), "un blocco non è un documento alterato: {:?}", rep.problems);
    // senza blocco il file risulta integro
    let rep = st.verify_all_checked(&db, &keys, &|| true, &mut |_, _| {}).unwrap();
    assert!(!rep.interrupted && rep.problems.is_empty() && rep.checked == 1);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn ripristino_dalla_quarantena_si_ferma_se_l_archivio_si_blocca() {
    let (dir, st, db, keys) = setup();
    let pid = db.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let id = new_uuid();
    let name = format!("{id}.enc");
    fs::create_dir_all(st.quarantine_dir()).unwrap();
    let out = fs::File::create(st.quarantine_dir().join(&name)).unwrap();
    crate::crypto::encrypt_stream(keys.files_key(), &id, Cursor::new(data(9 * 1024 * 1024)), out).unwrap();

    for n in [0, 1] {
        // la decifratura chiede a 8 MiB, poi c'è il controllo prima dello spostamento:
        // n=0 bloccato durante la decifratura, n=1 subito prima dello spostamento
        let r = st.restore_quarantined(&db, &keys, &name, &pid, "lastra.bin", "application/octet-stream", "Altro", &proceed_for(n));
        assert!(matches!(r, Err(StorageError::Cancelled)), "n={n}: {r:?}");
        assert!(st.quarantine_dir().join(&name).exists(), "il file resta in quarantena");
        assert!(!st.enc_path(&id).exists());
        assert!(db.get_document(&id).is_err());
    }
    assert_eq!(st.restore_quarantined(&db, &keys, &name, &pid, "lastra.bin", "application/octet-stream", "Altro", &|| true).unwrap(), id);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn export_di_un_documento_si_ferma_se_l_archivio_si_blocca() {
    let (dir, st, db, keys) = setup();
    let pid = db.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", None)).unwrap();
    let id = up(&st, &db, &keys, &pid, "grande.bin", "Altro", &data(9 * 1024 * 1024));
    let out = dir.join("out");
    fs::create_dir_all(&out).unwrap();
    let dest = out.join("grande.bin");
    for n in [1, 2] {
        // controlli a 0 e 8 MiB, poi prima della consegna: n=1 bloccato a metà decifratura,
        // n=2 a file completo ma non ancora consegnato
        let r = st.export_document(&db, &keys, &id, &dest, &proceed_for(n));
        assert!(matches!(r, Err(StorageError::Cancelled)), "n={n}: {r:?}");
        assert!(files_in(&out).is_empty(), "nessun file in chiaro, nemmeno .part: {:?}", files_in(&out));
    }
    assert_eq!(st.export_document(&db, &keys, &id, &dest, &|| true).unwrap(), 9 * 1024 * 1024);
    fs::remove_dir_all(dir).ok();
}

/// `vault.recovery` scritto dalla 0.9.0, e la sua chiave come stampata allora.
const RECOVERY_0_9_0: &str = "44564c5401080000000200000001000000d04a94fbc8604061a61cc254cc658bb9e1474c9d0a5f2a1891451d70b38e23\
     581e9715f92184c0df89b847ca4abbef7b778b4bf8b0e4ede75110d40777d6d19e30159c0ef79b9567e8efc52b";
const RECOVERY_KEY_0_9_0: &str = "FH2M-WQVJ-PCFA-M8FG-KE17-KBF0-R01J-6STF";

#[test]
fn chiave_di_recupero_di_una_versione_precedente() {
    let dir = tmpdir();
    let st = Storage::open(&dir.join("vault")).unwrap();
    let bytes: Vec<u8> = (0..RECOVERY_0_9_0.len()).step_by(2).map(|i| u8::from_str_radix(&RECOVERY_0_9_0[i..i + 2], 16).unwrap()).collect();
    fs::write(st.recovery_path(), &bytes).unwrap();
    let old = crate::crypto::RecoveryKey::parse(RECOVERY_KEY_0_9_0).unwrap();
    let keys = st.recover(&old, PW, tp()).unwrap();

    // generarne una nuova non tocca il disco: il foglio vecchio vale ancora
    let before = files_in(st.root());
    let (new, sealed) = st.prepare_recovery(PW).unwrap();
    assert_eq!(files_in(st.root()), before);
    assert_eq!(fs::read(st.recovery_path()).unwrap(), bytes);
    assert_eq!(st.recover(&old, PW, tp()).unwrap().files_key(), keys.files_key());
    assert!(st.recover(&new, PW, tp()).is_err());

    // confermata: vale solo la nuova, e la conferma si può ripetere
    st.commit_recovery(&sealed).unwrap();
    st.commit_recovery(&sealed).unwrap();
    assert!(st.recover(&old, PW, tp()).is_err());
    assert_eq!(st.recover(&new, PW, tp()).unwrap().files_key(), keys.files_key());
    assert_eq!(files_in(st.root()), before, "nessun residuo");
    fs::remove_dir_all(dir).ok();
}

#[test]
fn conferma_della_chiave_non_riuscita_lascia_la_precedente() {
    let (dir, st, _db, _keys) = setup();
    let (old, sealed) = st.prepare_recovery(PW).unwrap();
    st.commit_recovery(&sealed).unwrap();
    let (new, sealed) = st.prepare_recovery(PW).unwrap();
    fs::create_dir(st.recovery_tmp()).unwrap(); // non si può scrivere
    assert!(st.commit_recovery(&sealed).is_err());
    assert!(st.recover(&old, PW, tp()).is_ok());
    fs::remove_dir(st.recovery_tmp()).unwrap();
    st.commit_recovery(&sealed).unwrap(); // riprovando riesce
    assert!(st.recover(&new, PW, tp()).is_ok() && st.recover(&old, PW, tp()).is_err());
    fs::remove_dir_all(dir).ok();
}
