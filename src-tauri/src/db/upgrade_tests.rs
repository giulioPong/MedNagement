//! Aggiornamento da archivi VERI delle versioni pubblicate.
//!
//! `src-tauri/fixtures/archivi/vX.Y.Z/` contiene un archivio creato dal codice di quella
//! release (non simulato): `vault.meta`, `gestionale.db` e i documenti `.enc`, con dati
//! inventati. Il generatore è un test aggiunto solo temporaneamente al tag della release (vedi
//! `fixtures/archivi/LEGGIMI.md`). Qui la versione attuale li sblocca con la password, li
//! migra e controlla che non si sia perso nulla: schede, anamnesi, diario, odontogramma,
//! documenti decifrabili, cestino, impostazioni e registro degli accessi.
//!
//! Ogni nuova release con una migrazione aggiunge la sua cartella e la sua riga in `RELEASES`.

use super::*;
use crate::crypto::{decrypt_to_vec, hex, unlock_vault};
use sha2::Digest;
use std::path::{Path, PathBuf};

const PASSWORD: &str = "archivio di prova";
const CF: &str = "RSSMRA80E12A944X";

/// Versione pubblicata, schema del suo database, e cosa sapeva già scrivere.
struct Release {
    tag: &'static str,
    schema: usize,
    /// recapiti, anamnesi e diario clinico (0.2)
    clinical: bool,
    /// odontogramma, denti, informativa, sesso e luogo di nascita (0.3)
    dental: bool,
    /// genitore, tutore o amministratore di sostegno (0.4)
    guardian: bool,
    /// appuntamenti (0.9)
    agenda: bool,
}

const RELEASES: &[Release] = &[
    Release { tag: "v0.1.0", schema: 2, clinical: false, dental: false, guardian: false, agenda: false },
    Release { tag: "v0.2.0", schema: 7, clinical: true, dental: false, guardian: false, agenda: false },
    Release { tag: "v0.3.0", schema: 10, clinical: true, dental: true, guardian: false, agenda: false },
    Release { tag: "v0.4.0", schema: 11, clinical: true, dental: true, guardian: true, agenda: false },
    Release { tag: "v0.7.0", schema: 12, clinical: true, dental: true, guardian: true, agenda: false },
    Release { tag: "v0.9.0", schema: 13, clinical: true, dental: true, guardian: true, agenda: true },
];

fn fixture_dir(tag: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures").join("archivi").join(tag)
}

/// Copia l'archivio in una cartella temporanea: i file nel repository non si toccano mai.
fn copy_fixture(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("gestionale-upgrade-{tag}-{}", new_uuid()));
    std::fs::create_dir_all(&dir).unwrap();
    for entry in std::fs::read_dir(fixture_dir(tag)).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_file() {
            std::fs::copy(entry.path(), dir.join(entry.file_name())).unwrap();
        }
    }
    dir
}

fn schema_of(path: &Path, keys: &Keys) -> usize {
    let c = Connection::open(path).unwrap();
    apply_key(&c, keys).unwrap();
    c.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap()
}

/// Il documento si decifra con la chiave dei file di oggi e il contenuto è quello di allora.
fn decrypt(dir: &Path, keys: &Keys, d: &DocumentRecord) -> String {
    let file = std::fs::File::open(dir.join(format!("{}.enc", d.id))).unwrap();
    let plain = decrypt_to_vec(keys.files_key(), &d.id, file, 1 << 20, d.size_bytes as usize).unwrap();
    assert_eq!(plain.len() as u64, d.size_bytes, "{}: dimensione", d.original_filename);
    assert_eq!(hex(&sha2::Sha256::digest(&plain[..])), d.sha256, "{}: SHA-256", d.original_filename);
    String::from_utf8(plain.to_vec()).unwrap()
}

fn find_rossi(d: &Db) -> String {
    let (list, total) = d.list_patients(PatientSort::Name, 10, 0).unwrap();
    assert_eq!(total, 1, "una sola scheda attiva: Bianchi è nel cestino");
    assert_eq!((list[0].last_name.as_str(), list[0].first_name.as_str()), ("Rossi", "Mario"));
    list[0].id.clone()
}

fn check_release(r: &Release) {
    let tag = r.tag;
    let dir = copy_fixture(tag);
    let db_path = dir.join("gestionale.db");

    // la password di allora apre ancora l'archivio
    let keys = unlock_vault(&std::fs::read(dir.join("vault.meta")).unwrap(), PASSWORD).unwrap();
    assert_eq!(schema_of(&db_path, &keys), r.schema, "{tag}: schema dell'archivio di prova");

    let d = Db::open(&db_path, &keys, "admin").unwrap();
    assert_eq!(d.schema_version().unwrap() as usize, MIGRATIONS.len(), "{tag}: migrato all'ultimo schema");
    assert!(pre_migration_path(&db_path, r.schema).exists(), "{tag}: copia prima della migrazione");
    let events = d.verify_audit_chain(None).unwrap();
    assert!(events > 0, "{tag}: registro degli accessi intatto");

    // ── anagrafica ──
    let rossi = find_rossi(&d);
    let p = d.get_patient(&rossi).unwrap();
    assert_eq!(p.birth_date, "1980-05-12");
    assert_eq!(p.fiscal_code.as_deref(), Some(CF));
    let guardian = r.guardian.then(|| Guardian {
        role: "amministratore".into(),
        name: "Rossi Paola".into(),
        fiscal_code: Some("RSSPLA55A41A271X".into()),
        phone: Some("071 123456".into()),
        email: Some("paola.rossi@example.com".into()),
    });
    assert_eq!(p.guardian, guardian, "{tag}: genitore o tutore (V11)");
    // l'indice di ricerca (ricostruito dalla V12) trova la scheda attiva e non quella nel cestino
    let found = d.search_patients("rossi", 10).unwrap();
    assert_eq!(found.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), vec![rossi.as_str()], "{tag}: ricerca");
    assert!(d.search_patients("bianchi", 10).unwrap().is_empty(), "{tag}: ricerca nel cestino");
    if r.clinical {
        assert_eq!(p.phone.as_deref(), Some("333 1234567"));
        assert_eq!(p.email.as_deref(), Some("mario.rossi@example.com"));
        assert_eq!(p.address.as_deref(), Some("Via Roma 1, Ancona"));
    } else {
        assert_eq!((p.phone, p.email, p.address), (None, None, None));
    }
    if r.dental {
        assert_eq!(
            (p.sex.as_deref(), p.birth_place.as_deref(), p.birth_place_code.as_deref()),
            (Some("M"), Some("Ancona (AN)"), Some("A271"))
        );
    } else {
        assert_eq!((p.sex, p.birth_place, p.birth_place_code), (None, None, None));
    }

    // ── anamnesi e diario clinico ──
    let a = d.get_anamnesis(&rossi).unwrap();
    let notes = d.list_notes(&rossi).unwrap();
    if r.clinical {
        assert_eq!(
            (a.allergies.as_str(), a.conditions.as_str(), a.medications.as_str(), a.clinical_notes.as_str()),
            ("Penicillina", "Ipertensione", "Ramipril", "Ansioso")
        );
        assert_eq!(notes.len(), 2, "{tag}: annotazioni del diario");
        let visit = notes.iter().find(|n| n.reason == "Otturazione").unwrap();
        assert_eq!((visit.visit_date.as_str(), visit.body.as_str()), ("2026-03-02", "Otturazione sul 46."));
        assert_eq!(visit.next_visit_date.as_deref(), Some("2026-09-01"));
        assert_eq!(visit.document_ids.len(), 1, "{tag}: documento collegato alla visita");
        assert_eq!(visit.teeth, if r.dental { vec![46] } else { vec![] });
    } else {
        assert_eq!(a.allergies, "");
        assert!(notes.is_empty());
    }

    // ── documenti: tutti si decifrano, quelli di allora hanno il contenuto di allora ──
    let docs = d.list_documents(&rossi, None).unwrap();
    let rx = docs.iter().find(|x| x.original_filename == "panoramica.jpg").unwrap();
    assert_eq!(rx.category_tag, "Panoramica");
    assert_eq!(decrypt(&dir, &keys, rx), format!("panoramica di Mario Rossi, {}", &tag[1..4]));
    assert_eq!(rx.teeth, if r.dental { vec![36, 46] } else { vec![] });
    if r.clinical {
        let visit = notes.iter().find(|n| n.reason == "Otturazione").unwrap();
        assert_eq!(visit.document_ids, vec![rx.id.clone()]);
    }
    for doc in &docs {
        decrypt(&dir, &keys, doc);
    }

    // ── odontogramma e informativa ──
    let chart = d.dental_chart(&rossi).unwrap();
    let privacy = d.privacy(&rossi).unwrap();
    if r.dental {
        let state = |t: u8| chart.iter().find(|s| s.tooth == t).map(|s| s.conditions.clone()).unwrap_or_default();
        assert_eq!(state(38), vec!["carie".to_string()]);
        assert_eq!(state(46), vec!["otturazione".to_string()]);
        assert_eq!(privacy.signed_on.as_deref(), Some("2026-01-10"));
        let signed = docs.iter().find(|x| Some(&x.id) == privacy.document_id.as_ref()).unwrap();
        assert_eq!(decrypt(&dir, &keys, signed), format!("informativa firmata, {}", &tag[1..4]));
    } else {
        assert!(chart.is_empty());
        assert_eq!((privacy.signed_on, privacy.document_id), (None, None));
    }

    // ── agenda ──
    let day = d.list_appointments("2026-03-02").unwrap();
    let day: Vec<_> = day
        .iter()
        .map(|a| (a.patient_id.as_deref(), a.name.as_str(), a.start_min, a.duration_min, a.reason.as_str(), a.status.as_str()))
        .collect();
    if r.agenda {
        assert_eq!(day, vec![
            (Some(rossi.as_str()), "Rossi Mario", 540, 45, "Otturazione", "completato"),
            (Some(rossi.as_str()), "Rossi Mario", 900, 30, "Controllo", "annullato"),
            (None, "Fornitore", 1410, 30, "", "fissato"),
        ], "{tag}: appuntamenti");
    } else {
        assert!(day.is_empty());
    }

    // ── riassunto dell'elenco ──
    let s = d.clinical_summary(&rossi).unwrap();
    assert_eq!(s.visits, if r.clinical { 2 } else { 0 });
    assert_eq!(s.allergies.as_deref(), if r.clinical { Some("Penicillina") } else { None });
    assert_eq!(s.to_treat, if r.dental { vec![38] } else { vec![] });

    // ── cestino: scheda e documento cestinati restano lì, e si ripristinano ──
    let trash = d.list_trash().unwrap();
    assert_eq!(trash.patients.len(), 1, "{tag}: scheda nel cestino");
    assert_eq!((trash.patients[0].last_name.as_str(), trash.patients[0].first_name.as_str()), ("Bianchi", "Anna"));
    assert_eq!(trash.documents.len(), 1, "{tag}: documento nel cestino");
    let old = &trash.documents[0].doc;
    assert_eq!(old.original_filename, "consenso.jpg");
    assert_eq!(decrypt(&dir, &keys, old), format!("consenso cestinato, {}", &tag[1..4]));
    d.restore_document(&old.id).unwrap();
    d.restore_patient(&trash.patients[0].id).unwrap();
    assert_eq!(d.list_patients(PatientSort::Name, 10, 0).unwrap().1, 2);

    // ── impostazioni ──
    // lo svuotamento automatico si imposta dalla 0.3 (la 0.1 aveva la chiave ma nessun comando)
    let retention = if r.dental { Some(60) } else { None };
    assert_eq!(d.trash_retention_days().unwrap(), retention, "{tag}: svuotamento automatico del cestino");
    assert_eq!(d.trash_purge_needs_password().unwrap(), !r.dental, "{tag}: password per svuotare");

    // ── l'archivio migrato si usa come uno nuovo, e il registro resta una catena sola ──
    let guardian = GuardianFields { role: "genitore", name: "Rossi Paola", fiscal_code: None, phone: None, email: None };
    let kid = d
        .create_patient(&PatientFields { guardian: Some(guardian), ..PatientFields::new("Luca", "Rossi", "2015-06-01", None) })
        .unwrap();
    assert_eq!(d.get_patient(&kid).unwrap().guardian.unwrap().name, "Rossi Paola");
    d.add_note(&rossi, &NoteFields {
        visit_date: "2026-11-30", reason: "Controllo", body: "", next_visit_date: None, document_ids: &[], teeth: &[11],
    })
    .unwrap();
    let after = d.verify_audit_chain(None).unwrap();
    assert!(after > events, "{tag}: le scritture nuove si agganciano al registro vecchio");
    drop(d);

    // riaprirlo non migra di nuovo
    let d = Db::open(&db_path, &keys, "admin").unwrap();
    assert_eq!(d.verify_audit_chain(None).unwrap(), after);
    drop(d);
    assert!(!pre_migration_path(&db_path, MIGRATIONS.len()).exists(), "{tag}: nessuna copia se non c'è nulla da migrare");

    // la copia di prima della migrazione è ancora l'archivio di allora, apribile dalla release di allora
    assert_eq!(schema_of(&pre_migration_path(&db_path, r.schema), &keys), r.schema);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn aggiornamento_da_v0_1_0() { check_release(&RELEASES[0]); }

#[test]
fn aggiornamento_da_v0_2_0() { check_release(&RELEASES[1]); }

#[test]
fn aggiornamento_da_v0_3_0() { check_release(&RELEASES[2]); }

#[test]
fn aggiornamento_da_v0_4_0() { check_release(&RELEASES[3]); }

#[test]
fn aggiornamento_da_v0_7_0() { check_release(&RELEASES[4]); }

#[test]
fn aggiornamento_da_v0_9_0() { check_release(&RELEASES[5]); }

/// Ogni release che ha cambiato lo schema ha il suo archivio di prova, e gli schemi crescono.
#[test]
fn archivi_di_prova_per_ogni_release() {
    for w in RELEASES.windows(2) {
        assert!(w[0].schema < w[1].schema);
    }
    for r in RELEASES {
        for f in ["vault.meta", "gestionale.db"] {
            assert!(fixture_dir(r.tag).join(f).is_file(), "{}: manca {f}", r.tag);
        }
    }
    assert!(RELEASES.last().unwrap().schema <= MIGRATIONS.len());
}
