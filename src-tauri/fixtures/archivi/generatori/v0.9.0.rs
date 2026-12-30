// Generatore dell'archivio di prova v0.9.0: va in fondo a src-tauri/src/db/tests.rs del tag v0.9.0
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
    let rossi = d
        .create_patient(&PatientFields {
            phone: Some("333 1234567"), email: Some("mario.rossi@example.com"), address: Some("Via Roma 1, Ancona"),
            sex: Some("M"), birth_place: Some("Ancona (AN)"), birth_place_code: Some("A271"),
            guardian: Some(GuardianFields {
                role: "amministratore", name: "Rossi Paola", fiscal_code: Some("RSSPLA55A41A271X"),
                phone: Some("071 123456"), email: Some("paola.rossi@example.com"),
            }),
            ..PatientFields::new("Mario", "Rossi", "1980-05-12", Some(CF))
        })
        .unwrap();
    d.touch_patient_opened(&rossi).unwrap();
    d.save_anamnesis(&rossi, &AnamnesisFields {
        allergies: "Penicillina", conditions: "Ipertensione", medications: "Ramipril", clinical_notes: "Ansioso",
    })
    .unwrap();
    let rx = fixture_doc(&d, &k, &out, &rossi, "panoramica.jpg", "Panoramica", "panoramica di Mario Rossi, 0.9");
    d.set_document_teeth(&rx, &[36, 46]).unwrap();
    d.add_note(&rossi, &NoteFields {
        visit_date: "2026-03-02", reason: "Otturazione", body: "Otturazione sul 46.",
        next_visit_date: Some("2026-09-01"), document_ids: &[rx.clone()], teeth: &[46],
    })
    .unwrap();
    d.add_note(&rossi, &NoteFields {
        visit_date: "2026-01-10", reason: "Prima visita", body: "", next_visit_date: None, document_ids: &[], teeth: &[],
    })
    .unwrap();
    d.set_tooth(&rossi, 38, &["carie"]).unwrap();
    d.set_tooth(&rossi, 46, &["otturazione"]).unwrap();
    let privacy = fixture_doc(&d, &k, &out, &rossi, "informativa.jpg", "Altro", "informativa firmata, 0.9");
    d.set_privacy(&rossi, Some("2026-01-10"), Some(&privacy)).unwrap();
    let old = fixture_doc(&d, &k, &out, &rossi, "consenso.jpg", "Consenso", "consenso cestinato, 0.9");
    d.soft_delete_document(&old).unwrap();
    let bianchi = d.create_patient(&PatientFields::new("Anna", "Bianchi", "1975-01-02", None)).unwrap();
    d.soft_delete_patient(&bianchi).unwrap();
    d.set_setting("trash_retention_days", Some("60")).unwrap();
    d.set_setting("trash_purge_password", Some("0")).unwrap();
    // agenda (V13): un appuntamento già passato e completato, uno annullato, uno senza scheda
    let seen = d
        .add_appointment(&AppointmentFields {
            patient_id: Some(&rossi), label: "", day: "2026-03-02", start_min: 540, duration_min: 45, reason: "Otturazione",
        })
        .unwrap();
    d.set_appointment_status(&seen.id, "completato").unwrap();
    let off = d
        .add_appointment(&AppointmentFields {
            patient_id: Some(&rossi), label: "", day: "2026-03-02", start_min: 900, duration_min: 30, reason: "Controllo",
        })
        .unwrap();
    d.set_appointment_status(&off.id, "annullato").unwrap();
    d.add_appointment(&AppointmentFields {
        patient_id: None, label: "Fornitore", day: "2026-03-02", start_min: 1410, duration_min: 30, reason: "",
    })
    .unwrap();
    fixture_close(d);
}
