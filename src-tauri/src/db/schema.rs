//! Schema SQL, migrazioni e categorie dei documenti.

use super::*;

pub(super) const MIGRATIONS: &[&str] =
    &[MIGRATION_V1, MIGRATION_V2, MIGRATION_V3, MIGRATION_V4, MIGRATION_V5, MIGRATION_V6, MIGRATION_V7, MIGRATION_V8, MIGRATION_V9, MIGRATION_V10, MIGRATION_V11, MIGRATION_V12, MIGRATION_V13, MIGRATION_V14, MIGRATION_V15, MIGRATION_V16, MIGRATION_V17, MIGRATION_V18];

/// MIGRATION_V1 è congelata: il test `migration_v1_congelata` fallisce se cambia. Un DB già
/// creato non la rieseguirebbe, quindi ogni modifica allo schema va in una MIGRATION_V2.
/// (Ricongelata una volta il 28/11/2026 per aggiungere UPDATE_DOCUMENT, quando l'app non era
/// ancora stata usata con dati reali: da qui in poi solo nuove migrazioni.)
/// L'hash è calcolato sul testo con a capo LF (Git su Windows può estrarlo in CRLF).
#[cfg(test)]
pub(super) const FROZEN_V1_SHA256: Option<&str> = Some("93cdd6bb6a844075d879909f932bee50ed34d9200845af5e0bc1b5fe0861a6b4");

/// Categorie dei documenti, nell'ordine mostrato nell'interfaccia: lo stesso di
/// `CATEGORY_TAGS` in `src/api/types.ts` (lo controlla un test). L'ordine si può cambiare
/// liberamente; nel registro va il codice di `category_code`.
pub const CATEGORY_TAGS: [&str; 10] = [
    "Panoramica",
    "Endorale",
    "Scan 3D",
    "Foto",
    "Consenso",
    "Preventivo",
    "Certificato",
    "Referto",
    "Documenti cartacei",
    "Altro",
];

/// Codice stabile di una categoria nel registro degli accessi (UPDATE_DOCUMENT `from`/`to`:
/// i dettagli dell'audit ammettono solo cifre e ID). I codici già usati NON SI CAMBIANO: una
/// categoria nuova prende il primo libero.
pub fn category_code(tag: &str) -> Option<u8> {
    Some(match tag {
        "Panoramica" => 0,
        "Endorale" => 1,
        "Scan 3D" => 2,
        "Consenso" => 3,
        "Preventivo" => 4,
        "Altro" => 5,
        "Foto" => 6,
        "Documenti cartacei" => 7,
        "Certificato" => 8,
        "Referto" => 9,
        _ => return None,
    })
}

pub(super) const MIGRATION_V1: &str = r#"
-- ───────── PAZIENTI ─────────
CREATE TABLE patients (
    id           TEXT PRIMARY KEY NOT NULL CHECK (id GLOB
        '[0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f]-[0-9a-f][0-9a-f][0-9a-f][0-9a-f]-[0-9a-f][0-9a-f][0-9a-f][0-9a-f]-[0-9a-f][0-9a-f][0-9a-f][0-9a-f]-[0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f]'),
    first_name   TEXT NOT NULL CHECK (length(trim(first_name)) > 0),
    last_name    TEXT NOT NULL CHECK (length(trim(last_name)) > 0),
    -- Data reale del calendario (rifiuta 30 febbraio, 29/02 di anni non bisestili,
    -- 1900-02-29...). ATTENZIONE: `date('2023-02-30')` da sola restituisce la stringa
    -- invariata (SQLite controlla solo giorno <= 31); il modificatore '+0 days' forza il
    -- ricalcolo e normalizza (-> 2023-03-02), così il confronto la scarta.
    -- `IS NOT NULL` è indispensabile: un CHECK che vale NULL passa.
    -- "Non nel futuro" si controlla in Rust (dipenderebbe dall'orologio).
    birth_date   TEXT NOT NULL CHECK (
        date(birth_date, '+0 days') IS NOT NULL AND date(birth_date, '+0 days') = birth_date
        AND birth_date >= '1900-01-01'),
    fiscal_code  TEXT CHECK (
        fiscal_code IS NULL
        OR (length(fiscal_code) = 16 AND fiscal_code = upper(fiscal_code))
    ),
    notes        TEXT NOT NULL DEFAULT '',
    created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    deleted_at   TEXT
);
CREATE INDEX idx_patients_deleted ON patients(deleted_at);
CREATE INDEX idx_patients_name_birth ON patients(last_name, first_name, birth_date);
CREATE UNIQUE INDEX idx_patients_cf ON patients(fiscal_code)
    WHERE fiscal_code IS NOT NULL AND deleted_at IS NULL;

-- ───────── FTS5 (external content, tokenizer trigram) ─────────
CREATE VIRTUAL TABLE patients_fts USING fts5(
    first_name, last_name, fiscal_code,
    content='patients', content_rowid='rowid',
    tokenize='trigram'
);

CREATE TRIGGER patients_ai AFTER INSERT ON patients BEGIN
    INSERT INTO patients_fts(rowid, first_name, last_name, fiscal_code)
    VALUES (new.rowid, new.first_name, new.last_name, COALESCE(new.fiscal_code,''));
END;

CREATE TRIGGER patients_ad AFTER DELETE ON patients BEGIN
    INSERT INTO patients_fts(patients_fts, rowid, first_name, last_name, fiscal_code)
    VALUES ('delete', old.rowid, old.first_name, old.last_name, COALESCE(old.fiscal_code,''));
END;

CREATE TRIGGER patients_au AFTER UPDATE OF first_name, last_name, fiscal_code ON patients BEGIN
    INSERT INTO patients_fts(patients_fts, rowid, first_name, last_name, fiscal_code)
    VALUES ('delete', old.rowid, old.first_name, old.last_name, COALESCE(old.fiscal_code,''));
    INSERT INTO patients_fts(rowid, first_name, last_name, fiscal_code)
    VALUES (new.rowid, new.first_name, new.last_name, COALESCE(new.fiscal_code,''));
END;

-- ───────── DOCUMENTI ─────────
-- Salt e nonce NON stanno qui: sono nell'header del file .enc (unica fonte di verità).
CREATE TABLE documents (
    id                TEXT PRIMARY KEY NOT NULL CHECK (id GLOB
        '[0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f]-[0-9a-f][0-9a-f][0-9a-f][0-9a-f]-[0-9a-f][0-9a-f][0-9a-f][0-9a-f]-[0-9a-f][0-9a-f][0-9a-f][0-9a-f]-[0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f]'),
    patient_id        TEXT NOT NULL REFERENCES patients(id) ON DELETE RESTRICT,
    original_filename TEXT NOT NULL CHECK (length(trim(original_filename)) > 0),
    mime_type         TEXT NOT NULL,
    category_tag      TEXT NOT NULL DEFAULT 'Altro'
        CHECK (category_tag IN ('Panoramica','Endorale','Scan 3D','Consenso','Preventivo','Altro')),
    -- Sempre "<id>.enc": niente percorsi arbitrari, quindi niente path traversal.
    encrypted_path    TEXT NOT NULL CHECK (encrypted_path = id || '.enc'),
    size_bytes        INTEGER NOT NULL CHECK (size_bytes >= 0),     -- file in chiaro
    sha256            TEXT NOT NULL CHECK (length(sha256) = 64 AND sha256 NOT GLOB '*[^0-9a-f]*'),
    created_at        TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    deleted_at        TEXT,
    -- 1 = cestinato insieme al paziente (il ripristino del paziente lo riporta indietro);
    -- 0 = cestinato singolarmente (resta nel cestino anche dopo il ripristino del paziente).
    trashed_with_patient INTEGER NOT NULL DEFAULT 0
        CHECK (trashed_with_patient IN (0,1) AND (trashed_with_patient = 0 OR deleted_at IS NOT NULL))
);
CREATE INDEX idx_documents_patient ON documents(patient_id, deleted_at, created_at);

-- ───────── AUDIT LOG (append-only + catena HMAC) ─────────
-- row_hash = HMAC-SHA256(chiave audit, id | campi con lunghezza | prev_hash).
-- I trigger bloccano UPDATE/DELETE da codice; la catena rende visibili le
-- modifiche fatte aggirando i trigger (vedi verify_audit_chain).
-- details: solo ID e conteggi, mai nomi o dati clinici (verificato in audit_append).
-- Così il diritto all'oblio sull'anagrafica non tocca il log, che resta valido.
CREATE TABLE audit_log (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    timestamp  TEXT NOT NULL,
    actor      TEXT NOT NULL DEFAULT 'admin',
    action     TEXT NOT NULL CHECK (action IN (
        'CREATE_PATIENT','UPDATE_PATIENT','VIEW_PATIENT','DELETE_PATIENT','RESTORE_PATIENT','PURGE_PATIENT',
        'UPLOAD_FILE','OPEN_FILE','EXPORT_ZIP','DELETE_FILE','RESTORE_FILE','PURGE_FILE','REASSIGN_DOCUMENT',
        'CHANGE_PASSWORD','EXPORT_AUDIT','UPDATE_DOCUMENT')),
    target_id  TEXT,
    details    TEXT,
    prev_hash  TEXT NOT NULL CHECK (length(prev_hash) = 64 AND prev_hash NOT GLOB '*[^0-9a-f]*'),
    row_hash   TEXT NOT NULL CHECK (length(row_hash) = 64 AND row_hash NOT GLOB '*[^0-9a-f]*')
);
CREATE TRIGGER audit_no_update BEFORE UPDATE ON audit_log
BEGIN SELECT RAISE(ABORT, 'audit_log è append-only'); END;
CREATE TRIGGER audit_no_delete BEFORE DELETE ON audit_log
BEGIN SELECT RAISE(ABORT, 'audit_log è append-only'); END;
"#;

/// V2: impostazioni dell'archivio che devono stare nel database cifrato (non in un file in
/// chiaro modificabile da chiunque abbia accesso alla cartella), es. la conservazione del
/// cestino. Valori come testo; le chiavi ammesse le controlla `Db::set_setting`.
pub(super) const MIGRATION_V2: &str = r#"
CREATE TABLE settings (
    key   TEXT PRIMARY KEY NOT NULL CHECK (length(key) BETWEEN 1 AND 64),
    value TEXT NOT NULL CHECK (length(value) <= 1024)
);
"#;

/// V3: recapiti del paziente, facoltativi. I vincoli qui sono una rete di sicurezza: il
/// controllo vero (cifre del telefono, forma dell'email) lo fa `normalize_contacts`.
pub(super) const MIGRATION_V3: &str = r#"
ALTER TABLE patients ADD COLUMN phone TEXT
    CHECK (phone IS NULL OR length(phone) BETWEEN 6 AND 30);
ALTER TABLE patients ADD COLUMN email TEXT
    CHECK (email IS NULL OR (length(email) BETWEEN 3 AND 254 AND email LIKE '%_@_%'));
"#;

/// V4: note veloci della scheda, con data. Si cancellano insieme al paziente (purge).
pub(super) const MIGRATION_V4: &str = r#"
CREATE TABLE patient_notes (
    id          TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    patient_id  TEXT NOT NULL REFERENCES patients(id) ON DELETE CASCADE,
    body        TEXT NOT NULL CHECK (length(trim(body)) > 0 AND length(body) <= 5000),
    created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    updated_at  TEXT
);
CREATE INDEX patient_notes_by_patient ON patient_notes(patient_id, created_at);
"#;

/// V5: indirizzo del paziente e due categorie nuove (Foto, Documenti cartacei). Le categorie
/// stanno in un CHECK della tabella `documents` (V1) che SQLite non sa modificare: la tabella
/// si ricostruisce identica, cambiando solo quel vincolo, e si copia tutto. Nessuna tabella
/// fa riferimento a `documents`, quindi l'operazione è sicura anche con le foreign key attive.
pub(super) const MIGRATION_V5: &str = r#"
ALTER TABLE patients ADD COLUMN address TEXT
    CHECK (address IS NULL OR length(address) BETWEEN 3 AND 300);

CREATE TABLE documents_v5 (
    id                TEXT PRIMARY KEY NOT NULL CHECK (id GLOB
        '[0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f]-[0-9a-f][0-9a-f][0-9a-f][0-9a-f]-[0-9a-f][0-9a-f][0-9a-f][0-9a-f]-[0-9a-f][0-9a-f][0-9a-f][0-9a-f]-[0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f]'),
    patient_id        TEXT NOT NULL REFERENCES patients(id) ON DELETE RESTRICT,
    original_filename TEXT NOT NULL CHECK (length(trim(original_filename)) > 0),
    mime_type         TEXT NOT NULL,
    category_tag      TEXT NOT NULL DEFAULT 'Altro'
        CHECK (category_tag IN ('Panoramica','Endorale','Scan 3D','Consenso','Preventivo','Altro',
                                'Foto','Documenti cartacei')),
    encrypted_path    TEXT NOT NULL CHECK (encrypted_path = id || '.enc'),
    size_bytes        INTEGER NOT NULL CHECK (size_bytes >= 0),
    sha256            TEXT NOT NULL CHECK (length(sha256) = 64 AND sha256 NOT GLOB '*[^0-9a-f]*'),
    created_at        TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    deleted_at        TEXT,
    trashed_with_patient INTEGER NOT NULL DEFAULT 0
        CHECK (trashed_with_patient IN (0,1) AND (trashed_with_patient = 0 OR deleted_at IS NOT NULL))
);
INSERT INTO documents_v5 (id, patient_id, original_filename, mime_type, category_tag, encrypted_path,
                          size_bytes, sha256, created_at, deleted_at, trashed_with_patient)
    SELECT id, patient_id, original_filename, mime_type, category_tag, encrypted_path,
           size_bytes, sha256, created_at, deleted_at, trashed_with_patient
    FROM documents;
DROP TABLE documents;
ALTER TABLE documents_v5 RENAME TO documents;
CREATE INDEX idx_documents_patient ON documents(patient_id, deleted_at, created_at);
"#;

/// V6: ultima apertura di ogni scheda in una tabella piccola, invece di ricavarla a ogni
/// elenco raggruppando tutte le righe VIEW_PATIENT del registro (che cresce per anni). Si
/// riempie una volta dal registro esistente; poi la aggiorna l'apertura della scheda.
pub(super) const MIGRATION_V6: &str = r#"
CREATE TABLE patient_opened (
    patient_id TEXT PRIMARY KEY NOT NULL REFERENCES patients(id) ON DELETE CASCADE,
    opened_at  TEXT NOT NULL
) WITHOUT ROWID;
INSERT INTO patient_opened (patient_id, opened_at)
    SELECT a.target_id, max(a.timestamp) FROM audit_log a
    WHERE a.action = 'VIEW_PATIENT' AND a.target_id IN (SELECT id FROM patients)
    GROUP BY a.target_id;
CREATE INDEX patient_opened_at ON patient_opened(opened_at);
"#;

/// V7 (0.2.0): anamnesi, visite nel diario clinico, documenti collegati alle visite, categorie
/// Certificato e Referto.
/// - `patient_anamnesis` 1:1 con il paziente; le "Note" della scheda (`patients.notes`)
///   diventano le note cliniche dell'anamnesi e la colonna sparisce: un solo posto.
/// - `patient_notes` si ricostruisce con data della visita (per le annotazioni già scritte:
///   il giorno in cui sono state scritte), motivo e richiamo facoltativi.
/// - `documents` si ricostruisce per le due categorie nuove, come nella V5.
/// - `note_documents` collega visite e documenti. Si crea DOPO le ricostruzioni. ATTENZIONE
///   per le migrazioni future: da qui `documents` e `patient_notes` sono referenziate, e con
///   le foreign key attive un loro `DROP TABLE` cancellerebbe tutti i collegamenti (ON DELETE
///   CASCADE): una nuova ricostruzione va fatta salvando e rimettendo `note_documents`.
pub(super) const MIGRATION_V7: &str = r#"
CREATE TABLE patient_anamnesis (
    patient_id     TEXT PRIMARY KEY NOT NULL REFERENCES patients(id) ON DELETE CASCADE,
    allergies      TEXT NOT NULL DEFAULT '' CHECK (length(allergies) <= 2000),
    conditions     TEXT NOT NULL DEFAULT '' CHECK (length(conditions) <= 2000),
    medications    TEXT NOT NULL DEFAULT '' CHECK (length(medications) <= 2000),
    clinical_notes TEXT NOT NULL DEFAULT '' CHECK (length(clinical_notes) <= 10000),
    updated_at     TEXT
) WITHOUT ROWID;
INSERT INTO patient_anamnesis (patient_id, clinical_notes)
    SELECT id, trim(notes) FROM patients WHERE length(trim(notes)) > 0;
ALTER TABLE patients DROP COLUMN notes;

CREATE TABLE patient_notes_v7 (
    id              TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    patient_id      TEXT NOT NULL REFERENCES patients(id) ON DELETE CASCADE,
    visit_date      TEXT NOT NULL CHECK (
        date(visit_date, '+0 days') IS NOT NULL AND date(visit_date, '+0 days') = visit_date
        AND visit_date >= '1900-01-01'),
    reason          TEXT NOT NULL DEFAULT '' CHECK (length(reason) <= 200),
    body            TEXT NOT NULL DEFAULT '' CHECK (length(body) <= 5000),
    next_visit_date TEXT CHECK (next_visit_date IS NULL OR (
        date(next_visit_date, '+0 days') IS NOT NULL AND date(next_visit_date, '+0 days') = next_visit_date
        AND next_visit_date > visit_date)),
    created_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    updated_at      TEXT,
    CHECK (length(trim(body)) > 0 OR length(trim(reason)) > 0)
);
INSERT INTO patient_notes_v7 (id, patient_id, visit_date, body, created_at, updated_at)
    SELECT id, patient_id, date(created_at, 'localtime'), body, created_at, updated_at FROM patient_notes;
DROP TABLE patient_notes;
ALTER TABLE patient_notes_v7 RENAME TO patient_notes;
CREATE INDEX patient_notes_by_patient ON patient_notes(patient_id, visit_date, created_at);
CREATE INDEX patient_notes_next_visit ON patient_notes(next_visit_date) WHERE next_visit_date IS NOT NULL;

CREATE TABLE documents_v7 (
    id                TEXT PRIMARY KEY NOT NULL CHECK (id GLOB
        '[0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f]-[0-9a-f][0-9a-f][0-9a-f][0-9a-f]-[0-9a-f][0-9a-f][0-9a-f][0-9a-f]-[0-9a-f][0-9a-f][0-9a-f][0-9a-f]-[0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f]'),
    patient_id        TEXT NOT NULL REFERENCES patients(id) ON DELETE RESTRICT,
    original_filename TEXT NOT NULL CHECK (length(trim(original_filename)) > 0),
    mime_type         TEXT NOT NULL,
    category_tag      TEXT NOT NULL DEFAULT 'Altro'
        CHECK (category_tag IN ('Panoramica','Endorale','Scan 3D','Consenso','Preventivo','Altro',
                                'Foto','Documenti cartacei','Certificato','Referto')),
    encrypted_path    TEXT NOT NULL CHECK (encrypted_path = id || '.enc'),
    size_bytes        INTEGER NOT NULL CHECK (size_bytes >= 0),
    sha256            TEXT NOT NULL CHECK (length(sha256) = 64 AND sha256 NOT GLOB '*[^0-9a-f]*'),
    created_at        TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    deleted_at        TEXT,
    trashed_with_patient INTEGER NOT NULL DEFAULT 0
        CHECK (trashed_with_patient IN (0,1) AND (trashed_with_patient = 0 OR deleted_at IS NOT NULL))
);
INSERT INTO documents_v7 (id, patient_id, original_filename, mime_type, category_tag, encrypted_path,
                          size_bytes, sha256, created_at, deleted_at, trashed_with_patient)
    SELECT id, patient_id, original_filename, mime_type, category_tag, encrypted_path,
           size_bytes, sha256, created_at, deleted_at, trashed_with_patient
    FROM documents;
DROP TABLE documents;
ALTER TABLE documents_v7 RENAME TO documents;
CREATE INDEX idx_documents_patient ON documents(patient_id, deleted_at, created_at);

CREATE TABLE note_documents (
    note_id     TEXT NOT NULL REFERENCES patient_notes(id) ON DELETE CASCADE,
    document_id TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    PRIMARY KEY (note_id, document_id)
) WITHOUT ROWID;
CREATE INDEX note_documents_by_document ON note_documents(document_id);
"#;

/// V8: odontogramma, denti di visite e documenti, informativa privacy firmata. Solo tabelle e
/// colonne nuove: nessuna ricostruzione. Da qui anche `patients` fa riferimento a `documents`
/// (`privacy_document_id`, che torna vuoto se il documento viene eliminato definitivamente).
pub(super) const MIGRATION_V8: &str = r#"
CREATE TABLE tooth_conditions (
    patient_id TEXT NOT NULL REFERENCES patients(id) ON DELETE CASCADE,
    tooth      INTEGER NOT NULL CHECK (
        tooth BETWEEN 11 AND 18 OR tooth BETWEEN 21 AND 28 OR tooth BETWEEN 31 AND 38 OR tooth BETWEEN 41 AND 48
        OR tooth BETWEEN 51 AND 55 OR tooth BETWEEN 61 AND 65 OR tooth BETWEEN 71 AND 75 OR tooth BETWEEN 81 AND 85),
    condition  TEXT NOT NULL CHECK (condition IN
        ('carie','otturazione','devitalizzato','corona','ponte','impianto','da_estrarre','mancante')),
    PRIMARY KEY (patient_id, tooth, condition)
) WITHOUT ROWID;
ALTER TABLE patient_notes ADD COLUMN teeth TEXT NOT NULL DEFAULT '' CHECK (length(teeth) <= 200);
ALTER TABLE documents ADD COLUMN teeth TEXT NOT NULL DEFAULT '' CHECK (length(teeth) <= 200);
ALTER TABLE patients ADD COLUMN privacy_signed_on TEXT CHECK (
    privacy_signed_on IS NULL OR date(privacy_signed_on, '+0 days') = privacy_signed_on);
ALTER TABLE patients ADD COLUMN privacy_document_id TEXT REFERENCES documents(id) ON DELETE SET NULL;
"#;

pub(super) fn migrate(conn: &mut Connection) -> Result<()> {
    migrate_to(conn, MIGRATIONS.len())
}

/// Applica le migrazioni mancanti fino alla versione `target` (i test partono da una V1).
pub(super) fn migrate_to(conn: &mut Connection, target: usize) -> Result<()> {
    let current: usize = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if current > MIGRATIONS.len() {
        // database scritto da una versione più nuova dell'app: non si tocca
        return Err(DbError::InvalidState("Archivio creato da una versione più recente dell'app: aggiorna MedNagement."));
    }
    for (i, sql) in MIGRATIONS.iter().enumerate().take(target).skip(current) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", (i + 1) as i64)?;
        tx.commit()?;
    }
    Ok(())
}

/// V9: sesso e luogo di nascita, facoltativi (servono al calcolo del codice fiscale e restano
/// nella scheda). `birth_place` è il nome scritto ("Roma (RM)", "Germania"), `birth_place_code`
/// il codice catastale del comune o dello stato estero (`H501`, `Z112`). Solo colonne nuove.
pub(super) const MIGRATION_V9: &str = r#"
ALTER TABLE patients ADD COLUMN sex TEXT CHECK (sex IS NULL OR sex IN ('M','F'));
ALTER TABLE patients ADD COLUMN birth_place TEXT CHECK (birth_place IS NULL OR length(birth_place) BETWEEN 1 AND 100);
ALTER TABLE patients ADD COLUMN birth_place_code TEXT CHECK (
    birth_place_code IS NULL OR (length(birth_place_code) = 4 AND birth_place_code GLOB '[A-Z][0-9][0-9][0-9]'));
"#;

/// V10: indice del registro per elemento, così "ultima modifica" della scheda
/// (`Db::patient_last_change`) resta immediata anche con anni di registro. Solo un indice:
/// il registro (append-only, a catena) non cambia.
pub(super) const MIGRATION_V10: &str = r#"
CREATE INDEX audit_by_target ON audit_log(target_id, timestamp);
"#;

/// V11: genitore o tutore legale (per i minori) o amministratore di sostegno, facoltativo.
/// Un solo referente per scheda: chi firma consensi e informativa per il paziente. Il nome c'è
/// sempre se c'è il resto (lo controlla anche Rust). Solo colonne nuove.
pub(super) const MIGRATION_V11: &str = r#"
ALTER TABLE patients ADD COLUMN guardian_role TEXT CHECK (
    guardian_role IS NULL OR guardian_role IN ('genitore', 'tutore', 'amministratore'));
ALTER TABLE patients ADD COLUMN guardian_name TEXT CHECK (
    guardian_name IS NULL OR length(guardian_name) BETWEEN 1 AND 200);
ALTER TABLE patients ADD COLUMN guardian_fiscal_code TEXT CHECK (
    guardian_fiscal_code IS NULL OR (length(guardian_fiscal_code) = 16 AND guardian_fiscal_code NOT GLOB '*[^0-9A-Z]*'));
ALTER TABLE patients ADD COLUMN guardian_phone TEXT CHECK (guardian_phone IS NULL OR length(guardian_phone) <= 30);
ALTER TABLE patients ADD COLUMN guardian_email TEXT CHECK (guardian_email IS NULL OR length(guardian_email) <= 254);
"#;

/// V12: eliminazione definitiva senza residui e ordinamento per nome su indice.
/// - `secure-delete` di FTS5 toglie davvero i termini dall'indice di ricerca quando una scheda
///   viene eliminata, invece di aggiungere un segno di cancellazione che lascia i trigrammi di
///   nome e codice fiscale nei segmenti vecchi fino alla prossima fusione. È un'impostazione
///   salvata nell'indice; `rebuild` lo ricostruisce dalla tabella `patients` e porta via i
///   residui delle eliminazioni già fatte.
/// - L'elenco ordinato per nome (`PatientSort::Name`) usa `COLLATE NOCASE`: con un indice
///   uguale (preceduto da `deleted_at`, che l'elenco filtra con `IS NULL`) niente ordinamento
///   di tutta la tabella a ogni pagina.
pub(super) const MIGRATION_V12: &str = r#"
INSERT INTO patients_fts(patients_fts, rank) VALUES ('secure-delete', 1);
INSERT INTO patients_fts(patients_fts) VALUES ('rebuild');
CREATE INDEX idx_patients_name_nocase ON patients(
    deleted_at, last_name COLLATE NOCASE, first_name COLLATE NOCASE, id);
"#;

/// V13: agenda. Un appuntamento è di un paziente (`patient_id`) o senza scheda (`label`, testo
/// libero), mai tutti e due. Orario in minuti dalla mezzanotte, ora locale dello studio. Si
/// cancella con il paziente (purge). Solo una tabella nuova.
pub(super) const MIGRATION_V13: &str = r#"
CREATE TABLE appointments (
    id           TEXT PRIMARY KEY NOT NULL CHECK (length(id) = 36),
    patient_id   TEXT REFERENCES patients(id) ON DELETE CASCADE,
    label        TEXT NOT NULL DEFAULT '' CHECK (length(label) <= 200),
    day          TEXT NOT NULL CHECK (
        date(day, '+0 days') IS NOT NULL AND date(day, '+0 days') = day AND day >= '1900-01-01'),
    start_min    INTEGER NOT NULL CHECK (start_min BETWEEN 0 AND 1439),
    duration_min INTEGER NOT NULL CHECK (duration_min BETWEEN 5 AND 720),
    reason       TEXT NOT NULL DEFAULT '' CHECK (length(reason) <= 200),
    status       TEXT NOT NULL DEFAULT 'fissato' CHECK (status IN ('fissato','completato','annullato','assente')),
    created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    CHECK (start_min + duration_min <= 1440),
    CHECK ((patient_id IS NULL) = (length(trim(label)) > 0))
);
CREATE INDEX appointments_by_day ON appointments(day, start_min);
CREATE INDEX appointments_by_patient ON appointments(patient_id, day) WHERE patient_id IS NOT NULL;
"#;

/// V14: versione dei dati della scheda (nome, nascita, recapiti, tutore), `NULL` se mai
/// modificati. Chi salva dice da quale versione è partito: se nel frattempo un altro (PC o
/// telefono) ha cambiato la scheda, il salvataggio è rifiutato. Solo una colonna nuova.
pub(super) const MIGRATION_V14: &str = r#"
ALTER TABLE patients ADD COLUMN updated_at TEXT;
"#;

/// V15: orientamento scelto nel visualizzatore per un'immagine, in gradi in senso orario. Il file
/// cifrato resta com'è: cambia solo come lo si mostra e lo si stampa.
pub(super) const MIGRATION_V15: &str = r#"
ALTER TABLE documents ADD COLUMN rotation INTEGER NOT NULL DEFAULT 0 CHECK (rotation IN (0, 90, 180, 270));
"#;

/// V16: il registro accetta anche sblocchi, password errate, impostazioni di sicurezza e ripristini.
/// L'elenco delle azioni è in un CHECK, quindi la tabella si ricostruisce: le righe si copiano
/// identiche (la catena HMAC resta valida) e il contatore resta quello di prima, che può essere più
/// avanti dell'ultima riga: è così che si scopre un troncamento.
pub(super) const MIGRATION_V16: &str = r#"
CREATE TABLE audit_log_v16 (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    timestamp  TEXT NOT NULL,
    actor      TEXT NOT NULL DEFAULT 'admin',
    action     TEXT NOT NULL CHECK (action IN (
        'CREATE_PATIENT','UPDATE_PATIENT','VIEW_PATIENT','DELETE_PATIENT','RESTORE_PATIENT','PURGE_PATIENT',
        'UPLOAD_FILE','OPEN_FILE','EXPORT_ZIP','DELETE_FILE','RESTORE_FILE','PURGE_FILE','REASSIGN_DOCUMENT',
        'CHANGE_PASSWORD','EXPORT_AUDIT','UPDATE_DOCUMENT',
        'UNLOCK','PASSWORD_FAILED','UPDATE_SETTINGS','RESTORE_ARCHIVE')),
    target_id  TEXT,
    details    TEXT,
    prev_hash  TEXT NOT NULL CHECK (length(prev_hash) = 64 AND prev_hash NOT GLOB '*[^0-9a-f]*'),
    row_hash   TEXT NOT NULL CHECK (length(row_hash) = 64 AND row_hash NOT GLOB '*[^0-9a-f]*')
);
INSERT INTO audit_log_v16 (id, timestamp, actor, action, target_id, details, prev_hash, row_hash)
    SELECT id, timestamp, actor, action, target_id, details, prev_hash, row_hash FROM audit_log ORDER BY id;
DELETE FROM sqlite_sequence WHERE name = 'audit_log_v16';
INSERT INTO sqlite_sequence (name, seq) SELECT 'audit_log_v16', seq FROM sqlite_sequence WHERE name = 'audit_log';
DROP TRIGGER audit_no_update;
DROP TRIGGER audit_no_delete;
DROP TABLE audit_log;
ALTER TABLE audit_log_v16 RENAME TO audit_log;
CREATE INDEX audit_by_target ON audit_log(target_id, timestamp);
CREATE TRIGGER audit_no_update BEFORE UPDATE ON audit_log
BEGIN SELECT RAISE(ABORT, 'audit_log è append-only'); END;
CREATE TRIGGER audit_no_delete BEFORE DELETE ON audit_log
BEGIN SELECT RAISE(ABORT, 'audit_log è append-only'); END;
"#;

/// V17: nuova chiave principale. `key_ring` ha le chiavi dell'archivio di prima che servono ancora
/// (vedi `crypto::KeyRing`), in esadecimale: la tabella è cifrata con la chiave nuova come tutto il
/// database. `rekey_job` e `rekey_pending` sono il punto a cui è arrivata la ricifratura dei documenti,
/// che si può fermare e riprendere. Solo tabelle nuove.
pub(super) const MIGRATION_V17: &str = r#"
CREATE TABLE key_ring (
    id    INTEGER PRIMARY KEY,
    kind  TEXT NOT NULL CHECK (kind IN ('audit','archive_id','files')),
    value TEXT NOT NULL CHECK (length(value) IN (32, 64) AND value NOT GLOB '*[^0-9a-f]*')
);
CREATE TABLE rekey_job (
    id          INTEGER PRIMARY KEY CHECK (id = 1),
    total_files INTEGER NOT NULL,
    total_bytes INTEGER NOT NULL,
    paused      INTEGER NOT NULL DEFAULT 0 CHECK (paused IN (0,1)),
    finished_at TEXT
);
-- name: percorso dentro vault/ ("<id>.enc" o "quarantine/<nome>.enc"); problem: perché è rimasto com'era
CREATE TABLE rekey_pending (
    name    TEXT PRIMARY KEY NOT NULL,
    bytes   INTEGER NOT NULL CHECK (bytes >= 0),
    problem TEXT CHECK (problem IN ('missing','corrupted','unreadable'))
);
"#;

/// V18: il registro accetta anche gli elenchi aperti e l'avviso che mancano righe presenti nel backup.
/// Stessa ricostruzione della V16.
pub(super) const MIGRATION_V18: &str = r#"
CREATE TABLE audit_log_v18 (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    timestamp  TEXT NOT NULL,
    actor      TEXT NOT NULL DEFAULT 'admin',
    action     TEXT NOT NULL CHECK (action IN (
        'CREATE_PATIENT','UPDATE_PATIENT','VIEW_PATIENT','DELETE_PATIENT','RESTORE_PATIENT','PURGE_PATIENT',
        'UPLOAD_FILE','OPEN_FILE','EXPORT_ZIP','DELETE_FILE','RESTORE_FILE','PURGE_FILE','REASSIGN_DOCUMENT',
        'CHANGE_PASSWORD','EXPORT_AUDIT','UPDATE_DOCUMENT',
        'UNLOCK','PASSWORD_FAILED','UPDATE_SETTINGS','RESTORE_ARCHIVE','VIEW_LIST','AUDIT_ALERT')),
    target_id  TEXT,
    details    TEXT,
    prev_hash  TEXT NOT NULL CHECK (length(prev_hash) = 64 AND prev_hash NOT GLOB '*[^0-9a-f]*'),
    row_hash   TEXT NOT NULL CHECK (length(row_hash) = 64 AND row_hash NOT GLOB '*[^0-9a-f]*')
);
INSERT INTO audit_log_v18 (id, timestamp, actor, action, target_id, details, prev_hash, row_hash)
    SELECT id, timestamp, actor, action, target_id, details, prev_hash, row_hash FROM audit_log ORDER BY id;
DELETE FROM sqlite_sequence WHERE name = 'audit_log_v18';
INSERT INTO sqlite_sequence (name, seq) SELECT 'audit_log_v18', seq FROM sqlite_sequence WHERE name = 'audit_log';
DROP TRIGGER audit_no_update;
DROP TRIGGER audit_no_delete;
DROP TABLE audit_log;
ALTER TABLE audit_log_v18 RENAME TO audit_log;
CREATE INDEX audit_by_target ON audit_log(target_id, timestamp);
CREATE TRIGGER audit_no_update BEFORE UPDATE ON audit_log
BEGIN SELECT RAISE(ABORT, 'audit_log è append-only'); END;
CREATE TRIGGER audit_no_delete BEFORE DELETE ON audit_log
BEGIN SELECT RAISE(ABORT, 'audit_log è append-only'); END;
"#;
