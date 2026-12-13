// Generatore dell'archivio di prova v0.1.0: va in fondo a src-tauri/src/db/tests.rs del tag v0.1.0
// (vedi ../LEGGIMI.md). Non compilato qui.

// ── generatore dell'archivio di prova per i test di aggiornamento (aggiunto solo qui) ──
const FIXTURE_PASSWORD: &str = "archivio di prova";

fn fixture_out() -> PathBuf {
    let out = PathBuf::from(std::env::var("FIXTURE_OUT").expect("FIXTURE_OUT"));
    std::fs::create_dir_all(&out).unwrap();
    out
}

/// Cifra un documento vero accanto al database, come fa l'app, e lo registra.
fn fixture_doc(d: &Db, k: &Keys, out: &std::path::Path, patient_id: &str, name: &str, tag: &str, text: &str) -> String {
    let id = new_uuid();
    let enc = std::fs::File::create(out.join(format!("{id}.enc"))).unwrap();
    let info = crate::crypto::encrypt_stream(k.files_key(), &id, text.as_bytes(), enc).unwrap();
    d.add_document(&NewDocument {
        id: &id, patient_id, original_filename: name, mime_type: "image/jpeg",
        category_tag: tag, size_bytes: info.size_bytes, sha256: info.sha256,
    })
    .unwrap();
    id
}

/// Riporta tutto nel file principale: un solo `gestionale.db`, senza `-wal`.
fn fixture_close(d: Db) {
    d.conn().query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(())).unwrap();
    d.conn().pragma_update_and_check(None, "journal_mode", "DELETE", |_| Ok(())).unwrap();
    drop(d);
}

fn fixture_vault() -> (Keys, PathBuf, Db) {
    let out = fixture_out();
    let v = create_vault_with_params(FIXTURE_PASSWORD, KdfParams { m_kib: 8, t: 2, p: 1 }).unwrap();
    std::fs::write(out.join("vault.meta"), &v.meta_bytes).unwrap();
    let d = Db::create(&out.join("gestionale.db"), &v.keys, "admin").unwrap();
    (v.keys, out, d)
}

#[test]
#[ignore]
fn genera_archivio_di_prova() {
    let (k, out, d) = fixture_vault();
    let rossi = d.create_patient("Mario", "Rossi", "1980-05-12", Some(CF)).unwrap();
    d.log_audit("VIEW_PATIENT", Some(&rossi), None).unwrap();
    fixture_doc(&d, &k, &out, &rossi, "panoramica.jpg", "Panoramica", "panoramica di Mario Rossi, 0.1");
    let old = fixture_doc(&d, &k, &out, &rossi, "consenso.jpg", "Consenso", "consenso cestinato, 0.1");
    d.soft_delete_document(&old).unwrap();
    let bianchi = d.create_patient("Anna", "Bianchi", "1975-01-02", None).unwrap();
    d.soft_delete_patient(&bianchi).unwrap();
    fixture_close(d);
}
