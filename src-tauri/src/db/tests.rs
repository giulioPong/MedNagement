use super::*;
#[allow(unused_imports)]
use crate::db::PatientFields;
use crate::crypto::{create_vault_with_params, KdfParams};
use sha2::Digest;
use std::path::PathBuf;

const CF: &str = "RSSMRA80E12A944X";

fn keys() -> Keys {
    create_vault_with_params("password di prova", KdfParams { m_kib: 8, t: 2, p: 1 }).unwrap().keys
}
fn db() -> Db { Db::open_in_memory(&keys(), "admin").unwrap() }
fn tmpdir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("gestionale-db-{}", new_uuid()));
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn patient(d: &Db, first: &str, last: &str, birth: &str) -> String {
    d.create_patient(&PatientFields::new(first, last, birth, None)).unwrap()
}
fn doc(d: &Db, patient_id: &str, tag: &str) -> String {
    let id = new_uuid();
    d.add_document(&NewDocument {
        id: &id, patient_id, original_filename: "rx.jpg", mime_type: "image/jpeg",
        category_tag: tag, size_bytes: 1234, sha256: [0xAB; 32],
    })
    .unwrap();
    id
}
fn backdate(d: &Db, table: &str, id: &str, days: u32) {
    d.conn
        .execute(
            &format!("UPDATE {table} SET deleted_at = strftime('%Y-%m-%dT%H:%M:%fZ','now',?1) WHERE id = ?2"),
            params![format!("-{days} days"), id],
        )
        .unwrap();
}

// ── SQLCipher ──

#[test]
fn sqlcipher_presente_e_fts5_trigram_disponibile() {
    let d = db();
    let v: String = d.conn.query_row("PRAGMA cipher_version", [], |r| r.get(0)).unwrap();
    assert!(!v.is_empty());
    patient(&d, "Mario", "Rossi", "1980-05-12");
    assert_eq!(d.search_patients("ross", 10).unwrap().len(), 1);
}

#[test]
fn file_su_disco_e_cifrato_wal_compreso() {
    let dir = tmpdir();
    let k = keys();
    {
        let d = Db::create(&dir.join("t.db"), &k, "admin").unwrap();
        patient(&d, "Zxqvwk", "Qwxzvj", "1980-05-12");
        // ancora aperto: i dati possono stare nel file -wal
        let all: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
        assert!(all.iter().any(|p| p.to_string_lossy().ends_with("-wal")));
        for p in &all {
            let bytes = std::fs::read(p).unwrap();
            assert!(!bytes.windows(6).any(|w| w == b"Zxqvwk" || w == b"Qwxzvj" || w == b"zxqvwk"), "{p:?}");
            assert!(!bytes.starts_with(b"SQLite format 3"), "{p:?}");
        }
    }
    let main = std::fs::read(dir.join("t.db")).unwrap();
    assert!(!main.starts_with(b"SQLite format 3"));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn riapertura_con_chiave_giusta_e_rifiuto_con_chiave_sbagliata() {
    let dir = tmpdir();
    let k = keys();
    let path = dir.join("t.db");
    {
        let d = Db::create(&path, &k, "admin").unwrap();
        patient(&d, "Mario", "Rossi", "1980-05-12");
    }
    let d = Db::open(&path, &k, "admin").unwrap();
    assert_eq!(d.search_patients("rossi", 10).unwrap().len(), 1); // indice FTS persistito
    drop(d);
    assert!(matches!(Db::open(&path, &keys(), "admin"), Err(DbError::WrongKeyOrNotDatabase)));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn open_non_crea_mai_il_database() {
    let dir = tmpdir();
    let k = keys();
    let missing = dir.join("non-esiste.db");
    assert!(matches!(Db::open(&missing, &k, "admin"), Err(DbError::DatabaseMissing)));
    assert!(!missing.exists()); // nessun file creato come effetto collaterale

    let empty = dir.join("vuoto.db");
    std::fs::write(&empty, b"").unwrap();
    assert!(matches!(Db::open(&empty, &k, "admin"), Err(DbError::DatabaseMissing)));
    assert_eq!(std::fs::metadata(&empty).unwrap().len(), 0); // e non l'ha inizializzato

    assert!(matches!(Db::open(&dir, &k, "admin"), Err(DbError::DatabaseMissing))); // una cartella

    let path = dir.join("t.db");
    drop(Db::create(&path, &k, "admin").unwrap());
    assert!(matches!(Db::create(&path, &k, "admin"), Err(DbError::AlreadyExists)));
    assert!(Db::open(&path, &k, "admin").is_ok());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn database_su_file_usa_wal_e_synchronous_full() {
    let dir = tmpdir();
    let d = Db::create(&dir.join("t.db"), &keys(), "admin").unwrap();
    let mode: String = d.conn.query_row("PRAGMA journal_mode", [], |r| r.get(0)).unwrap();
    let sync: i64 = d.conn.query_row("PRAGMA synchronous", [], |r| r.get(0)).unwrap();
    assert_eq!(mode.to_lowercase(), "wal");
    assert_eq!(sync, 2); // FULL
    drop(d);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn backup_cifrato_consistente_e_apribile() {
    let dir = tmpdir();
    let k = keys();
    let d = Db::create(&dir.join("t.db"), &k, "admin").unwrap();
    let pid = patient(&d, "Mario", "Rossi", "1980-05-12");
    doc(&d, &pid, "Panoramica");
    let bk = dir.join("backup.db");
    d.backup_to(&bk, &k).unwrap();
    assert!(d.backup_to(&bk, &k).is_err()); // non sovrascrive

    let bytes = std::fs::read(&bk).unwrap();
    assert!(!bytes.starts_with(b"SQLite format 3"));
    assert!(!bytes.windows(5).any(|w| w == b"Rossi"));

    let b = Db::open(&bk, &k, "admin").unwrap();
    assert_eq!(b.search_patients("ross", 10).unwrap().len(), 1);
    assert_eq!(b.verify_audit_chain(None).unwrap(), 2);
    drop(b);
    assert!(Db::open(&bk, &keys(), "admin").is_err());
    std::fs::remove_dir_all(dir).ok();
}

// ── schema / migrazioni ──

#[test]
fn migrazioni_idempotenti() {
    let mut d = db();
    migrate(&mut d.conn).unwrap();
    let v: usize = d.conn.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
    assert_eq!(v, MIGRATIONS.len());
}

#[test]
fn aggiornamento_da_v1_conserva_dati_e_audit() {
    let dir = tmpdir();
    let path = dir.join("v1.db");
    let k = keys();
    // database come lo creava la versione con il solo schema V1
    let (pid, events) = {
        let mut conn = Connection::open(&path).unwrap();
        apply_key(&conn, &k).unwrap();
        conn.pragma_update_and_check(None, "journal_mode", "WAL", |_| Ok(())).unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        migrate_to(&mut conn, 1).unwrap();
        let v: usize = conn.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
        assert_eq!(v, 1);
        let no_settings: i64 = conn
            .query_row("SELECT count(*) FROM sqlite_master WHERE name = 'settings'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(no_settings, 0);
        let d = Db { conn, audit_key: Zeroizing::new(*k.audit_key()), actor: "admin".into(), audit_mark: None };
        // come la scriveva la versione V1 (le colonne dei recapiti non esistono ancora)
        let pid = new_uuid();
        d.conn
            .execute(
                "INSERT INTO patients (id, first_name, last_name, birth_date) VALUES (?1, 'Mario', 'Rossi', '1980-05-12')",
                params![pid],
            )
            .unwrap();
        d.log_audit("CREATE_PATIENT", Some(&pid), None).unwrap();
        doc(&d, &pid, "Panoramica");
        d.log_audit("VIEW_PATIENT", Some(&pid), None).unwrap();
        let events = d.verify_audit_chain(None).unwrap();
        assert_eq!(events, 3);
        (pid, events)
    };

    // l'app nuova lo apre: la migrazione V2 parte da sola
    let d = Db::open(&path, &k, "admin").unwrap();
    let v: usize = d.conn.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
    assert_eq!(v, MIGRATIONS.len());
    let p = d.get_patient(&pid).unwrap();
    assert_eq!(p.last_name, "Rossi");
    assert_eq!((p.phone, p.email, p.address), (None, None, None), "recapiti (V3, V5) presenti e vuoti");
    // V6: l'ultima apertura ricavata una volta dal registro (VIEW_PATIENT scritto in V1)
    let (list, _) = d.list_patients(PatientSort::LastOpened, 10, 0).unwrap();
    assert!(list[0].last_opened.is_some(), "ultima apertura recuperata dal registro");
    // la tabella dei documenti ricostruita in V5 ha tenuto tutto, e accetta le categorie nuove
    let docs = d.list_documents(&pid, None).unwrap();
    assert_eq!((docs.len(), docs[0].category_tag.as_str()), (1, "Panoramica"));
    d.conn.execute("UPDATE documents SET category_tag = 'Documenti cartacei' WHERE id = ?1", params![docs[0].id]).unwrap();
    assert!(d.conn.execute("UPDATE documents SET category_tag = 'Radiografia' WHERE id = ?1", params![docs[0].id]).is_err());
    assert_eq!(d.list_documents(&pid, None).unwrap().len(), 1);
    assert_eq!(d.verify_audit_chain(None).unwrap(), events, "catena dell'audit intatta");

    // prima di migrare è stata messa da parte una copia cifrata della V1
    let copy = pre_migration_path(&path, 1);
    assert!(copy.exists(), "copia prima della migrazione");
    let bytes = std::fs::read(&copy).unwrap();
    assert!(!bytes.starts_with(b"SQLite format 3"), "la copia è cifrata");
    {
        let c = Connection::open(&copy).unwrap();
        apply_key(&c, &k).unwrap();
        let v: usize = c.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
        assert_eq!(v, 1, "la copia è ancora allo schema V1");
        let n: i64 = c.query_row("SELECT count(*) FROM patients", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
    }

    // la tabella nuova funziona
    d.set_setting(SETTING_AUDIT_FULL_CHECK_AT, Some("90")).unwrap();
    assert_eq!(d.get_setting(SETTING_AUDIT_FULL_CHECK_AT).unwrap().as_deref(), Some("90"));
    d.set_setting(SETTING_AUDIT_FULL_CHECK_AT, None).unwrap();
    assert_eq!(d.get_setting(SETTING_AUDIT_FULL_CHECK_AT).unwrap(), None);
    assert!(d.set_setting("chiave_inventata", Some("1")).is_err());
    // una nuova scrittura di audit si aggancia alla catena vecchia
    d.log_audit("VIEW_PATIENT", Some(&pid), None).unwrap();
    assert_eq!(d.verify_audit_chain(None).unwrap(), events + 1);
    drop(d);

    // riaprirlo non rifà nulla, e la copia della V1 resta com'era
    let before = std::fs::metadata(&copy).unwrap().modified().unwrap();
    let d = Db::open(&path, &k, "admin").unwrap();
    assert_eq!(d.verify_audit_chain(None).unwrap(), events + 1);
    drop(d);
    assert_eq!(std::fs::metadata(&copy).unwrap().modified().unwrap(), before);
    assert!(!pre_migration_path(&path, 2).exists(), "nessuna copia se non c'è nulla da migrare");
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn database_di_una_versione_piu_nuova_non_si_tocca() {
    let mut d = db();
    d.conn.pragma_update(None, "user_version", (MIGRATIONS.len() + 1) as i64).unwrap();
    assert!(matches!(migrate(&mut d.conn), Err(DbError::InvalidState(_))));
}

#[test]
fn migration_v1_congelata() {
    let h = hex(&Sha256::digest(MIGRATION_V1.replace("\r\n", "\n").as_bytes()));
    match FROZEN_V1_SHA256 {
        Some(f) => assert_eq!(h, f, "MIGRATION_V1 è congelata: crea una nuova migrazione"),
        None => eprintln!("MIGRATION_V1 sha256 = {h}"),
    }
}

#[test]
fn data_di_nascita_solo_date_reali() {
    let d = db();
    let raw = |b: &str| d.conn.execute(
        "INSERT INTO patients (id, first_name, last_name, birth_date) VALUES (?1,'A','Bbb',?2)",
        params![new_uuid(), b],
    );
    for ok in ["2024-02-29", "2000-02-29", "1900-01-01", "2023-12-31"] {
        assert!(raw(ok).is_ok(), "{ok} dovrebbe essere accettata");
    }
    for bad in ["2023-02-29", "2023-02-30", "2023-02-32", "1900-02-29", "1899-12-31", "2023-13-01",
                "2023-1-5", "05/12/1980", "not-a-date", ""] {
        assert!(raw(bad).is_err(), "{bad} dovrebbe essere rifiutata");
    }
}

#[test]
fn data_futura_rifiutata_in_rust_e_oggi_accettato() {
    let d = db();
    assert!(matches!(d.create_patient(&PatientFields::new("A", "Bbb", "2999-01-01", None)), Err(DbError::InvalidInput(_))));
    assert!(matches!(d.create_patient(&PatientFields::new("A", "Bbb", "2023-02-30", None)), Err(DbError::InvalidInput(_))));
    let today: String = d.conn.query_row("SELECT date('now','localtime')", [], |r| r.get(0)).unwrap();
    assert!(d.create_patient(&PatientFields::new("Neo", "Nato", &today, None)).is_ok());
}

#[test]
fn uuid_validati_dal_database() {
    let d = db();
    let ins = |id: &str| d.conn.execute(
        "INSERT INTO patients (id, first_name, last_name, birth_date) VALUES (?1,'A','Bbb','2000-01-01')",
        params![id],
    );
    assert!(ins("abc").is_err());
    assert!(ins("../../etc/passwd").is_err());
    assert!(ins(&new_uuid().to_uppercase()).is_err());
    assert!(ins(&new_uuid()).is_ok());
}

#[test]
fn vincoli_sui_documenti() {
    let d = db();
    let pid = patient(&d, "Mario", "Rossi", "1980-05-12");
    let raw = |id: &str, path: &str, size: i64, sha: &str, tag: &str| d.conn.execute(
        "INSERT INTO documents (id, patient_id, original_filename, mime_type, category_tag, encrypted_path, size_bytes, sha256)
         VALUES (?1, ?2, 'x', 'x', ?3, ?4, ?5, ?6)",
        params![id, pid, tag, path, size, sha],
    );
    let good_sha = "a".repeat(64);
    let id = new_uuid();
    assert!(raw(&id, &format!("{id}.enc"), 10, &good_sha, "Altro").is_ok());
    let id2 = new_uuid();
    assert!(raw(&id2, "altro.enc", 10, &good_sha, "Altro").is_err()); // path ≠ id.enc
    assert!(raw(&id2, &format!("../{id2}.enc"), 10, &good_sha, "Altro").is_err());
    assert!(raw(&id2, &format!("{id2}.enc"), -1, &good_sha, "Altro").is_err());
    assert!(raw(&id2, &format!("{id2}.enc"), 10, "abc", "Altro").is_err());
    assert!(raw(&id2, &format!("{id2}.enc"), 10, &"G".repeat(64), "Altro").is_err());
    assert!(raw(&id2, &format!("{id2}.enc"), 10, &good_sha, "Boh").is_err());
    // FK
    assert!(d.conn.execute(
        "INSERT INTO documents (id, patient_id, original_filename, mime_type, encrypted_path, size_bytes, sha256)
         VALUES (?1, ?2, 'x','x', ?1 || '.enc', 1, ?3)",
        params![new_uuid(), new_uuid(), good_sha],
    ).is_err());
}

// ── pazienti e ricerca ──

#[test]
fn ricerca_per_sottostringa_case_insensitive() {
    let d = db();
    d.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", Some(CF))).unwrap();
    patient(&d, "Luca", "Bianchi", "1975-01-02");
    assert_eq!(d.search_patients("ross", 10).unwrap().len(), 1);
    assert_eq!(d.search_patients("ROSSI mar", 10).unwrap().len(), 1);
    assert_eq!(d.search_patients("rssmra", 10).unwrap().len(), 1);
    assert!(d.search_patients("xyz", 10).unwrap().is_empty());
}

#[test]
fn ricerca_con_1_o_2_caratteri_usa_il_prefisso() {
    let d = db();
    patient(&d, "Giulia", "Re", "1990-01-01");
    patient(&d, "Mario", "Rossi", "1980-05-12");
    let re = d.search_patients("re", 10).unwrap();
    assert_eq!(re.len(), 1);
    assert_eq!(re[0].last_name, "Re");
    assert_eq!(d.search_patients("R", 10).unwrap().len(), 2);
    assert_eq!(d.search_patients("ros ma", 10).unwrap().len(), 1);
    assert!(d.search_patients("%", 10).unwrap().is_empty());
    assert!(d.search_patients("   ", 10).unwrap().is_empty());
    assert!(d.search_patients("ro\"ssi OR *", 10).is_ok());
}

#[test]
fn omonimi_distinguibili_per_data_nascita() {
    let d = db();
    patient(&d, "Mario", "Rossi", "1980-05-12");
    patient(&d, "Mario", "Rossi", "1962-11-30");
    let hits = d.search_patients("rossi", 10).unwrap();
    assert_eq!(hits.len(), 2);
    assert_ne!(hits[0].birth_date, hits[1].birth_date);
}

#[test]
fn indice_fts_segue_gli_update() {
    let d = db();
    let id = patient(&d, "Mario", "Rossi", "1980-05-12");
    d.conn.execute("UPDATE patients SET last_name='Verdi' WHERE id=?1", params![id]).unwrap();
    assert!(d.search_patients("rossi", 10).unwrap().is_empty());
    assert_eq!(d.search_patients("verdi", 10).unwrap().len(), 1);
}

#[test]
fn codice_fiscale_normalizzato_univoco_e_validato() {
    let d = db();
    let id = d.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", Some(" rssmra80e12a944x "))).unwrap();
    let stored: String = d.conn.query_row("SELECT fiscal_code FROM patients WHERE id=?1", params![id], |r| r.get(0)).unwrap();
    assert_eq!(stored, CF);
    match d.create_patient(&PatientFields::new("Altro", "Paziente", "1990-01-01", Some(CF))) {
        Err(DbError::DuplicateFiscalCode { existing_id }) => assert_eq!(existing_id, id),
        other => panic!("atteso DuplicateFiscalCode, trovato {other:?}"),
    }
    assert!(d.create_patient(&PatientFields::new("A", "Bbb", "1990-01-01", Some("  "))).is_ok());
    assert!(d.create_patient(&PatientFields::new("C", "Ddd", "1990-01-01", Some(""))).is_ok());
    assert!(matches!(d.create_patient(&PatientFields::new("E", "Fff", "1990-01-01", Some("ABC"))), Err(DbError::InvalidInput(_))));
    // il CHECK vale anche fuori da Rust
    let raw = |cf: &str| d.conn.execute(
        "INSERT INTO patients (id, first_name, last_name, birth_date, fiscal_code) VALUES (?1,'A','Bbb','2000-01-01',?2)",
        params![new_uuid(), cf]);
    assert!(raw("rssmra80e12a944y").is_err());
    assert!(raw("ABC").is_err());
}

// ── cestino ──

#[test]
fn cestino_paziente_con_documenti_e_ripristino() {
    let d = db();
    let pid = patient(&d, "Mario", "Rossi", "1980-05-12");
    let d1 = doc(&d, &pid, "Panoramica");
    let d2 = doc(&d, &pid, "Endorale");
    d.soft_delete_document(&d1).unwrap(); // cestinato prima, separatamente

    d.soft_delete_patient(&pid).unwrap();
    assert!(d.search_patients("rossi", 10).unwrap().is_empty());
    assert!(matches!(d.soft_delete_patient(&pid), Err(DbError::InvalidState(_))));
    assert!(matches!(d.restore_document(&d2), Err(DbError::PatientInTrash)));
    assert!(matches!(
        d.add_document(&NewDocument { id: &new_uuid(), patient_id: &pid, original_filename: "x", mime_type: "x",
            category_tag: "Altro", size_bytes: 1, sha256: [1; 32] }),
        Err(DbError::PatientInTrash)
    ));

    d.restore_patient(&pid).unwrap();
    assert_eq!(d.search_patients("rossi", 10).unwrap().len(), 1);
    let active: Vec<String> = d.conn.prepare("SELECT id FROM documents WHERE deleted_at IS NULL").unwrap()
        .query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect();
    assert_eq!(active, vec![d2.clone()]); // d1 resta nel cestino: era stato cestinato prima
    d.restore_document(&d1).unwrap();
    assert!(matches!(d.restore_document(&d1), Err(DbError::InvalidState(_))));
    assert_eq!(d.verify_audit_chain(None).unwrap(), 7);
}

#[test]
fn ripristino_paziente_fallisce_se_il_cf_e_stato_riusato() {
    let d = db();
    let a = d.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", Some(CF))).unwrap();
    d.soft_delete_patient(&a).unwrap();
    let b = d.create_patient(&PatientFields::new("Genitore", "Rossi", "1950-01-01", Some(CF))).unwrap();
    match d.restore_patient(&a) {
        Err(DbError::DuplicateFiscalCode { existing_id }) => assert_eq!(existing_id, b),
        other => panic!("atteso DuplicateFiscalCode, trovato {other:?}"),
    }
    // l'operazione fallita non ha lasciato modifiche né audit
    let del: Option<String> = d.conn.query_row("SELECT deleted_at FROM patients WHERE id=?1", params![a], |r| r.get(0)).unwrap();
    assert!(del.is_some());
}

#[test]
fn aggiunta_documento_valida_gli_input() {
    let d = db();
    let pid = patient(&d, "Mario", "Rossi", "1980-05-12");
    fn mk<'a>(id: &'a str, pid: &'a str, name: &'a str, tag: &'a str) -> NewDocument<'a> {
        NewDocument { id, patient_id: pid, original_filename: name, mime_type: "image/jpeg",
            category_tag: tag, size_bytes: 1, sha256: [1; 32] }
    }
    let id = new_uuid();
    assert!(matches!(d.add_document(&mk(&id, &pid, "  ", "Altro")), Err(DbError::InvalidInput(_))));
    assert!(matches!(d.add_document(&mk(&id, &pid, "x", "Boh")), Err(DbError::InvalidInput(_))));
    assert!(matches!(d.add_document(&mk(&id, &new_uuid(), "x", "Altro")), Err(DbError::NotFound)));
    assert!(d.add_document(&mk(&id, &pid, "x", "Scan 3D")).is_ok());
}

#[test]
fn modifica_paziente_e_lettura_documenti() {
    let d = db();
    let a = d.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", Some(CF))).unwrap();
    let b = d.create_patient(&PatientFields::new("Luca", "Bianchi", "1975-01-02", Some("BNCLCU75A02A944Z"))).unwrap();
    d.update_patient(&a, &PatientFields { ..PatientFields::new("Marco", "Rossetti", "1980-05-13", Some(CF)) }).unwrap();
    assert!(d.search_patients("rossi", 10).unwrap().is_empty()); // FTS aggiornato
    assert_eq!(d.search_patients("rossett", 10).unwrap()[0].birth_date, "1980-05-13");
    assert!(matches!(
        d.update_patient(&a, &PatientFields { ..PatientFields::new("Marco", "Rossetti", "1980-05-13", Some("BNCLCU75A02A944Z")) }),
        Err(DbError::DuplicateFiscalCode { existing_id }) if existing_id == b
    ));
    assert!(matches!(d.update_patient(&a, &PatientFields { ..PatientFields::new("", "X", "1980-05-13", None) }), Err(DbError::InvalidInput(_))));
    assert!(matches!(d.update_patient(&a, &PatientFields { ..PatientFields::new("M", "R", "2023-02-30", None) }), Err(DbError::InvalidInput(_))));
    assert!(matches!(d.update_patient(&new_uuid(), &PatientFields { ..PatientFields::new("M", "R", "1980-01-01", None) }), Err(DbError::NotFound)));
    d.soft_delete_patient(&b).unwrap();
    assert!(matches!(d.update_patient(&b, &PatientFields { ..PatientFields::new("L", "B", "1975-01-02", None) }), Err(DbError::PatientInTrash)));

    let d1 = doc(&d, &a, "Panoramica");
    let d2 = doc(&d, &a, "Endorale");
    d.soft_delete_document(&d2).unwrap();
    assert_eq!(d.get_document(&d1).unwrap().size_bytes, 1234);
    assert!(d.get_document(&d2).unwrap().deleted_at.is_some());
    assert!(matches!(d.get_document(&new_uuid()), Err(DbError::NotFound)));
    assert_eq!(d.list_documents(&a, None).unwrap().len(), 1);
    assert_eq!(d.list_documents(&a, Some("Endorale")).unwrap().len(), 0);
    assert_eq!(d.list_documents(&a, Some("Panoramica")).unwrap().len(), 1);
    assert_eq!(d.all_documents().unwrap().len(), 2);
    assert!(d.patient_active(&a).unwrap());
    assert!(!d.patient_active(&b).unwrap());
    assert!(matches!(d.patient_active(&new_uuid()), Err(DbError::NotFound)));
    assert!(d.verify_audit_chain(None).unwrap() > 0);
}

#[test]
fn riassegnazione_documento() {
    let d = db();
    let a = patient(&d, "Mario", "Rossi", "1980-05-12");
    let b = patient(&d, "Luca", "Bianchi", "1975-01-02");
    let c = patient(&d, "Anna", "Verdi", "1990-01-01");
    let x = doc(&d, &a, "Panoramica");
    d.reassign_document(&x, &b).unwrap();
    assert_eq!(d.get_document(&x).unwrap().patient_id, b);
    assert!(matches!(d.reassign_document(&x, &b), Err(DbError::InvalidState(_)))); // stesso paziente
    assert!(matches!(d.reassign_document(&x, &new_uuid()), Err(DbError::NotFound)));
    assert!(matches!(d.reassign_document(&new_uuid(), &a), Err(DbError::NotFound)));
    d.soft_delete_patient(&c).unwrap();
    assert!(matches!(d.reassign_document(&x, &c), Err(DbError::PatientInTrash)));
    d.soft_delete_document(&x).unwrap();
    assert!(matches!(d.reassign_document(&x, &a), Err(DbError::InvalidState(_)))); // nel cestino
    let det: String = d.conn
        .query_row("SELECT details FROM audit_log WHERE action='REASSIGN_DOCUMENT'", [], |r| r.get(0)).unwrap();
    assert_eq!(det, format!("from={a};to={b}")); // solo id, nessun dato personale
    assert!(d.verify_audit_chain(None).is_ok());
}

#[test]
fn lettura_paziente_e_contenuto_del_cestino() {
    let d = db();
    let a = d.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", Some(CF))).unwrap();
    d.update_patient(&a, &PatientFields { ..PatientFields::new("Mario", "Rossi", "1980-05-12", Some(CF)) }).unwrap();
    let rec = d.get_patient(&a).unwrap();
    assert_eq!(rec.last_name.as_str(), "Rossi");
    assert_eq!(rec.fiscal_code.as_deref(), Some(CF));
    assert!(rec.deleted_at.is_none());
    assert!(matches!(d.get_patient(&new_uuid()), Err(DbError::NotFound)));

    let b = patient(&d, "Luca", "Bianchi", "1975-01-02");
    let d_b1 = doc(&d, &b, "Panoramica");
    let d_a1 = doc(&d, &a, "Endorale");
    let d_a2 = doc(&d, &a, "Altro");
    d.soft_delete_document(&d_a1).unwrap(); // cestinato da solo
    d.soft_delete_patient(&b).unwrap(); // con il suo documento
    let t = d.list_trash().unwrap();
    assert_eq!(t.patients.len(), 1);
    assert_eq!((t.patients[0].id.as_str(), t.patients[0].documents), (b.as_str(), 1));
    assert_eq!(t.documents.len(), 1); // solo d_a1: d_b1 è cestinato insieme al paziente
    assert_eq!(t.documents[0].doc.id, d_a1);
    assert_eq!((t.documents[0].patient_last_name.as_str(), t.documents[0].patient_first_name.as_str()), ("Rossi", "Mario"));
    assert!(d.get_patient(&b).unwrap().deleted_at.is_some());
    let _ = (d_b1, d_a2);
    assert_eq!(d.list_trash().unwrap().patients[0].documents, 1);
}

// ── purge ──

#[test]
fn purge_elimina_solo_il_cestino_scaduto_ed_e_ripetibile() {
    let d = db();
    // P1: attivo, un documento cestinato da 40 giorni e uno attivo
    let p1 = patient(&d, "Attivo", "Uno", "1980-01-01");
    let p1_old = doc(&d, &p1, "Panoramica");
    let p1_live = doc(&d, &p1, "Endorale");
    d.soft_delete_document(&p1_old).unwrap();
    backdate(&d, "documents", &p1_old, 40);
    // P2: cestinato da 40 giorni con un documento (cestinato con lui)
    let p2 = patient(&d, "Vecchio", "Due", "1980-01-01");
    let p2_doc = doc(&d, &p2, "Consenso");
    d.soft_delete_patient(&p2).unwrap();
    backdate(&d, "patients", &p2, 40);
    backdate(&d, "documents", &p2_doc, 40);
    // P3: nel cestino ma non scelto
    let p3 = patient(&d, "Recente", "Tre", "1980-01-01");
    let p3_doc = doc(&d, &p3, "Altro");
    d.soft_delete_patient(&p3).unwrap();
    backdate(&d, "patients", &p3, 5);
    backdate(&d, "documents", &p3_doc, 5);
    // P4: vecchio, ma la rimozione del file fallisce
    let p4 = patient(&d, "Bloccato", "Quattro", "1980-01-01");
    let p4_doc = doc(&d, &p4, "Altro");
    d.soft_delete_patient(&p4).unwrap();
    backdate(&d, "patients", &p4, 40);
    backdate(&d, "documents", &p4_doc, 40);

    let mut removed: Vec<String> = Vec::new();
    let blocked = format!("{p4_doc}.enc");
    let scope = PurgeScope { documents: vec![p1_old.clone()], patients: vec![p2.clone(), p4.clone()], auto: false };
    let r = d.purge(
        &scope,
        || true,
        |name| {
            if name == blocked { return Err(io::Error::new(io::ErrorKind::PermissionDenied, "occupato")); }
            Ok(true)
        },
        |name, staged, committed| {
            assert!(staged && committed);
            removed.push(name.to_string());
            true
        },
    ).unwrap();
    assert_eq!(r, PurgeReport { documents: 2, patients: 1, failed_files: 1, ..Default::default() });
    removed.sort();
    let mut expected = vec![format!("{p1_old}.enc"), format!("{p2_doc}.enc")];
    expected.sort();
    assert_eq!(removed, expected);

    let count = |sql: &str| -> i64 { d.conn.query_row(sql, [], |r| r.get(0)).unwrap() };
    assert_eq!(count("SELECT count(*) FROM patients"), 3); // p1, p3, p4
    assert_eq!(count("SELECT count(*) FROM documents"), 3); // p1_live, p3_doc, p4_doc
    let _ = p1_live;

    // seconda esecuzione: ora il file di p4 è rimovibile ("non trovato" conta come ok)
    let r2 = d.purge(&scope, || true, |_| Ok(false), |_, staged, _| { assert!(!staged); true }).unwrap();
    assert_eq!(r2, PurgeReport { documents: 1, patients: 1, ..Default::default() });
    assert_eq!(count("SELECT count(*) FROM patients"), 2);
    assert!(d.verify_audit_chain(None).is_ok()); // l'audit resta integro e non viene toccato
    let purges: i64 = count("SELECT count(*) FROM audit_log WHERE action LIKE 'PURGE_%'");
    assert_eq!(purges, 5);
}

// ── audit ──

fn db_with_audit() -> Db {
    let d = db();
    let p = patient(&d, "Mario", "Rossi", "1980-05-12");
    d.log_audit("VIEW_PATIENT", Some(&p), None).unwrap();
    d.log_audit("OPEN_FILE", Some(&new_uuid()), Some("documents=1")).unwrap();
    d.log_audit("EXPORT_ZIP", Some(&p), None).unwrap();
    d
}
fn tamper(d: &Db, sql: &str) {
    d.conn.execute_batch("DROP TRIGGER audit_no_update; DROP TRIGGER audit_no_delete;").unwrap();
    d.conn.execute_batch(sql).unwrap();
}

#[test]
fn audit_catena_valida_e_trigger_append_only() {
    let d = db_with_audit();
    assert_eq!(d.verify_audit_chain(None).unwrap(), 4);
    assert!(d.verify_audit_chain(Some(&d.audit_checkpoint().unwrap())).is_ok());
    assert!(d.conn.execute("UPDATE audit_log SET details='x'", []).is_err());
    assert!(d.conn.execute("DELETE FROM audit_log", []).is_err());
    assert!(d.log_audit("AZIONE_INVENTATA", None, None).is_err());
    assert_eq!(d.verify_audit_chain(None).unwrap(), 4); // l'insert fallito non ha lasciato nulla
    let actor: String = d.conn.query_row("SELECT actor FROM audit_log LIMIT 1", [], |r| r.get(0)).unwrap();
    assert_eq!(actor, "admin");
}

#[test]
fn audit_rileva_modifica_cancellazione_e_buchi() {
    let d = db_with_audit();
    tamper(&d, "UPDATE audit_log SET details='falso' WHERE id=2");
    assert!(matches!(d.verify_audit_chain(None), Err(DbError::AuditTampered { .. })));

    let d = db_with_audit();
    tamper(&d, "DELETE FROM audit_log WHERE id=2");
    assert!(matches!(d.verify_audit_chain(None), Err(DbError::AuditTampered { .. })));

    let d = db_with_audit();
    tamper(&d, "DELETE FROM audit_log WHERE id=1"); // testa del log
    assert!(matches!(d.verify_audit_chain(None), Err(DbError::AuditTampered { .. })));

    // anche ricalcolando row_hash senza la chiave non si riesce a falsificare
    let d = db_with_audit();
    tamper(&d, &format!("UPDATE audit_log SET details='falso', row_hash='{}' WHERE id=3", "b".repeat(64)));
    assert!(matches!(d.verify_audit_chain(None), Err(DbError::AuditTampered { .. })));
}

#[test]
fn audit_troncamento_in_coda_visibile_solo_con_checkpoint_o_alla_scrittura_successiva() {
    let d = db_with_audit();
    let cp = d.audit_checkpoint().unwrap();
    assert_eq!(cp.last_id, 4);
    let line = cp.to_line();
    assert_eq!(AuditCheckpoint::from_line(&line), Some(cp.clone()));

    tamper(&d, "DELETE FROM audit_log WHERE id=4");
    assert_eq!(d.verify_audit_chain(None).unwrap(), 3); // da solo il log sembra valido...
    assert!(matches!(d.verify_audit_chain(Some(&cp)), Err(DbError::AuditTampered { .. }))); // ...col checkpoint no

    // alla scrittura successiva il contatore AUTOINCREMENT crea un buco
    d.conn.execute_batch(
        "CREATE TRIGGER audit_no_update BEFORE UPDATE ON audit_log BEGIN SELECT RAISE(ABORT,'x'); END;").unwrap();
    d.log_audit("VIEW_PATIENT", None, None).unwrap();
    assert!(matches!(d.verify_audit_chain(None), Err(DbError::AuditTampered { .. })));
}

#[test]
fn audit_checkpoint_e_chiave_errata_non_validano() {
    let d = db_with_audit();
    let mut cp = d.audit_checkpoint().unwrap();
    cp.mac = "0".repeat(64);
    assert!(matches!(d.verify_audit_chain(Some(&cp)), Err(DbError::AuditTampered { .. })));
    assert!(verify_chain(&d.conn, &[9u8; 32], None, &|| true).is_err()); // chiave audit diversa
    assert!(AuditCheckpoint::from_line("non un checkpoint").is_none());
}

#[test]
fn audit_su_log_vuoto_e_actor_personalizzato() {
    let mut d = db();
    assert_eq!(d.verify_audit_chain(None).unwrap(), 0);
    let cp = d.audit_checkpoint().unwrap();
    assert_eq!(cp.last_id, 0);
    assert!(d.verify_audit_chain(Some(&cp)).is_ok());
    d.set_actor("segreteria");
    d.log_audit("VIEW_PATIENT", None, None).unwrap();
    let actor: String = d.conn.query_row("SELECT actor FROM audit_log", [], |r| r.get(0)).unwrap();
    assert_eq!(actor, "segreteria");
}

#[test]
fn audit_rifiuta_dati_personali_in_details_e_target() {
    let d = db();
    let id = new_uuid();
    for bad in ["Mario Rossi", "cf=RSSMRA80E12A944X", "file=C:\\pazienti\\rx.jpg", "nome=mario", "documents=", "=3", "a=1;;b=2"] {
        assert!(matches!(d.log_audit("VIEW_PATIENT", Some(&id), Some(bad)), Err(DbError::InvalidInput(_))), "{bad}");
    }
    for bad in ["Mario Rossi", "RSSMRA80E12A944X", ""] {
        assert!(matches!(d.log_audit("VIEW_PATIENT", Some(bad), None), Err(DbError::InvalidInput(_))), "{bad}");
    }
    d.log_audit("REASSIGN_DOCUMENT", Some(&id), Some(&format!("from={};to={}", new_uuid(), new_uuid()))).unwrap();
    d.log_audit("EXPORT_AUDIT", None, Some("rows=12;from=2026-01-01;to=2026-12-31")).unwrap();
    d.log_audit("CHANGE_PASSWORD", None, None).unwrap();
    assert_eq!(d.verify_audit_chain(None).unwrap(), 3);
}

#[test]
fn audit_tampered_indica_la_riga() {
    let row = |r: Result<u64>| match r {
        Err(DbError::AuditTampered { row_id, .. }) => row_id,
        other => panic!("atteso AuditTampered, ottenuto {other:?}"),
    };
    let d = db_with_audit();
    tamper(&d, "UPDATE audit_log SET details='falso' WHERE id=2");
    assert_eq!(row(d.verify_audit_chain(None)), Some(2));

    let d = db_with_audit();
    tamper(&d, "DELETE FROM audit_log WHERE id=2");
    assert_eq!(row(d.verify_audit_chain(None)), Some(3)); // il buco si vede sulla riga successiva

    let d = db_with_audit();
    let cp = d.audit_checkpoint().unwrap();
    tamper(&d, "DELETE FROM audit_log WHERE id=4");
    assert_eq!(row(d.verify_audit_chain(Some(&cp))), Some(4));

    let d = db_with_audit();
    let mut cp = d.audit_checkpoint().unwrap();
    cp.mac = "0".repeat(64);
    assert_eq!(row(d.verify_audit_chain(Some(&cp))), None);
}

#[test]
fn audit_entries_filtra_per_data_e_actor_ha_default() {
    let d = db_with_audit();
    // il filtro usa la data locale (quella dello studio), non UTC: dopo mezzanotte sono diverse
    let today: String = d.conn.query_row("SELECT strftime('%Y-%m-%d','now','localtime')", [], |r| r.get(0)).unwrap();
    assert_eq!(d.audit_entries(None, None).unwrap().len(), 4);
    assert_eq!(d.audit_entries(Some(&today), Some(&today)).unwrap().len(), 4);
    assert_eq!(d.audit_entries(Some("2100-01-01"), None).unwrap().len(), 0);
    assert_eq!(d.audit_entries(None, Some("2000-01-01")).unwrap().len(), 0);
    let e = &d.audit_entries(None, None).unwrap()[0];
    assert_eq!((e.id, e.action.as_str(), e.prev_hash.as_str()), (1, "CREATE_PATIENT", GENESIS_HASH));
    for bad in ["2026-02-30", "26-01-01", "oggi"] {
        assert!(matches!(d.audit_entries(Some(bad), None), Err(DbError::InvalidInput(_))), "{bad}");
    }
    let dflt: Option<String> = d
        .conn
        .query_row("SELECT dflt_value FROM pragma_table_info('audit_log') WHERE name = 'actor'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(dflt.as_deref(), Some("'admin'"));
}

#[test]
fn audit_entries_filtra_per_giorno_locale() {
    let d = db();
    let h = "0".repeat(64);
    // istanti attorno alla mezzanotte UTC del 27 e alla fine del giorno
    let stamps = [
        "2026-11-26T21:30:00.000Z",
        "2026-11-26T23:30:00.000Z",
        "2026-11-27T00:00:00.000Z",
        "2026-11-27T12:00:00.000Z",
        "2026-11-27T22:30:00.000Z",
        "2026-11-27T23:59:59.999Z",
        "2026-11-28T00:30:00.000Z",
    ];
    for (i, ts) in stamps.iter().enumerate() {
        d.conn
            .execute(
                "INSERT INTO audit_log (id, timestamp, action, prev_hash, row_hash) VALUES (?1, ?2, 'VIEW_PATIENT', ?3, ?3)",
                params![i as i64 + 1, ts, h],
            )
            .unwrap();
    }
    // giorno locale di ogni riga, calcolato indipendentemente in Rust a partire dallo
    // scarto che SQLite applica: il test vale con qualunque fuso del computer
    let local_day = |ts: &str| -> String {
        d.conn.query_row("SELECT date(?1, 'localtime')", params![ts], |r| r.get(0)).unwrap()
    };
    let expect = |from: Option<&str>, to: Option<&str>| -> Vec<i64> {
        stamps
            .iter()
            .enumerate()
            .filter(|(_, ts)| {
                let day = local_day(ts);
                from.is_none_or(|f| day.as_str() >= f) && to.is_none_or(|t| day.as_str() <= t)
            })
            .map(|(i, _)| i as i64 + 1)
            .collect()
    };
    let ids = |from: Option<&str>, to: Option<&str>| -> Vec<i64> {
        d.audit_entries(from, to).unwrap().iter().map(|e| e.id).collect()
    };
    for (f, t) in [
        (Some("2026-11-27"), Some("2026-11-27")),
        (None, Some("2026-11-27")),
        (Some("2026-11-27"), None),
        (Some("2026-11-26"), Some("2026-11-26")),
        (Some("2026-11-28"), Some("2026-11-28")),
    ] {
        assert_eq!(ids(f, t), expect(f, t), "{f:?}..{t:?}");
    }
    // ogni giorno locale è coperto per intero: i tre giorni insieme danno tutte le righe
    let total: usize = ["2026-11-26", "2026-11-27", "2026-11-28"].iter().map(|g| ids(Some(g), Some(g)).len()).sum();
    assert_eq!(total, stamps.len());

    // con un fuso noto: a Roma (UTC+1 d'inverno) le 23:30Z del 26 sono le 00:30 del 27
    let off: String = d.conn.query_row("SELECT strftime('%H', '2026-11-27T12:00:00Z', 'localtime')", [], |r| r.get(0)).unwrap();
    if off == "13" {
        assert_eq!(ids(Some("2026-11-27"), Some("2026-11-27")), vec![2, 3, 4, 5]);
        assert_eq!(d.audit_entries(None, None).unwrap()[1].timestamp_local, "2026-11-27 00:30:00");
    }
}

#[test]
fn cambio_categoria_con_audit_e_limiti() {
    let d = db();
    let p = patient(&d, "Mario", "Rossi", "1980-05-12");
    let id = doc(&d, &p, "Panoramica");
    d.update_document_category(&id, "Consenso").unwrap();
    assert_eq!(d.get_document(&id).unwrap().category_tag, "Consenso");
    let details: String = d
        .conn
        .query_row("SELECT details FROM audit_log WHERE action = 'UPDATE_DOCUMENT' AND target_id = ?1", params![id], |r| r.get(0))
        .unwrap();
    assert_eq!(details, "from=0;to=3"); // Panoramica → Consenso
    // stessa categoria: nessuna nuova riga di audit
    d.update_document_category(&id, "Consenso").unwrap();
    let n: i64 = d.conn.query_row("SELECT count(*) FROM audit_log WHERE action = 'UPDATE_DOCUMENT'", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1);
    assert!(matches!(d.update_document_category(&id, "Radiografia"), Err(DbError::InvalidInput(_))));
    assert!(matches!(d.update_document_category(&new_uuid(), "Altro"), Err(DbError::NotFound)));
    d.soft_delete_document(&id).unwrap();
    assert!(matches!(d.update_document_category(&id, "Altro"), Err(DbError::InvalidState(_))));
    assert!(d.verify_audit_chain(None).is_ok());
}

#[test]
fn ripristino_senza_codice_fiscale_quando_e_stato_riassegnato() {
    let d = db();
    let old = d.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", Some(CF))).unwrap();
    d.soft_delete_patient(&old).unwrap();
    let new = d.create_patient(&PatientFields::new("Mario", "Rossi", "1980-05-12", Some(CF))).unwrap(); // CF ora qui
    assert!(matches!(d.restore_patient(&old), Err(DbError::DuplicateFiscalCode { existing_id }) if existing_id == new));
    d.restore_patient_without_fiscal_code(&old).unwrap();
    let p = d.get_patient(&old).unwrap();
    assert!(p.deleted_at.is_none() && p.fiscal_code.is_none());
    assert_eq!(d.get_patient(&new).unwrap().fiscal_code.as_deref(), Some(CF));
    let details: String = d
        .conn
        .query_row("SELECT details FROM audit_log WHERE action = 'RESTORE_PATIENT' AND target_id = ?1", params![old], |r| r.get(0))
        .unwrap();
    assert_eq!(details, "documents=0;fiscal_code_cleared=1");
    // senza conflitto l'opzione non tocca nulla se il codice non c'è
    assert!(matches!(d.restore_patient_without_fiscal_code(&old), Err(DbError::InvalidState(_))));
    assert!(d.verify_audit_chain(None).is_ok());
}

#[test]
fn purge_non_elimina_un_documento_ripristinato_nel_frattempo() {
    let d = db();
    let p = patient(&d, "Mario", "Rossi", "1980-05-12");
    let id = doc(&d, &p, "Panoramica");
    d.soft_delete_document(&id).unwrap();
    backdate(&d, "documents", &id, 40);
    // il purge ha già letto l'elenco; mentre sposta il file, l'utente ripristina il documento
    let mut finished = Vec::new();
    let r = d
        .purge(
            &PurgeScope { documents: vec![id.clone()], ..Default::default() },
            || true,
            |_| {
                d.restore_document(&id).unwrap();
                Ok(true)
            },
            |name, staged, committed| {
                finished.push((name.to_string(), staged, committed));
                true
            },
        )
        .unwrap();
    assert_eq!(r, PurgeReport { skipped: 1, ..Default::default() });
    // il file torna al suo posto, la riga resta attiva, nessun PURGE_FILE nell'audit
    assert_eq!(finished, vec![(format!("{id}.enc"), true, false)]);
    assert!(d.get_document(&id).unwrap().deleted_at.is_none());
    let purges: i64 = d.conn.query_row("SELECT count(*) FROM audit_log WHERE action = 'PURGE_FILE'", [], |r| r.get(0)).unwrap();
    assert_eq!(purges, 0);
    assert!(d.verify_audit_chain(None).is_ok());
}

#[test]
fn purge_non_elimina_un_paziente_ripristinato_nel_frattempo_e_si_ferma_al_blocco() {
    let d = db();
    let p = patient(&d, "Anna", "Bianchi", "1990-01-01");
    d.soft_delete_patient(&p).unwrap();
    backdate(&d, "patients", &p, 40);
    // `proceed` viene chiamato subito prima del paziente: è il momento del ripristino
    let r = d
        .purge(
            &PurgeScope { patients: vec![p.clone()], ..Default::default() },
            || {
                let _ = d.restore_patient(&p);
                true
            },
            |_| Ok(true),
            |_, _, _| true,
        )
        .unwrap();
    assert_eq!(r, PurgeReport { skipped: 1, ..Default::default() });
    assert!(d.get_patient(&p).unwrap().deleted_at.is_none());

    // archivio bloccato: niente viene toccato
    let q = patient(&d, "Luca", "Verdi", "1970-01-01");
    let qd = doc(&d, &q, "Altro");
    d.soft_delete_patient(&q).unwrap();
    backdate(&d, "patients", &q, 40);
    backdate(&d, "documents", &qd, 40);
    let r = d.purge(&PurgeScope { patients: vec![q.clone()], ..Default::default() }, || false, |_| panic!("non deve spostare file"), |_, _, _| true).unwrap();
    assert!(r.interrupted && r.documents == 0 && r.patients == 0);
    assert!(d.get_patient(&q).is_ok() && d.get_document(&qd).is_ok());
}



// ── recapiti (V3) ──

#[test]
fn recapiti_validati_e_salvati() {
    let d = db();
    let id = d
        .create_patient(&PatientFields { phone: Some(" +39 333  123 4567 "), email: Some("mario.rossi@example.it"), address: None, ..PatientFields::new("Mario", "Rossi", "1980-05-12", None) })
        .unwrap();
    let p = d.get_patient(&id).unwrap();
    assert_eq!((p.phone.as_deref(), p.email.as_deref()), (Some("+39 333 123 4567"), Some("mario.rossi@example.it")));

    // update_patient riscrive i recapiti passati
    let keep = p.phone.clone();
    d.update_patient(&id, &PatientFields { phone: keep.as_deref(), ..PatientFields::new("Mario", "Rossi", "1980-05-12", None) }).unwrap();
    let p = d.get_patient(&id).unwrap();
    assert_eq!((p.phone.as_deref(), p.email.as_deref()), (Some("+39 333 123 4567"), None));
    // vuoti = cancellati
    d.update_patient(&id, &PatientFields { phone: Some("  "), email: None, address: None, ..PatientFields::new("Mario", "Rossi", "1980-05-12", None) }).unwrap();
    let p = d.get_patient(&id).unwrap();
    assert_eq!((p.phone, p.email), (None, None));

    for bad in ["12345", "333-abc-4567", "+39 333 + 1234567", "1234567890123456"] {
        assert!(matches!(patients::normalize_contacts(Some(bad), None), Err(DbError::InvalidInput(_))), "{bad}");
    }
    for bad in ["mario", "mario@", "@example.it", "mario@example", "ma rio@example.it", "a@b@c.it", "mario@.it"] {
        assert!(matches!(patients::normalize_contacts(None, Some(bad)), Err(DbError::InvalidInput(_))), "{bad}");
    }
    for ok in ["333 1234567", "(06) 1234-5678", "+41 79 123 45 67", "06/12345678"] {
        assert!(patients::normalize_contacts(Some(ok), None).is_ok(), "{ok}");
    }
    // i vincoli del database tengono anche aggirando la validazione
    assert!(d.conn.execute("UPDATE patients SET email = 'senza-chiocciola' WHERE id = ?1", params![id]).is_err());
    assert!(d.conn.execute("UPDATE patients SET phone = '12' WHERE id = ?1", params![id]).is_err());
    // l'audit registra un solo evento per creazione
    let n: i64 = d
        .conn
        .query_row("SELECT count(*) FROM audit_log WHERE action = 'CREATE_PATIENT' AND target_id = ?1", params![id], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 1);
}


// ── V5: indirizzo e categorie nuove ──

#[test]
fn indirizzo_e_categorie_nuove() {
    let d = db();
    let id = d
        .create_patient(&PatientFields { phone: None, email: None, address: Some("  Via Roma 12,\n 00100   Roma "), ..PatientFields::new("Mario", "Rossi", "1980-05-12", None) })
        .unwrap();
    assert_eq!(d.get_patient(&id).unwrap().address.as_deref(), Some("Via Roma 12, 00100 Roma"));
    d.update_patient(&id, &PatientFields { ..PatientFields::new("Mario", "Rossi", "1980-05-12", None) }).unwrap();
    assert_eq!(d.get_patient(&id).unwrap().address, None, "indirizzo non passato = cancellato");
    assert!(matches!(patients::normalize_address(Some("ab")), Err(DbError::InvalidInput(_))));
    assert!(matches!(patients::normalize_address(Some(&"x".repeat(301))), Err(DbError::InvalidInput(_))));
    assert_eq!(patients::normalize_address(Some("   ")).unwrap(), None);

    for tag in ["Foto", "Documenti cartacei"] {
        let doc_id = doc(&d, &id, tag);
        assert_eq!(d.get_document(&doc_id).unwrap().category_tag, tag);
    }
    // cambio di categoria: nel registro la posizione, con le vecchie invariate
    let doc_id = doc(&d, &id, "Altro");
    d.update_document_category(&doc_id, "Foto").unwrap();
    let details: String = d
        .conn
        .query_row("SELECT details FROM audit_log WHERE action = 'UPDATE_DOCUMENT' ORDER BY id DESC LIMIT 1", [], |r| r.get(0))
        .unwrap();
    assert_eq!(details, "from=5;to=6");
}


/// Misura (non un controllo): `cargo test --lib misura_registro_grande -- --ignored --nocapture`.
#[test]
#[ignore]
fn misura_registro_grande() {
    use std::time::Instant;
    let d = db();
    let ids: Vec<String> = (0..2000).map(|i| patient(&d, "Mario", &format!("Rossi{i}"), "1980-05-12")).collect();
    let t = Instant::now();
    for n in 0..300_000 {
        d.log_audit("VIEW_PATIENT", Some(&ids[n % ids.len()]), None).unwrap();
    }
    eprintln!("scrittura di 300.000 righe: {:?}", t.elapsed());
    let cp = d.audit_checkpoint().unwrap();
    for _ in 0..50 {
        d.log_audit("OPEN_FILE", Some(&ids[0]), None).unwrap();
    }
    let t = Instant::now();
    let n = d.verify_audit_chain(None).unwrap();
    eprintln!("controllo completo ({n} righe): {:?}", t.elapsed());
    let t = Instant::now();
    d.verify_audit_since_checkpoint(&cp).unwrap();
    eprintln!("controllo rapido (50 righe nuove): {:?}", t.elapsed());
    let t = Instant::now();
    d.conn.query_row(
        "SELECT count(*) FROM (SELECT target_id, max(timestamp) FROM audit_log WHERE action = 'VIEW_PATIENT' GROUP BY target_id)",
        [], |r| r.get::<_, i64>(0)).unwrap();
    eprintln!("elenco con il vecchio metodo (raggruppamento sul registro): {:?}", t.elapsed());
    let t = Instant::now();
    d.list_patients(PatientSort::LastOpened, 50, 0).unwrap();
    eprintln!("elenco con la tabella patient_opened: {:?}", t.elapsed());
}


// ── allineamento con il frontend ──

/// Elenco di stringhe tra `[` e `]` subito dopo `marker` in un sorgente TypeScript.
fn ts_string_list(src: &str, marker: &str) -> Vec<String> {
    let start = src.find(marker).unwrap_or_else(|| panic!("{marker} non trovato")) + marker.len();
    let body = &src[start..];
    let body = &body[body.find('[').unwrap() + 1..];
    let body = &body[..body.find(']').unwrap()];
    body.split(',').map(|s| s.trim().trim_matches('"').to_string()).filter(|s| !s.is_empty()).collect()
}

#[test]
fn categorie_uguali_a_quelle_del_frontend_e_codici_stabili() {
    let ts = include_str!("../../../src/api/types.ts");
    assert_eq!(ts_string_list(ts, "export const CATEGORY_TAGS"), CATEGORY_TAGS.to_vec(), "stesso elenco e stesso ordine");
    // i codici del registro: fissi, uno per categoria
    let codes: Vec<u8> = CATEGORY_TAGS.iter().map(|t| category_code(t).expect(t)).collect();
    let mut sorted = codes.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), CATEGORY_TAGS.len(), "codici ripetuti");
    for (tag, code) in [("Panoramica", 0), ("Endorale", 1), ("Scan 3D", 2), ("Consenso", 3), ("Preventivo", 4), ("Altro", 5), ("Foto", 6), ("Documenti cartacei", 7), ("Certificato", 8), ("Referto", 9)] {
        assert_eq!(category_code(tag), Some(code), "il codice di {tag} è già nel registro: non si cambia");
    }
    assert_eq!(category_code("Inventata"), None);
}

#[test]
fn simulazione_del_frontend_alla_versione_dello_schema() {
    let mock = include_str!("../../../src/api/mock.ts");
    assert!(
        mock.contains(&format!("schemaVersion: {},", MIGRATIONS.len())),
        "aggiorna schemaVersion in src/api/mock.ts a {}",
        MIGRATIONS.len()
    );
}


// ── V7: anamnesi, visite, documenti collegati, richiami ──

fn visit<'a>(date: &'a str, reason: &'a str, body: &'a str) -> NoteFields<'a> {
    NoteFields { visit_date: date, reason, body, ..Default::default() }
}

/// `n` giorni da oggi (ora locale), `YYYY-MM-DD`.
fn day(d: &Db, n: i64) -> String {
    d.conn.query_row("SELECT date('now','localtime', ?1)", params![format!("{n:+} days")], |r| r.get(0)).unwrap()
}

fn audit_details(d: &Db, target: &str) -> Vec<String> {
    let mut st = d.conn.prepare("SELECT coalesce(details,'') FROM audit_log WHERE target_id = ?1 ORDER BY id").unwrap();
    st.query_map(params![target], |r| r.get(0)).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap()
}

#[test]
fn anamnesi_salvata_senza_testo_nel_registro() {
    let d = db();
    let p = patient(&d, "Mario", "Rossi", "1980-05-12");
    assert_eq!(d.get_anamnesis(&p).unwrap(), Anamnesis::default(), "mai compilata: vuota");
    let f = AnamnesisFields { allergies: "  Penicillina  ", conditions: "Diabete tipo 2", medications: "", clinical_notes: "Protesi mobile" };
    let a = d.save_anamnesis(&p, &f).unwrap();
    assert_eq!((a.allergies.as_str(), a.conditions.as_str(), a.clinical_notes.as_str()), ("Penicillina", "Diabete tipo 2", "Protesi mobile"));
    assert!(a.updated_at.is_some());
    // uguale: niente da scrivere, niente nel registro
    let before = audit_details(&d, &p).len();
    assert_eq!(d.save_anamnesis(&p, &f).unwrap(), a);
    assert_eq!(audit_details(&d, &p).len(), before);
    d.save_anamnesis(&p, &AnamnesisFields { allergies: "", ..f }).unwrap();
    let log = audit_details(&d, &p);
    assert_eq!(log.iter().filter(|x| *x == "anamnesis=1").count(), 2);
    assert!(!log.iter().any(|x| x.contains("Penicillina")));

    assert!(matches!(d.save_anamnesis(&p, &AnamnesisFields { allergies: &"x".repeat(2001), ..f }), Err(DbError::InvalidInput(_))));
    assert!(matches!(d.save_anamnesis(&new_uuid(), &f), Err(DbError::NotFound)));
    d.soft_delete_patient(&p).unwrap();
    assert!(matches!(d.save_anamnesis(&p, &f), Err(DbError::PatientInTrash)));
    assert_eq!(d.get_anamnesis(&p).unwrap().conditions, "Diabete tipo 2", "leggibile anche dal cestino");
    // eliminata definitivamente insieme al paziente
    d.purge(&PurgeScope { patients: vec![p.clone()], ..Default::default() }, || true, |_| Ok(true), |_, _, _| true).unwrap();
    let left: i64 = d.conn.query_row("SELECT count(*) FROM patient_anamnesis", [], |r| r.get(0)).unwrap();
    assert_eq!(left, 0);
    assert!(d.verify_audit_chain(None).is_ok());
}

#[test]
fn visite_con_data_motivo_richiamo_e_controlli() {
    let d = db();
    let p = patient(&d, "Mario", "Rossi", "1980-05-12");
    let n = d.add_note(&p, &NoteFields { next_visit_date: Some("2026-07-01"), ..visit("2026-01-10", " Igiene ", "") }).unwrap();
    assert_eq!((n.visit_date.as_str(), n.reason.as_str(), n.body.as_str()), ("2026-01-10", "Igiene", ""));
    assert_eq!(n.next_visit_date.as_deref(), Some("2026-07-01"));
    d.add_note(&p, &visit("2025-03-02", "", "Prima visita")).unwrap();
    d.add_note(&p, &visit("2026-02-20", "Controllo", "")).unwrap();
    let dates: Vec<String> = d.list_notes(&p).unwrap().into_iter().map(|n| n.visit_date).collect();
    assert_eq!(dates, vec!["2026-02-20", "2026-01-10", "2025-03-02"], "dalla visita più recente");

    for bad in [
        visit("2026-02-30", "x", ""),
        visit("1899-12-31", "x", ""),
        visit("ieri", "x", ""),
        visit("2026-01-10", "  ", "  "),
        NoteFields { next_visit_date: Some("2026-01-10"), ..visit("2026-01-10", "x", "") },
        NoteFields { next_visit_date: Some("2025-12-31"), ..visit("2026-01-10", "x", "") },
        visit("2026-01-10", &"x".repeat(201), ""),
    ] {
        assert!(matches!(d.add_note(&p, &bad), Err(DbError::InvalidInput(_))), "{bad:?}");
    }
    let tomorrow2 = day(&d, 2);
    assert!(matches!(d.add_note(&p, &visit(&tomorrow2, "x", "")), Err(DbError::InvalidInput(_))), "visita nel futuro");
    // il richiamo si toglie lasciando il campo vuoto
    let n2 = d.update_note(&n.id, &NoteFields { next_visit_date: Some("  "), ..visit("2026-01-10", "Igiene", "") }).unwrap();
    assert_eq!(n2.next_visit_date, None);
    assert!(d.verify_audit_chain(None).is_ok());
}

#[test]
fn documenti_collegati_alle_visite() {
    let d = db();
    let p = patient(&d, "Mario", "Rossi", "1980-05-12");
    let q = patient(&d, "Anna", "Bianchi", "1975-01-02");
    let (rx, consent) = (doc(&d, &p, "Panoramica"), doc(&d, &p, "Consenso"));
    let other = doc(&d, &q, "Altro");
    let ids = vec![rx.clone(), consent.clone(), rx.clone()];
    let n = d.add_note(&p, &NoteFields { document_ids: &ids, ..visit("2026-01-10", "Estrazione", "") }).unwrap();
    let mut got = n.document_ids.clone();
    got.sort();
    let mut want = vec![rx.clone(), consent.clone()];
    want.sort();
    assert_eq!(got, want, "doppioni ignorati");
    // solo documenti attivi dello stesso paziente
    let foreign = vec![other.clone()];
    assert!(matches!(d.update_note(&n.id, &NoteFields { document_ids: &foreign, ..visit("2026-01-10", "x", "") }), Err(DbError::InvalidInput(_))));
    assert_eq!(d.list_notes(&p).unwrap()[0].document_ids.len(), 2, "l'errore non ha toccato nulla");

    // nel cestino il collegamento non si vede e una modifica non lo perde; torna col documento
    d.soft_delete_document(&rx).unwrap();
    assert_eq!(d.list_notes(&p).unwrap()[0].document_ids, vec![consent.clone()]);
    let only_consent = vec![consent.clone()];
    d.update_note(&n.id, &NoteFields { document_ids: &only_consent, ..visit("2026-01-10", "Estrazione", "") }).unwrap();
    d.restore_document(&rx).unwrap();
    assert_eq!(d.list_notes(&p).unwrap()[0].document_ids.len(), 2);

    // spostato a un altro paziente: il collegamento sparisce
    d.reassign_document(&consent, &q).unwrap();
    assert_eq!(d.list_notes(&p).unwrap()[0].document_ids, vec![rx.clone()]);
    // eliminato definitivamente: idem; eliminata la visita: i collegamenti con lei
    d.soft_delete_document(&rx).unwrap();
    d.purge(&PurgeScope { documents: vec![rx.clone()], ..Default::default() }, || true, |_| Ok(true), |_, _, _| true).unwrap();
    let links = |d: &Db| -> i64 { d.conn.query_row("SELECT count(*) FROM note_documents", [], |r| r.get(0)).unwrap() };
    assert_eq!(links(&d), 0);
    let ids = vec![doc(&d, &p, "Foto")];
    let n2 = d.add_note(&p, &NoteFields { document_ids: &ids, ..visit("2026-01-11", "Foto", "") }).unwrap();
    assert_eq!(links(&d), 1);
    d.delete_note(&n2.id).unwrap();
    assert_eq!(links(&d), 0);
    assert!(d.verify_audit_chain(None).is_ok());
}

#[test]
fn richiami_in_scadenza() {
    let d = db();
    let names = |d: &Db| d.list_recalls().unwrap().into_iter().map(|r| r.last_name).collect::<Vec<_>>();
    let with_recall = |d: &Db, p: &str, visit_ago: i64, next_in: i64, reason: &str| {
        let (v, n) = (day(d, -visit_ago), day(d, next_in));
        d.add_note(p, &NoteFields { next_visit_date: Some(&n), ..visit(&v, reason, "") }).unwrap()
    };
    let a = patient(&d, "A", "Scaduto", "1980-01-01");
    with_recall(&d, &a, 200, -10, "Igiene");
    let b = patient(&d, "B", "Prossimo", "1980-01-01");
    with_recall(&d, &b, 150, 20, "Controllo");
    let c = patient(&d, "C", "Lontano", "1980-01-01");
    with_recall(&d, &c, 10, 120, "Controllo");
    let e = patient(&d, "E", "Vecchissimo", "1980-01-01");
    with_recall(&d, &e, 400, -200, "Igiene");
    assert_eq!(names(&d), vec!["Scaduto", "Prossimo"], "dal più vicino, solo nella finestra");
    let r = &d.list_recalls().unwrap()[0];
    assert_eq!((r.reason.as_str(), r.next_visit_date.clone()), ("Igiene", day(&d, -10)));

    // tornato per il controllo: il richiamo non c'è più
    d.add_note(&a, &visit(&day(&d, 0), "Igiene", "")).unwrap();
    // una telefonata mesi prima del richiamo non lo cancella
    d.add_note(&b, &visit(&day(&d, -100), "", "Telefonata: conferma")).unwrap();
    assert_eq!(names(&d), vec!["Prossimo"]);
    // una visita successiva con un richiamo nuovo lo sostituisce
    with_recall(&d, &b, 50, 25, "Controllo");
    let r = d.list_recalls().unwrap();
    assert_eq!((r.len(), r[0].next_visit_date.clone()), (1, day(&d, 25)));
    // pazienti nel cestino esclusi
    d.soft_delete_patient(&b).unwrap();
    assert!(d.list_recalls().unwrap().is_empty());
}

// ── Statistiche ──

use super::stats::STATS_MONTHS;

/// Un giorno a metà del mese di `k` mesi fa (ora locale), `YYYY-MM-DD`: lontano dai bordi,
/// così il fuso orario non lo sposta in un altro mese.
fn mid_month(d: &Db, k: u32) -> String {
    d.conn
        .query_row("SELECT date('now','localtime','start of month', ?1, '+14 days')", params![format!("-{k} months")], |r| r.get(0))
        .unwrap()
}

fn counts(series: &[MonthCount]) -> Vec<u32> {
    series.iter().map(|m| m.count).collect()
}

#[test]
fn statistiche_archivio_vuoto_dodici_mesi_a_zero() {
    let d = db();
    let s = d.stats().unwrap();
    assert_eq!((s.active_patients, s.trashed_patients, s.active_documents, s.trashed_documents), (0, 0, 0, 0));
    assert_eq!((s.archive_bytes, s.trash_bytes, s.pending_recalls), (0, 0, 0));
    for series in [&s.new_patients_by_month, &s.visits_by_month] {
        assert_eq!(series.len(), STATS_MONTHS as usize);
        assert!(series.iter().all(|m| m.count == 0));
        // in ordine, consecutivi, l'ultimo è il mese in corso
        let months: Vec<_> = series.iter().map(|m| m.month.clone()).collect();
        let mut sorted = months.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(months, sorted);
        assert_eq!(months.last().unwrap(), &day(&d, 0)[..7]);
        assert_eq!(months[0], mid_month(&d, STATS_MONTHS - 1)[..7]);
    }
}

#[test]
fn statistiche_totali_spazio_mesi_e_cestino() {
    let d = db();
    let set_created = |id: &str, k: u32| {
        let date = mid_month(&d, k);
        d.conn.execute("UPDATE patients SET created_at = ?1 || 'T12:00:00.000Z' WHERE id = ?2", params![date, id]).unwrap();
    };
    let a = patient(&d, "Anna", "Attiva", "1980-01-01");
    let b = patient(&d, "Bruno", "Vecchio", "1970-01-01");
    set_created(&b, 2);
    let old = patient(&d, "Carlo", "Antico", "1960-01-01");
    set_created(&old, STATS_MONTHS); // prima della finestra
    let t = patient(&d, "Teresa", "Cestinata", "1990-01-01");

    doc(&d, &a, "Foto");
    doc(&d, &a, "Panoramica");
    let trashed_doc = doc(&d, &b, "Foto");
    d.soft_delete_document(&trashed_doc).unwrap();
    doc(&d, &t, "Foto"); // va nel cestino con la scheda

    // visite: ogni annotazione del diario, anche senza motivo, di pazienti fuori dal cestino
    let this_month = day(&d, 0);
    d.add_note(&a, &visit(&this_month, "Igiene", "")).unwrap();
    d.add_note(&a, &visit(&this_month, "   ", "Telefonata: sposta l'appuntamento")).unwrap();
    d.add_note(&b, &visit(&mid_month(&d, 3), "Controllo", "")).unwrap();
    d.add_note(&b, &visit(&mid_month(&d, 3), "Otturazione", "")).unwrap();
    d.add_note(&b, &visit(&mid_month(&d, STATS_MONTHS + 1), "Estrazione", "")).unwrap(); // fuori finestra
    d.add_note(&t, &visit(&this_month, "Igiene", "")).unwrap();
    d.soft_delete_patient(&t).unwrap();

    let audit_before: i64 = d.conn.query_row("SELECT COUNT(*) FROM audit_log", [], |r| r.get(0)).unwrap();
    let s = d.stats().unwrap();
    let audit_after: i64 = d.conn.query_row("SELECT COUNT(*) FROM audit_log", [], |r| r.get(0)).unwrap();
    assert_eq!(audit_before, audit_after, "le statistiche non scrivono nel registro degli accessi");

    assert_eq!((s.active_patients, s.trashed_patients), (3, 1));
    assert_eq!((s.active_documents, s.trashed_documents), (2, 2));
    assert_eq!((s.archive_bytes, s.trash_bytes), (2 * 1234, 2 * 1234));

    let n = STATS_MONTHS as usize;
    let mut patients = vec![0; n];
    patients[n - 1] = 1; // Anna (Teresa è nel cestino, Carlo fuori finestra)
    patients[n - 3] = 1; // Bruno, due mesi fa
    assert_eq!(counts(&s.new_patients_by_month), patients);
    let mut visits = vec![0; n];
    visits[n - 1] = 2; // l'igiene di Anna e l'annotazione senza motivo; non la visita di Teresa
    visits[n - 4] = 2;
    assert_eq!(counts(&s.visits_by_month), visits);
}

#[test]
fn statistiche_richiami_come_list_recalls() {
    let d = db();
    let same = |d: &Db| assert_eq!(d.stats().unwrap().pending_recalls as usize, d.list_recalls().unwrap().len());
    let with_recall = |d: &Db, p: &str, visit_ago: i64, next_in: i64| {
        let (v, n) = (day(d, -visit_ago), day(d, next_in));
        d.add_note(p, &NoteFields { next_visit_date: Some(&n), ..visit(&v, "Controllo", "") }).unwrap();
    };
    let a = patient(&d, "A", "Scaduto", "1980-01-01");
    with_recall(&d, &a, 200, -10);
    let b = patient(&d, "B", "Prossimo", "1980-01-01");
    with_recall(&d, &b, 150, 20);
    let c = patient(&d, "C", "Lontano", "1980-01-01");
    with_recall(&d, &c, 10, 120);
    assert_eq!(d.stats().unwrap().pending_recalls, 2);
    same(&d);
    // tornato: il richiamo non conta più
    d.add_note(&a, &visit(&day(&d, 0), "Igiene", "")).unwrap();
    assert_eq!(d.stats().unwrap().pending_recalls, 1);
    same(&d);
    // un richiamo nuovo sostituisce il vecchio, non si somma
    with_recall(&d, &b, 50, 25);
    assert_eq!(d.stats().unwrap().pending_recalls, 1);
    same(&d);
    d.soft_delete_patient(&b).unwrap();
    assert_eq!(d.stats().unwrap().pending_recalls, 0);
    same(&d);
}

#[test]
fn aggiornamento_da_v6_anamnesi_visite_e_categorie() {
    let dir = tmpdir();
    let path = dir.join("v6.db");
    let k = keys();
    let (pid, empty, note_id, created) = {
        let mut conn = Connection::open(&path).unwrap();
        apply_key(&conn, &k).unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        migrate_to(&mut conn, 6).unwrap();
        let d = Db { conn, audit_key: Zeroizing::new(*k.audit_key()), actor: "admin".into(), audit_mark: None };
        let (pid, empty) = (new_uuid(), new_uuid());
        d.conn
            .execute(
                "INSERT INTO patients (id, first_name, last_name, birth_date, notes) VALUES (?1, 'Mario', 'Rossi', '1980-05-12', '  Allergia alla penicillina  ')",
                params![pid],
            )
            .unwrap();
        d.conn.execute("INSERT INTO patients (id, first_name, last_name, birth_date) VALUES (?1, 'Anna', 'Bianchi', '1975-01-02')", params![empty]).unwrap();
        let note_id = new_uuid();
        d.conn
            .execute(
                "INSERT INTO patient_notes (id, patient_id, body, created_at) VALUES (?1, ?2, 'Controllo tra sei mesi', '2026-03-04T23:30:00.000Z')",
                params![note_id, pid],
            )
            .unwrap();
        doc(&d, &pid, "Panoramica");
        let created: String = d.conn.query_row("SELECT date('2026-03-04T23:30:00.000Z', 'localtime')", [], |r| r.get(0)).unwrap();
        (pid, empty, note_id, created)
    };

    let d = Db::open(&path, &k, "admin").unwrap();
    assert_eq!(d.schema_version().unwrap() as usize, MIGRATIONS.len());
    assert!(pre_migration_path(&path, 6).exists(), "copia della V6 prima della migrazione");
    // le note della scheda sono diventate le note cliniche dell'anamnesi, e la colonna non c'è più
    assert_eq!(d.get_anamnesis(&pid).unwrap().clinical_notes, "Allergia alla penicillina");
    assert_eq!(d.get_anamnesis(&empty).unwrap(), Anamnesis::default());
    let has_notes: i64 = d.conn.query_row("SELECT count(*) FROM pragma_table_info('patients') WHERE name = 'notes'", [], |r| r.get(0)).unwrap();
    assert_eq!(has_notes, 0);
    // l'annotazione è una visita del giorno in cui era stata scritta (ora locale)
    let n = &d.list_notes(&pid).unwrap()[0];
    assert_eq!((n.id.as_str(), n.visit_date.as_str(), n.body.as_str(), n.reason.as_str()), (note_id.as_str(), created.as_str(), "Controllo tra sei mesi", ""));
    // documenti ricostruiti: tutto al suo posto, categorie nuove accettate
    let docs = d.list_documents(&pid, None).unwrap();
    assert_eq!(docs.len(), 1);
    d.update_document_category(&docs[0].id, "Referto").unwrap();
    d.update_document_category(&docs[0].id, "Certificato").unwrap();
    let ids = vec![docs[0].id.clone()];
    d.update_note(&n.id, &NoteFields { document_ids: &ids, ..visit(&n.visit_date, "", &n.body) }).unwrap();
    assert_eq!(d.list_notes(&pid).unwrap()[0].document_ids, ids);
    // la ricerca (FTS sulla tabella ricostruita da DROP COLUMN) funziona ancora
    assert_eq!(d.search_patients("rossi", 5).unwrap().len(), 1);
    assert!(d.verify_audit_chain(None).is_ok());
    drop(d);
    std::fs::remove_dir_all(dir).ok();
}


// ── V8: odontogramma, denti, informativa privacy ──

#[test]
fn odontogramma_e_denti_di_visite_e_documenti() {
    let d = db();
    let p = patient(&d, "Mario", "Rossi", "1980-05-12");
    assert!(d.dental_chart(&p).unwrap().is_empty(), "tutti sani");
    assert_eq!(d.set_tooth(&p, 36, &["corona", "devitalizzato", "corona"]).unwrap(), vec!["devitalizzato", "corona"]);
    d.set_tooth(&p, 11, &["carie"]).unwrap();
    d.set_tooth(&p, 55, &["mancante"]).unwrap(); // deciduo
    let chart = d.dental_chart(&p).unwrap();
    assert_eq!(chart.iter().map(|t| t.tooth).collect::<Vec<_>>(), vec![11, 36, 55]);
    assert_eq!(chart[1].conditions, vec!["devitalizzato", "corona"], "ordine della legenda");
    // uguale: niente registro; vuoto: torna sano
    let before = audit_details(&d, &p).len();
    d.set_tooth(&p, 36, &["devitalizzato", "corona"]).unwrap();
    assert_eq!(audit_details(&d, &p).len(), before);
    d.set_tooth(&p, 11, &[]).unwrap();
    assert_eq!(d.dental_chart(&p).unwrap().len(), 2);
    assert!(audit_details(&d, &p).iter().filter(|x| *x == "teeth=1").count() >= 4);
    for bad in [10u8, 19, 49, 56, 0, 91] {
        assert!(matches!(d.set_tooth(&p, bad, &["carie"]), Err(DbError::InvalidInput(_))), "{bad}");
    }
    assert!(matches!(d.set_tooth(&p, 36, &["rotto"]), Err(DbError::InvalidInput(_))));
    // il vincolo del database tiene anche aggirando la validazione
    assert!(d.conn.execute("INSERT INTO tooth_conditions VALUES (?1, 99, 'carie')", params![p]).is_err());

    // visita e documento sui denti
    let teeth = [37u8, 36, 36];
    let n = d.add_note(&p, &NoteFields { teeth: &teeth, ..visit("2026-01-10", "Corona 36", "") }).unwrap();
    assert_eq!(n.teeth, vec![36, 37]);
    assert_eq!(d.list_notes(&p).unwrap()[0].teeth, vec![36, 37]);
    assert!(matches!(d.add_note(&p, &NoteFields { teeth: &[19], ..visit("2026-01-10", "x", "") }), Err(DbError::InvalidInput(_))));
    let doc_id = doc(&d, &p, "Endorale");
    assert_eq!(d.set_document_teeth(&doc_id, &[46, 36]).unwrap(), vec![36, 46]);
    assert_eq!(d.get_document(&doc_id).unwrap().teeth, vec![36, 46]);
    d.set_document_teeth(&doc_id, &[]).unwrap();
    assert!(d.get_document(&doc_id).unwrap().teeth.is_empty());
    // cestino: il paziente non si modifica; eliminato: l'odontogramma sparisce con lui
    d.soft_delete_patient(&p).unwrap();
    assert!(matches!(d.set_tooth(&p, 36, &[]), Err(DbError::PatientInTrash)));
    d.purge(&PurgeScope { patients: vec![p.clone()], ..Default::default() }, || true, |_| Ok(true), |_, _, _| true).unwrap();
    let left: i64 = d.conn.query_row("SELECT count(*) FROM tooth_conditions", [], |r| r.get(0)).unwrap();
    assert_eq!(left, 0);
    assert!(d.verify_audit_chain(None).is_ok());
}

#[test]
fn informativa_privacy_firmata() {
    let d = db();
    let p = patient(&d, "Mario", "Rossi", "1980-05-12");
    let q = patient(&d, "Anna", "Bianchi", "1975-01-02");
    assert_eq!(d.privacy(&p).unwrap(), PrivacyRecord::default());
    let signed = d.add_document(&NewDocument {
        id: &new_uuid(), patient_id: &p, original_filename: "informativa.pdf", mime_type: "application/pdf",
        category_tag: "Consenso", size_bytes: 10, sha256: [1; 32],
    });
    signed.unwrap();
    let doc_id = d.list_documents(&p, None).unwrap()[0].id.clone();
    let r = d.set_privacy(&p, Some("2026-03-12"), Some(&doc_id)).unwrap();
    assert_eq!((r.signed_on.as_deref(), r.document_id.as_deref()), (Some("2026-03-12"), Some(doc_id.as_str())));
    assert_eq!(d.privacy(&p).unwrap(), r);
    assert!(audit_details(&d, &p).contains(&"privacy=1".to_string()));
    // controlli
    let other = doc(&d, &q, "Consenso");
    assert!(matches!(d.set_privacy(&p, Some("2026-03-12"), Some(&other)), Err(DbError::InvalidInput(_))), "documento di un altro");
    assert!(matches!(d.set_privacy(&p, None, Some(&doc_id)), Err(DbError::InvalidInput(_))), "documento senza data");
    assert!(matches!(d.set_privacy(&p, Some("2026-02-30"), None), Err(DbError::InvalidInput(_))));
    let future = day(&d, 5);
    assert!(matches!(d.set_privacy(&p, Some(&future), None), Err(DbError::InvalidInput(_))));
    // solo data, poi tolta
    d.set_privacy(&p, Some("2025-01-02"), None).unwrap();
    assert_eq!(d.privacy(&p).unwrap().document_id, None);
    d.set_privacy(&p, None, None).unwrap();
    assert_eq!(d.privacy(&p).unwrap(), PrivacyRecord::default());
    // documento firmato spostato su un altro paziente: non è più l'informativa di questo
    let moved = doc(&d, &p, "Consenso");
    d.set_privacy(&p, Some("2026-03-10"), Some(&moved)).unwrap();
    d.reassign_document(&moved, &q).unwrap();
    assert_eq!(d.privacy(&p).unwrap(), PrivacyRecord { signed_on: Some("2026-03-10".into()), document_id: None });
    // documento firmato eliminato definitivamente: il collegamento si svuota, la data resta
    d.set_privacy(&p, Some("2026-03-12"), Some(&doc_id)).unwrap();
    d.soft_delete_document(&doc_id).unwrap();
    d.purge(&PurgeScope { documents: vec![doc_id.clone()], ..Default::default() }, || true, |_| Ok(true), |_, _, _| true).unwrap();
    assert_eq!(d.privacy(&p).unwrap(), PrivacyRecord { signed_on: Some("2026-03-12".into()), document_id: None });
    assert!(d.verify_audit_chain(None).is_ok());
}

#[test]
fn aggiornamento_da_v7_odontogramma_e_privacy() {
    let dir = tmpdir();
    let path = dir.join("v7.db");
    let k = keys();
    let (pid, note_id) = {
        let mut conn = Connection::open(&path).unwrap();
        apply_key(&conn, &k).unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        migrate_to(&mut conn, 7).unwrap();
        let d = Db { conn, audit_key: Zeroizing::new(*k.audit_key()), actor: "admin".into(), audit_mark: None };
        let pid = new_uuid();
        d.conn.execute("INSERT INTO patients (id, first_name, last_name, birth_date) VALUES (?1, 'Mario', 'Rossi', '1980-05-12')", params![pid]).unwrap();
        let note_id = new_uuid();
        d.conn.execute("INSERT INTO patient_notes (id, patient_id, visit_date, reason) VALUES (?1, ?2, '2026-01-10', 'Igiene')", params![note_id, pid]).unwrap();
        doc(&d, &pid, "Referto");
        (pid, note_id)
    };
    let d = Db::open(&path, &k, "admin").unwrap();
    assert_eq!(d.schema_version().unwrap() as usize, MIGRATIONS.len());
    assert!(pre_migration_path(&path, 7).exists());
    let n = &d.list_notes(&pid).unwrap()[0];
    assert_eq!((n.id.as_str(), n.reason.as_str(), n.teeth.len()), (note_id.as_str(), "Igiene", 0));
    let docs = d.list_documents(&pid, None).unwrap();
    assert_eq!((docs.len(), docs[0].teeth.len()), (1, 0));
    assert_eq!(d.privacy(&pid).unwrap(), PrivacyRecord::default());
    d.set_tooth(&pid, 36, &["impianto"]).unwrap();
    assert_eq!(d.search_patients("rossi", 5).unwrap().len(), 1);
    drop(d);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn condizioni_dei_denti_uguali_a_quelle_del_frontend() {
    let ts = include_str!("../../../src/api/types.ts");
    assert_eq!(ts_string_list(ts, "export const TOOTH_CONDITIONS"), TOOTH_CONDITIONS.to_vec());
}


#[test]
fn cestino_scaduto_per_lo_svuotamento_automatico() {
    let d = db();
    let a = patient(&d, "Vecchio", "Uno", "1980-01-01");
    let a_doc = doc(&d, &a, "Altro");
    d.soft_delete_patient(&a).unwrap();
    backdate(&d, "patients", &a, 100);
    backdate(&d, "documents", &a_doc, 100);
    let b = patient(&d, "Attivo", "Due", "1980-01-01");
    let old = doc(&d, &b, "Altro");
    let recent = doc(&d, &b, "Altro");
    d.soft_delete_document(&old).unwrap();
    d.soft_delete_document(&recent).unwrap();
    backdate(&d, "documents", &old, 100);
    let s = d.expired_trash(90).unwrap();
    assert_eq!((s.patients, s.documents, s.auto), (vec![a.clone()], vec![old.clone()], true), "il documento della scheda va con lei");
    assert!(d.expired_trash(120).unwrap().patients.is_empty());
    assert_eq!(d.trash_retention_days().unwrap(), None);
    d.set_setting(SETTING_TRASH_RETENTION_DAYS, Some("abc")).unwrap();
    assert_eq!(d.trash_retention_days().unwrap(), None, "illeggibile: mai");
    assert!(d.trash_purge_needs_password().unwrap());
    d.set_setting(SETTING_TRASH_PURGE_PASSWORD, Some("0")).unwrap();
    assert!(!d.trash_purge_needs_password().unwrap());
}

#[test]
fn sesso_e_luogo_di_nascita() {
    let d = db();
    let base = PatientFields::new("Anna", "Bianchi", "1975-01-02", None);
    let id = d
        .create_patient(&PatientFields { sex: Some("f"), birth_place: Some("  Roma   (RM) "), birth_place_code: Some("h501"), ..base })
        .unwrap();
    let p = d.get_patient(&id).unwrap();
    assert_eq!(
        (p.sex.as_deref(), p.birth_place.as_deref(), p.birth_place_code.as_deref()),
        (Some("F"), Some("Roma (RM)"), Some("H501"))
    );
    // solo il codice (stato estero scritto a mano) va bene
    d.update_patient(&id, &PatientFields { birth_place_code: Some("Z112"), ..base }).unwrap();
    let p = d.get_patient(&id).unwrap();
    assert_eq!((p.sex, p.birth_place, p.birth_place_code.as_deref()), (None, None, Some("Z112")));
    for (sex, code) in [(Some("X"), None), (None, Some("H50")), (None, Some("1501")), (None, Some("HH01"))] {
        let r = d.update_patient(&id, &PatientFields { sex, birth_place_code: code, ..base });
        assert!(matches!(r, Err(DbError::InvalidInput(_))), "{sex:?} {code:?}");
    }
    assert!(d.verify_audit_chain(None).is_ok());
}

#[test]
fn ultima_modifica_della_scheda() {
    let d = db();
    let p = patient(&d, "Mario", "Rossi", "1980-05-12");
    let created = d.patient_last_change(&p).unwrap().expect("la creazione conta");
    d.log_audit("VIEW_PATIENT", Some(&p), None).unwrap();
    assert_eq!(d.patient_last_change(&p).unwrap().as_deref(), Some(created.as_str()), "aprire non è modificare");
    std::thread::sleep(std::time::Duration::from_millis(5));
    let x = doc(&d, &p, "Foto");
    let after_doc = d.patient_last_change(&p).unwrap().unwrap();
    assert!(after_doc > created, "un documento caricato conta");
    std::thread::sleep(std::time::Duration::from_millis(5));
    d.set_document_teeth(&x, &[36]).unwrap();
    assert!(d.patient_last_change(&p).unwrap().unwrap() > after_doc);
    std::thread::sleep(std::time::Duration::from_millis(5)); // stesso millisecondo = stesso valore
    let q = patient(&d, "Anna", "Bianchi", "1975-01-02");
    assert_ne!(d.patient_last_change(&q).unwrap(), d.patient_last_change(&p).unwrap());
}

#[test]
fn riassunto_clinico() {
    let d = db();
    let p = patient(&d, "Mario", "Rossi", "1980-05-12");
    assert_eq!(d.clinical_summary(&p).unwrap(), ClinicalSummary::default(), "scheda vuota");
    let long = "Penicillina, ".repeat(10);
    d.save_anamnesis(&p, &AnamnesisFields { allergies: &long, conditions: "", medications: "", clinical_notes: "" }).unwrap();
    d.set_tooth(&p, 46, &["carie"]).unwrap();
    d.set_tooth(&p, 16, &["otturazione"]).unwrap();
    d.set_tooth(&p, 38, &["da_estrarre", "carie"]).unwrap();
    d.add_note(&p, &visit("2026-01-10", "Igiene", "")).unwrap();
    d.add_note(&p, &NoteFields { next_visit_date: Some("2026-09-01"), ..visit("2026-03-02", "Otturazione 46", "") }).unwrap();
    let s = d.clinical_summary(&p).unwrap();
    let a = s.allergies.unwrap();
    assert!(a.starts_with("Penicillina, Penicillina") && a.ends_with('…') && a.chars().count() <= 60, "{a}");
    assert_eq!(s.to_treat, vec![38, 46], "solo carie e da estrarre, senza doppioni");
    assert_eq!(s.last_visit, Some(("2026-03-02".into(), "Otturazione 46".into())));
    assert_eq!(s.next_visit.as_deref(), Some("2026-09-01"));
    assert_eq!(s.visits, 2);
    // una telefonata dopo la visita non toglie il richiamo; una visita a ridosso della data sì
    d.add_note(&p, &visit("2026-03-05", "", "Ha chiamato per spostare")).unwrap();
    let s = d.clinical_summary(&p).unwrap();
    assert_eq!((s.last_visit.unwrap().0.as_str(), s.next_visit.as_deref()), ("2026-03-05", Some("2026-09-01")));
    d.add_note(&p, &visit("2026-08-20", "Controllo", "")).unwrap();
    assert_eq!(d.clinical_summary(&p).unwrap().next_visit, None);
    // e arriva con l'elenco
    let (items, _) = d.list_patients(PatientSort::Name, 10, 0).unwrap();
    assert_eq!(items[0].summary.to_treat, vec![38, 46]);
}

/// Il registro cresce per anni: "ultima modifica" della scheda deve restare una ricerca su
/// `audit_by_target` (MULTI-INDEX OR), mai una scansione di `audit_log`.
#[test]
fn ultima_modifica_della_scheda_usa_gli_indici_del_registro() {
    let d = db();
    let sql = Db::PATIENT_LAST_CHANGE_SQL;
    let mut st = d.conn().prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
    let plan: Vec<String> = st.query_map(["x"], |r| r.get::<_, String>(3)).unwrap().map(|r| r.unwrap()).collect();
    assert!(plan.iter().any(|l| l.contains("USING INDEX audit_by_target")), "{plan:?}");
    assert!(!plan.iter().any(|l| l.starts_with("SCAN audit_log")), "{plan:?}");
}

#[test]
fn letture_coerenti_non_vedono_le_scritture_di_un_altra_connessione() {
    let dir = tmpdir();
    let path = dir.join("g.db");
    let k = keys();
    let a = Db::create(&path, &k, "admin").unwrap();
    let pid = patient(&a, "Mario", "Rossi", "1980-05-12");
    let b = Db::open(&path, &k, "admin").unwrap();
    let (first, second) = b
        .read_consistent(|b| {
            let first = b.get_patient(&pid)?.first_name;
            // la sessione modifica la scheda mentre l'export sta leggendo
            let mut f = PatientFields::new("Marco", "Rossi", "1980-05-12", None);
            f.phone = None;
            a.update_patient(&pid, &f)?;
            Ok((first, b.get_patient(&pid)?.first_name))
        })
        .unwrap();
    assert_eq!((first.as_str(), second.as_str()), ("Mario", "Mario"), "stesso stato per tutte le letture");
    assert_eq!(b.get_patient(&pid).unwrap().first_name, "Marco", "fuori dalla transazione si vede la modifica");
    assert!(b.read_consistent(|b| b.log_audit("VIEW_PATIENT", Some(&pid), None)).is_err(), "niente scritture dentro");
    drop((a, b));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn genitore_o_tutore() {
    let d = db();
    let base = PatientFields::new("Luca", "Bianchi", "2015-04-02", None);
    let mamma = GuardianFields { role: "Genitore", name: "  Rossi   Anna ", fiscal_code: Some("rssnna80a41h501x"), phone: Some("333 1234567"), email: None };
    let id = d.create_patient(&PatientFields { guardian: Some(mamma), ..base }).unwrap();
    let g = d.get_patient(&id).unwrap().guardian.expect("salvato");
    assert_eq!(
        (g.role.as_str(), g.name.as_str(), g.fiscal_code.as_deref(), g.phone.as_deref(), g.email),
        ("genitore", "Rossi Anna", Some("RSSNNA80A41H501X"), Some("333 1234567"), None)
    );
    // tutto vuoto = nessun referente; la modifica senza referente lo toglie
    let vuoto = GuardianFields { role: "genitore", name: " ", ..Default::default() };
    d.update_patient(&id, &PatientFields { guardian: Some(vuoto), ..base }).unwrap();
    assert_eq!(d.get_patient(&id).unwrap().guardian, None);
    d.update_patient(&id, &PatientFields { guardian: Some(mamma), ..base }).unwrap();
    d.update_patient(&id, &base).unwrap();
    assert_eq!(d.get_patient(&id).unwrap().guardian, None);
    // errori: dati senza nome, ruolo sconosciuto, codice fiscale corto, telefono non valido
    for bad in [
        GuardianFields { role: "genitore", name: "", phone: Some("333 1234567"), ..Default::default() },
        GuardianFields { role: "zio", name: "Rossi Anna", ..Default::default() },
        GuardianFields { role: "tutore", name: "Rossi Anna", fiscal_code: Some("RSSNNA80"), ..Default::default() },
        GuardianFields { role: "amministratore", name: "Rossi Anna", phone: Some("abc"), ..Default::default() },
    ] {
        let r = d.update_patient(&id, &PatientFields { guardian: Some(bad), ..base });
        assert!(matches!(r, Err(DbError::InvalidInput(_))), "{bad:?}");
    }
    assert!(d.verify_audit_chain(None).is_ok());
}

// ── Cancellazione sicura (diritto all'oblio) ──

/// Contenuto in chiaro di tutte le pagine di un database SQLCipher 4 chiuso (pagine da 4096 byte,
/// AES-256-CBC, 80 byte riservati in coda: IV da 16 e HMAC da 64; la pagina 1 comincia con i 16
/// byte del salt). Serve a vedere quello che resta nel FILE, pagine libere comprese, e non solo
/// quello che SQL restituisce.
fn decrypted_pages(path: &Path, k: &Keys) -> Vec<u8> {
    use aes::cipher::{generic_array::GenericArray, BlockDecrypt, KeyInit};
    const PAGE: usize = 4096;
    const RESERVE: usize = 80;
    let pragma = k.sqlcipher_key_pragma_value(); // x'<64 cifre esadecimali>'
    let hex = &pragma[2..66];
    let key: Vec<u8> = (0..32).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
    let cipher = aes::Aes256::new(GenericArray::from_slice(&key));
    let raw = std::fs::read(path).unwrap();
    assert_eq!(raw.len() % PAGE, 0, "file non fatto di pagine da {PAGE} byte");
    let mut out = Vec::with_capacity(raw.len());
    for (i, page) in raw.chunks(PAGE).enumerate() {
        let start = if i == 0 { 16 } else { 0 };
        let mut prev = page[PAGE - RESERVE..PAGE - RESERVE + 16].to_vec();
        for block in page[start..PAGE - RESERVE].chunks(16) {
            let mut b = GenericArray::clone_from_slice(block);
            cipher.decrypt_block(&mut b);
            out.extend(b.iter().zip(&prev).map(|(x, p)| x ^ p));
            prev = block.to_vec();
        }
    }
    // controllo della decifratura: dopo il salt, l'header di SQLite ha la dimensione di pagina
    assert_eq!(&out[0..2], &[0x10, 0x00], "pagina 1 non decifrata correttamente");
    out
}

fn contains(hay: &[u8], needle: &str) -> bool {
    hay.windows(needle.len()).any(|w| w == needle.as_bytes())
}

#[test]
fn eliminazione_definitiva_non_lascia_il_nome_nel_file() {
    let dir = tmpdir();
    let path = dir.join("t.db");
    let k = keys();
    // lettere rare, nessun trigramma in comune tra le due schede
    let (gone_first, gone_last, gone_cf) = ("Qzvkjwxb", "Ybfjqxzk", "QZVYBF80A01H501U");
    let (kept_first, kept_last) = ("Pmwhgtdc", "Dnhgmwpt");
    let gone_trigrams = ["bfj", "fjq", "jqx", "qxz", "xzk"]; // di "ybfjqxzk" (FTS5 in minuscolo)
    {
        let d = Db::create(&path, &k, "admin").unwrap();
        let gone = d.create_patient(&PatientFields::new(gone_first, gone_last, "1980-01-01", Some(gone_cf))).unwrap();
        d.save_anamnesis(&gone, &AnamnesisFields { allergies: "Allergiaxqzw", ..Default::default() }).unwrap();
        patient(&d, kept_first, kept_last, "1980-01-01");
        d.soft_delete_patient(&gone).unwrap();
        d.checkpoint_truncate().unwrap();

        // prima dell'eliminazione definitiva tutto è nel file: la ricerca qui sotto funziona
        let before = decrypted_pages(&path, &k);
        for s in [gone_first, gone_last, gone_cf, "Allergiaxqzw"].into_iter().chain(gone_trigrams) {
            assert!(contains(&before, s), "{s} dovrebbe esserci prima dell'eliminazione");
        }

        let scope = PurgeScope { patients: vec![gone], ..Default::default() };
        let r = d.purge(&scope, || true, |_| Ok(true), |_, _, _| true).unwrap();
        assert_eq!(r.patients, 1);
        assert_eq!(d.search_patients("ybfj", 10).unwrap().len(), 0);
        assert_eq!(d.search_patients("dnhg", 10).unwrap().len(), 1);
    }
    let after = decrypted_pages(&path, &k);
    for s in [gone_first, gone_last, gone_cf, "Allergiaxqzw"].into_iter().chain(gone_trigrams) {
        assert!(!contains(&after, s), "{s} è rimasto nel file dopo l'eliminazione definitiva");
    }
    // la scheda rimasta è ancora lì, nella tabella e nell'indice di ricerca
    for s in [kept_first, kept_last, "nhg", "hgm"] {
        assert!(contains(&after, s), "{s} sparito con la scheda sbagliata");
    }
    assert!(!dir.join("t.db-wal").exists() || std::fs::metadata(dir.join("t.db-wal")).unwrap().len() == 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ordinamento_per_nome_usa_l_indice() {
    let d = db();
    let plan: Vec<String> = d
        .conn
        .prepare(
            "EXPLAIN QUERY PLAN SELECT p.id FROM patients p WHERE p.deleted_at IS NULL
             ORDER BY p.last_name COLLATE NOCASE, p.first_name COLLATE NOCASE, p.id LIMIT 50",
        )
        .unwrap()
        .query_map([], |r| r.get::<_, String>(3))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    let plan = plan.join(" | ");
    assert!(plan.contains("idx_patients_name_nocase"), "{plan}");
    assert!(!plan.contains("TEMP B-TREE"), "ordinamento non su indice: {plan}");
}

// ── filtri dell'elenco ──

use super::filters::{MissingContact, RecallFilter};

/// Cognomi (A-Z) dei pazienti che passano ricerca e filtri; il totale deve coincidere.
fn filtered(d: &Db, q: &str, f: PatientFilters) -> Vec<String> {
    let (items, total) = d.filter_patients(q, &f, PatientSort::Name, 100, 0).unwrap();
    assert_eq!(items.len(), total as usize);
    items.into_iter().map(|p| p.last_name).collect()
}

/// Nati esattamente `years` anni fa (più `days` giorni): `days` = 1 → il compleanno è domani.
fn born(d: &Db, years: u32, days: i64) -> String {
    d.conn.query_row("SELECT date('now','localtime',?1,?2)", params![format!("{days:+} days"), format!("-{years} years")], |r| r.get(0)).unwrap()
}

#[test]
fn filtri_eta_visite_e_richiami() {
    let d = db();
    let none = PatientFilters::default;
    let a = patient(&d, "Anna", "Alfa", &born(&d, 14, 0)); // 14 anni oggi
    let b = patient(&d, "Bruno", "Beta", &born(&d, 14, 2)); // ne compie 14 tra poco: 13
    let c = patient(&d, "Carla", "Gamma", "1950-01-01");
    patient(&d, "Dino", "Omega", "1980-01-01"); // nessuna visita
    let t = patient(&d, "Ezio", "Zeta", "1950-01-01");
    d.soft_delete_patient(&t).unwrap();
    assert_eq!(filtered(&d, "", none()), ["Alfa", "Beta", "Gamma", "Omega"], "niente filtri: tutti tranne il cestino");

    assert_eq!(filtered(&d, "", PatientFilters { age_max: Some(13), ..none() }), ["Beta"]);
    assert_eq!(filtered(&d, "", PatientFilters { age_min: Some(14), age_max: Some(14), ..none() }), ["Alfa"]);
    assert_eq!(filtered(&d, "", PatientFilters { age_min: Some(65), ..none() }), ["Gamma"]);

    let add = |p: &str, days: i64, next: Option<i64>| {
        let (v, n) = (day(&d, days), next.map(|n| day(&d, n)));
        d.add_note(p, &NoteFields { next_visit_date: n.as_deref(), ..visit(&v, "Controllo", "") }).unwrap()
    };
    add(&a, -800, None);
    add(&a, -10, Some(45)); // tornata da poco: non è "persa"; richiamo tra 45 giorni
    add(&b, -400, Some(-200)); // richiamo scaduto da più di 90 giorni
    add(&c, -800, Some(-700));
    add(&c, -705, None); // è tornata: quel richiamo non vale più
    let not_seen = |m| filtered(&d, "", PatientFilters { not_seen_months: Some(m), ..none() });
    assert_eq!(not_seen(6), ["Beta", "Gamma"], "chi non ha visite non conta");
    assert_eq!(not_seen(12), ["Beta", "Gamma"]);
    assert_eq!(not_seen(23), ["Gamma"]);
    assert_eq!(filtered(&d, "", PatientFilters { never_visited: true, ..none() }), ["Omega"]);

    let recall = |r| filtered(&d, "", PatientFilters { recall: Some(r), ..none() });
    assert_eq!(recall(RecallFilter::Overdue), ["Beta"]);
    assert!(recall(RecallFilter::Next30).is_empty());
    assert_eq!(recall(RecallFilter::Next60), ["Alfa"]);
    assert_eq!(recall(RecallFilter::Next90), ["Alfa"]);

    // una visita DENTRO il periodo, non una prima e una dopo; estremi compresi
    let between = |x: i64, y: i64| filtered(&d, "", PatientFilters { visited_from: Some(day(&d, x)), visited_to: Some(day(&d, y)), ..none() });
    assert_eq!(between(-400, -400), ["Beta"]);
    assert!(between(-600, -500).is_empty());
    assert_eq!(filtered(&d, "", PatientFilters { visited_to: Some(day(&d, -800)), ..none() }), ["Alfa", "Gamma"]);
    assert_eq!(filtered(&d, "", PatientFilters { visited_from: Some(day(&d, -10)), ..none() }), ["Alfa"]);
}

#[test]
fn filtri_denti_privacy_recapiti_documenti_e_ricerca() {
    let d = db();
    let none = PatientFilters::default;
    let a = patient(&d, "Anna", "Alfa", "1980-01-01");
    let b = patient(&d, "Bruno", "Beta", "1980-01-01");
    d.set_tooth(&a, 46, &["carie"]).unwrap();
    d.set_tooth(&b, 36, &["impianto"]).unwrap();
    assert_eq!(filtered(&d, "", PatientFilters { teeth_to_treat: true, ..none() }), ["Alfa"]);
    assert_eq!(filtered(&d, "", PatientFilters { tooth_condition: Some("impianto".into()), ..none() }), ["Beta"]);

    d.set_privacy(&a, Some("2026-03-12"), None).unwrap();
    assert_eq!(filtered(&d, "", PatientFilters { privacy_missing: true, ..none() }), ["Beta"]);

    let x = doc(&d, &a, "Panoramica");
    let pano = |missing| filtered(&d, "", PatientFilters { document_category: Some("Panoramica".into()), document_missing: missing, ..none() });
    assert_eq!((pano(false), pano(true)), (vec!["Alfa".to_string()], vec!["Beta".to_string()]));
    d.soft_delete_document(&x).unwrap();
    assert_eq!(pano(true), ["Alfa", "Beta"], "nel cestino non conta");

    // il telefono del genitore vale come recapito
    let g = GuardianFields { role: "genitore", name: "Rosa Delta", fiscal_code: None, phone: Some("333 1234567"), email: None };
    d.create_patient(&PatientFields { guardian: Some(g), ..PatientFields::new("Dora", "Delta", "2018-01-01", None) }).unwrap();
    d.create_patient(&PatientFields { email: Some("e@example.it"), ..PatientFields::new("Elio", "Epsilon", "1980-01-01", None) }).unwrap();
    let without = |m| filtered(&d, "", PatientFilters { missing_contact: Some(m), ..none() });
    assert_eq!(without(MissingContact::Phone), ["Alfa", "Beta", "Epsilon"]);
    assert_eq!(without(MissingContact::Email), ["Alfa", "Beta", "Delta"]);
    assert_eq!(without(MissingContact::Both), ["Alfa", "Beta"]);

    // con la ricerca: termini lunghi (FTS), corti (prefisso) e insieme
    assert_eq!(filtered(&d, "alf", none()), ["Alfa"]);
    assert_eq!(filtered(&d, "b", none()), ["Beta"]);
    assert_eq!(filtered(&d, "beta br", PatientFilters { privacy_missing: true, ..none() }), ["Beta"]);
    assert!(filtered(&d, "alfa", PatientFilters { privacy_missing: true, ..none() }).is_empty());
    assert!(filtered(&d, "%", none()).is_empty());

    // a pagine: il totale resta quello del filtro
    let f = PatientFilters { missing_contact: Some(MissingContact::Phone), ..none() };
    let (page, total) = d.filter_patients("", &f, PatientSort::Name, 2, 2).unwrap();
    assert_eq!((page.len(), page[0].last_name.as_str(), total), (1, "Epsilon", 3));

    for bad in [
        PatientFilters { age_min: Some(20), age_max: Some(10), ..none() },
        PatientFilters { age_max: Some(999), ..none() },
        PatientFilters { not_seen_months: Some(0), ..none() },
        PatientFilters { visited_from: Some("2026-02-31".into()), ..none() },
        PatientFilters { visited_from: Some("ieri".into()), ..none() },
        PatientFilters { visited_from: Some("2026-03-01".into()), visited_to: Some("2026-02-01".into()), ..none() },
        PatientFilters { tooth_condition: Some("x' OR 1=1".into()), ..none() },
        PatientFilters { document_category: Some("Boh".into()), ..none() },
    ] {
        assert!(matches!(d.filter_patients("", &bad, PatientSort::Name, 10, 0), Err(DbError::InvalidInput(_))), "{bad:?}");
    }
}

// ── Agenda ──

fn appt<'a>(patient: &'a str, day: &'a str, start_min: u16) -> AppointmentFields<'a> {
    AppointmentFields { patient_id: Some(patient), day, start_min, duration_min: 30, reason: "Controllo", ..Default::default() }
}

#[test]
fn agenda_del_giorno_con_e_senza_scheda() {
    let d = db();
    let p = d
        .create_patient(&PatientFields { phone: Some("333 1234567"), ..PatientFields::new("Mario", "Rossi", "1980-05-12", None) })
        .unwrap();
    d.save_anamnesis(&p, &AnamnesisFields { allergies: "Lattice", conditions: "", medications: "", clinical_notes: "" }).unwrap();
    let today = day(&d, 0);
    let a = d.add_appointment(&appt(&p, &today, 600)).unwrap();
    assert_eq!((a.name.as_str(), a.phone.as_deref(), a.allergies.as_deref(), a.status.as_str()), ("Rossi Mario", Some("333 1234567"), Some("Lattice"), "fissato"));
    let free = AppointmentFields { label: " Mario, tel 333 ", day: &today, start_min: 540, duration_min: 60, ..Default::default() };
    let b = d.add_appointment(&free).unwrap();
    assert_eq!((b.name.as_str(), b.patient_id.clone()), ("Mario, tel 333", None));
    d.add_appointment(&appt(&p, &day(&d, 1), 600)).unwrap();
    // in ordine di orario, solo quel giorno; le sovrapposizioni sono permesse
    d.add_appointment(&appt(&p, &today, 610)).unwrap();
    let starts = |d: &Db| d.list_appointments(&today).unwrap().iter().map(|a| a.start_min).collect::<Vec<_>>();
    assert_eq!(starts(&d), [540, 600, 610]);
    assert_eq!(d.patient_appointments(&p).unwrap().len(), 3);

    // con la scheda nel cestino spariscono dall'agenda e non si toccano; tornano con lei
    d.soft_delete_patient(&p).unwrap();
    assert_eq!(starts(&d), [540]);
    assert!(matches!(d.set_appointment_status(&a.id, "annullato"), Err(DbError::PatientInTrash)));
    assert!(matches!(d.delete_appointment(&a.id), Err(DbError::PatientInTrash)));
    d.restore_patient(&p).unwrap();
    assert_eq!(starts(&d), [540, 600, 610]);

    // senza scheda: si elimina davvero
    d.delete_appointment(&b.id).unwrap();
    let left: i64 = d.conn.query_row("SELECT count(*) FROM appointments WHERE label <> ''", [], |r| r.get(0)).unwrap();
    assert_eq!(left, 0);
    assert!(matches!(d.delete_appointment(&b.id), Err(DbError::NotFound)));
}

#[test]
fn agenda_controlli() {
    let d = db();
    let p = patient(&d, "Mario", "Rossi", "1980-05-12");
    let today = day(&d, 0);
    let ok = appt(&p, &today, 600);
    for bad in [
        AppointmentFields { label: "anche un nome", ..ok },
        AppointmentFields { patient_id: None, label: "  ", ..ok },
        AppointmentFields { day: "2026-02-30", ..ok },
        AppointmentFields { day: "", ..ok },
        AppointmentFields { duration_min: 0, ..ok },
        AppointmentFields { duration_min: u16::MAX, ..ok },
        AppointmentFields { start_min: 1440, ..ok },
        AppointmentFields { start_min: u16::MAX, ..ok },
        AppointmentFields { start_min: 1420, ..ok }, // finirebbe il giorno dopo
    ] {
        assert!(matches!(d.add_appointment(&bad), Err(DbError::InvalidInput(_))), "{bad:?}");
    }
    assert!(matches!(d.add_appointment(&appt(&new_uuid(), &today, 600)), Err(DbError::NotFound)));
    // domani non può essere già completato o assente, nemmeno spostandolo
    let tomorrow = day(&d, 1);
    let a = d.add_appointment(&appt(&p, &tomorrow, 600)).unwrap();
    for s in ["completato", "assente", "boh"] {
        assert!(matches!(d.set_appointment_status(&a.id, s), Err(DbError::InvalidInput(_))), "{s}");
    }
    d.update_appointment(&a.id, &ok).unwrap();
    d.set_appointment_status(&a.id, "completato").unwrap();
    assert!(matches!(d.update_appointment(&a.id, &appt(&p, &tomorrow, 600)), Err(DbError::InvalidInput(_))));
}

#[test]
fn agenda_nel_registro_senza_nomi() {
    let d = db();
    let p = patient(&d, "Mario", "Rossi", "1980-05-12");
    let q = patient(&d, "Anna", "Verdi", "1980-05-12");
    let today = day(&d, 0);
    let rows = |d: &Db| d.conn.query_row("SELECT count(*) FROM audit_log", [], |r| r.get::<_, i64>(0)).unwrap();
    let before = rows(&d);
    let a = d.add_appointment(&AppointmentFields { patient_id: None, label: "Mario, tel 333", ..appt("", &today, 600) }).unwrap();
    assert_eq!(rows(&d), before, "senza scheda non c'è un paziente a cui riferirlo");
    // la scheda è stata creata dopo: si collega, poi si corregge il paziente
    d.update_appointment(&a.id, &appt(&p, &today, 600)).unwrap();
    d.update_appointment(&a.id, &appt(&q, &today, 615)).unwrap();
    d.set_appointment_status(&a.id, "annullato").unwrap();
    d.set_appointment_status(&a.id, "annullato").unwrap(); // già così: nessuna riga
    d.delete_appointment(&a.id).unwrap();
    d.add_appointment(&appt(&q, &today, 600)).unwrap();
    assert_eq!(audit_details(&d, &p)[1..], ["appointment_updated=1", "appointment_updated=1"]);
    assert_eq!(
        audit_details(&d, &q)[1..],
        ["appointment_updated=1", "appointment_updated=1", "appointment_deleted=1", "appointment_added=1"]
    );
    assert!(d.verify_audit_chain(None).is_ok());
}

#[test]
fn appuntamento_e_richiami() {
    let d = db();
    let p = patient(&d, "Mario", "Rossi", "1980-05-12");
    let (seen, due) = (day(&d, -200), day(&d, -10));
    d.add_note(&p, &NoteFields { next_visit_date: Some(&due), ..visit(&seen, "Igiene", "") }).unwrap();
    let in_queue = |d: &Db| {
        let n = d.list_recalls().unwrap().len();
        let filtered = d.filter_patients("", &PatientFilters { recall: Some(super::filters::RecallFilter::Overdue), ..Default::default() }, PatientSort::Name, 10, 0);
        assert_eq!(filtered.unwrap().1 as usize, n, "il filtro segue la stessa regola");
        assert_eq!(d.stats().unwrap().pending_recalls as usize, n);
        assert_eq!(d.clinical_summary(&p).unwrap().next_visit.is_some(), n == 1);
        n == 1
    };
    assert!(in_queue(&d));
    let next = day(&d, 5);
    let a = d.add_appointment(&appt(&p, &next, 600)).unwrap();
    assert!(!in_queue(&d), "ha un appuntamento");
    assert_eq!(d.clinical_summary(&p).unwrap().next_appointment, Some((next, 600)));
    d.set_appointment_status(&a.id, "annullato").unwrap();
    assert!(in_queue(&d), "annullato: torna");
    assert_eq!(d.clinical_summary(&p).unwrap().next_appointment, None);
    // oggi: vale finché è fissato, poi conta l'esito
    d.update_appointment(&a.id, &appt(&p, &day(&d, 0), 600)).unwrap();
    d.set_appointment_status(&a.id, "fissato").unwrap();
    assert!(!in_queue(&d));
    d.set_appointment_status(&a.id, "assente").unwrap();
    assert!(in_queue(&d), "non si è presentato: torna");
    d.set_appointment_status(&a.id, "completato").unwrap();
    assert!(!in_queue(&d), "è venuto, anche senza visita nel diario");
    // ieri, rimasto fissato: nessuno ha detto com'è andata, torna da richiamare
    d.set_appointment_status(&a.id, "fissato").unwrap();
    d.update_appointment(&a.id, &appt(&p, &day(&d, -1), 600)).unwrap();
    assert!(in_queue(&d));
    // completato mesi prima della data del richiamo: non c'entra
    d.update_appointment(&a.id, &appt(&p, &day(&d, -100), 600)).unwrap();
    d.set_appointment_status(&a.id, "completato").unwrap();
    assert!(in_queue(&d));
}

#[test]
fn purge_del_paziente_toglie_gli_appuntamenti() {
    let d = db();
    let p = patient(&d, "Mario", "Rossi", "1980-05-12");
    d.add_appointment(&appt(&p, &day(&d, 3), 600)).unwrap();
    d.conn.execute("DELETE FROM patients WHERE id = ?1", params![p]).unwrap();
    let n: i64 = d.conn.query_row("SELECT count(*) FROM appointments", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 0);
}

// ── versioni: salvataggi partiti da dati vecchi ──

#[test]
fn salvataggio_da_dati_vecchi_rifiutato() {
    let d = db();
    let base = PatientFields::new("Mario", "Rossi", "1980-05-12", Some(CF));
    let id = d.create_patient(&base).unwrap();
    assert_eq!(d.get_patient(&id).unwrap().updated_at, None, "mai modificata");

    d.update_patient_from(&id, None, &PatientFields { phone: Some("333 1234567"), ..base }).unwrap();
    let v1 = d.get_patient(&id).unwrap().updated_at;
    assert!(v1.is_some());
    for stale in [None, Some("2000-01-01T00:00:00.000Z")] {
        assert!(matches!(d.update_patient_from(&id, stale, &base), Err(DbError::StaleData)));
    }
    assert_eq!(d.get_patient(&id).unwrap().phone.as_deref(), Some("333 1234567"));

    let f = AnamnesisFields { allergies: "Penicillina", ..Default::default() };
    let a1 = d.save_anamnesis_from(&id, None, &f).unwrap();
    assert!(matches!(d.save_anamnesis_from(&id, None, &AnamnesisFields::default()), Err(DbError::StaleData)));
    assert_eq!(d.save_anamnesis_from(&id, None, &f).unwrap(), a1, "stesso contenuto: già salvato");
    assert_eq!(d.get_patient(&id).unwrap().updated_at, v1, "l'anamnesi ha la sua versione");

    // il ripristino che toglie il codice fiscale cambia i dati: anche lui fa scadere la versione
    d.soft_delete_patient(&id).unwrap();
    assert_eq!(d.get_patient(&id).unwrap().updated_at, v1);
    d.restore_patient_without_fiscal_code(&id).unwrap();
    assert!(matches!(d.update_patient_from(&id, v1.as_deref(), &base), Err(DbError::StaleData)));
}

#[test]
fn versione_sempre_successiva() {
    let d = db();
    // stesso millisecondo o orologio portato indietro: mai la versione di prima
    let future = "2999-12-31T23:59:59.999Z";
    assert_eq!(next_version(&d.conn, Some(future)).unwrap(), "3000-01-01T00:00:00.001Z");
    let mut v = next_version(&d.conn, None).unwrap();
    for _ in 0..200 {
        let next = next_version(&d.conn, Some(&v)).unwrap();
        assert!(next > v, "{next} dopo {v}");
        v = next;
    }
}

/// Dalla V14 non si torna indietro con lo stesso file (la versione vecchia dell'app lo
/// rifiuta): la via di ritorno è la copia messa da parte prima della migrazione.
#[test]
fn aggiornamento_a_v14_con_via_di_ritorno() {
    let dir = tmpdir();
    let path = dir.join("v13.db");
    let k = keys();
    let version = |p: &Path| -> usize {
        let c = Connection::open(p).unwrap();
        apply_key(&c, &k).unwrap();
        c.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap()
    };
    let allergy = AnamnesisFields { allergies: "Penicillina", ..Default::default() };
    let (pid, events) = {
        let mut conn = Connection::open(&path).unwrap();
        apply_key(&conn, &k).unwrap();
        conn.pragma_update_and_check(None, "journal_mode", "WAL", |_| Ok(())).unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        migrate_to(&mut conn, 13).unwrap();
        let d = Db { conn, audit_key: Zeroizing::new(*k.audit_key()), actor: "admin".into(), audit_mark: None };
        let pid = d.create_patient(&PatientFields::new("Mario", "Rossi", "1958-03-14", Some(CF))).unwrap();
        d.save_anamnesis(&pid, &allergy).unwrap();
        (pid, d.verify_audit_chain(None).unwrap())
    };
    let copy = pre_migration_path(&path, 13);

    // se la copia non si può fare la migrazione non parte, e l'archivio resta com'era
    let mut tmp = copy.as_os_str().to_owned();
    tmp.push(".tmp");
    std::fs::create_dir(&tmp).unwrap();
    assert!(Db::open(&path, &k, "admin").is_err());
    assert_eq!(version(&path), 13);
    std::fs::remove_dir(&tmp).unwrap();

    // aggiornato, e subito usato
    let d = Db::open(&path, &k, "admin").unwrap();
    let p = d.get_patient(&pid).unwrap();
    assert_eq!((p.last_name.as_str(), p.updated_at), ("Rossi", None));
    assert_eq!(d.get_anamnesis(&pid).unwrap().allergies, "Penicillina");
    d.update_patient_from(&pid, None, &PatientFields::new("Mario", "Rossi Nuovo", "1958-03-14", Some(CF))).unwrap();
    drop(d);
    assert_eq!(version(&path), MIGRATIONS.len());

    // la copia: cifrata, allo schema 13, integra, con i dati di prima dell'aggiornamento
    assert!(!std::fs::read(&copy).unwrap().starts_with(b"SQLite format 3"));
    assert_eq!(version(&copy), 13);
    {
        let c = Connection::open(&copy).unwrap();
        apply_key(&c, &k).unwrap();
        let ok: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0)).unwrap();
        assert_eq!(ok, "ok");
        let columns: i64 = c
            .query_row("SELECT count(*) FROM pragma_table_info('patients') WHERE name = 'updated_at'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(columns, 0, "è davvero lo schema che la versione vecchia conosce");
        let d = Db { conn: c, audit_key: Zeroizing::new(*k.audit_key()), actor: "admin".into(), audit_mark: None };
        assert_eq!(d.get_anamnesis(&pid).unwrap().allergies, "Penicillina");
        assert_eq!(d.verify_audit_chain(None).unwrap(), events, "registro intatto");
    }

    // rimessa al suo posto si lavora, e più avanti si può aggiornare di nuovo
    for suffix in ["-wal", "-shm"] {
        let mut side = path.as_os_str().to_owned();
        side.push(suffix);
        let _ = std::fs::remove_file(side);
    }
    std::fs::copy(&copy, &path).unwrap();
    let d = Db::open(&path, &k, "admin").unwrap();
    assert_eq!(d.get_patient(&pid).unwrap().last_name, "Rossi");
    d.update_patient(&pid, &PatientFields::new("Mario", "Rossi", "1958-03-14", Some(CF))).unwrap();
    drop(d);
    assert_eq!((version(&path), version(&copy)), (MIGRATIONS.len(), 13));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn import_riconosce_i_nomi_accentati_senza_distinguere_maiuscole() {
    let d = db();
    let id = patient(&d, "Nicolò", "D'Alò", "1980-05-12");
    let find = |first: &str, last: &str| d.find_patient_for_import(first, last, "1980-05-12", None).unwrap();
    assert!(matches!(find("NICOLÒ", "D'ALÒ"), PatientMatch::Active(x) if x == id));
    assert!(matches!(find("Nicolo", "D'Alò"), PatientMatch::None), "l'accento conta");
}

/// La V16 ricostruisce la tabella del registro: stesse righe, stessa catena, stessa protezione. E non
/// deve coprire un troncamento fatto prima dell'aggiornamento.
#[test]
fn v16_ricostruisce_il_registro_senza_perdere_nulla() {
    for truncated in [false, true] {
        let dir = tmpdir();
        let path = dir.join("v15.db");
        let k = keys();
        let mut conn = Connection::open(&path).unwrap();
        apply_key(&conn, &k).unwrap();
        migrate_to(&mut conn, 15).unwrap();
        let d = Db { conn, audit_key: Zeroizing::new(*k.audit_key()), actor: "admin".into(), audit_mark: None };
        for first in ["Mario", "Anna", "Luca"] {
            d.create_patient(&PatientFields::new(first, "Rossi", "1958-03-14", None)).unwrap();
        }
        assert!(d.log_audit("UNLOCK", None, None).is_err(), "prima della V16 l'azione non c'è");
        if truncated {
            d.conn.execute_batch("DROP TRIGGER audit_no_delete; DELETE FROM audit_log WHERE id = 3;
                CREATE TRIGGER audit_no_delete BEFORE DELETE ON audit_log BEGIN SELECT RAISE(ABORT, 'audit_log è append-only'); END;").unwrap();
        }
        let before = d.audit_entries(None, None).unwrap();
        drop(d);

        let d = Db::open(&path, &k, "admin").unwrap();
        assert_eq!(d.audit_entries(None, None).unwrap(), before);
        d.log_audit("UNLOCK", None, None).unwrap();
        assert_eq!(d.audit_entries(None, None).unwrap().last().unwrap().id, 4);
        assert_eq!(d.verify_audit_chain(None).is_err(), truncated, "il buco nella numerazione si vede ancora");
        assert!(d.log_audit("INVENTATA", None, None).is_err());
        assert!(d.conn.execute("UPDATE audit_log SET actor = 'x'", []).is_err());
        assert!(d.conn.execute("DELETE FROM audit_log", []).is_err());
        let index: i64 = d.conn.query_row("SELECT count(*) FROM sqlite_master WHERE name = 'audit_by_target' AND tbl_name = 'audit_log'", [], |r| r.get(0)).unwrap();
        assert_eq!(index, 1);
        drop(d);
        std::fs::remove_dir_all(dir).ok();
    }
}

/// La V18 ricostruisce di nuovo la tabella del registro: stesse righe, stessa catena, stessa protezione.
#[test]
fn v18_ricostruisce_il_registro_senza_perdere_nulla() {
    for truncated in [false, true] {
        let dir = tmpdir();
        let path = dir.join("v17.db");
        let k = keys();
        let mut conn = Connection::open(&path).unwrap();
        apply_key(&conn, &k).unwrap();
        migrate_to(&mut conn, 17).unwrap();
        let d = Db { conn, audit_key: Zeroizing::new(*k.audit_key()), actor: "admin".into(), audit_mark: None };
        for _ in 0..3 {
            d.log_audit("UNLOCK", None, None).unwrap();
        }
        assert!(d.log_audit("VIEW_LIST", None, None).is_err(), "prima della V18 l'azione non c'è");
        if truncated {
            d.conn.execute_batch("DROP TRIGGER audit_no_delete; DELETE FROM audit_log WHERE id = 3;
                CREATE TRIGGER audit_no_delete BEFORE DELETE ON audit_log BEGIN SELECT RAISE(ABORT, 'audit_log è append-only'); END;").unwrap();
        }
        let before = d.audit_entries(None, None).unwrap();
        drop(d);
        let d = Db::open(&path, &k, "admin").unwrap();
        assert_eq!(d.audit_entries(None, None).unwrap(), before);
        d.log_audit("VIEW_LIST", None, Some("patients=1")).unwrap();
        assert_eq!(d.audit_entries(None, None).unwrap().last().unwrap().id, 4);
        assert_eq!(d.verify_audit_chain(None).is_err(), truncated, "il buco nella numerazione si vede ancora");
        assert!(d.log_audit("INVENTATA", None, None).is_err());
        assert!(d.conn.execute("UPDATE audit_log SET actor = 'x'", []).is_err());
        assert!(d.conn.execute("DELETE FROM audit_log", []).is_err());
        let index: i64 = d.conn.query_row("SELECT count(*) FROM sqlite_master WHERE name = 'audit_by_target' AND tbl_name = 'audit_log'", [], |r| r.get(0)).unwrap();
        assert_eq!(index, 1);
        drop(d);
        std::fs::remove_dir_all(dir).ok();
    }
}
