# Pass 4 — Data & reliability

- **Commit:** `00f2b10` + audit tests only. No source code changed.
- **Final suite:** `cargo test --locked` → **371 passed, 0 failed, 7 ignored**:
  - `audit P2-1` ×2, `audit P3-1`, `audit P3-2`, `audit P4-1`;
  - `audit misura: lenta` (scale test);
  - pre-existing `misura_registro_grande`.
- **New tests:**
  - `commands/tests.rs`: `audit_p4_scala_liste_e_ricerche` (ignored, run by hand);
  - `backup/tests.rs`: `audit_p4_copie_rovinate_e_ripristino_completo` (passes) and `audit_p4_verifica_della_copia_non_controlla_i_documenti` (ignored `audit P4-1`).

## Transactions and atomicity — held (existing tests + reading)

| Operation | Order of writes | On failure | Evidence |
|---|---|---|---|
| Upload (PC and phone) | `.enc` written and synced first, then DB row + audit row in one transaction | DB error → `.enc` removed (`storage/upload.rs:58-61`). A crash in between leaves an orphan `.enc`, which is quarantined after `min_age` (`storage/maintenance.rs:35-40`) | `coerenza_orfani_mancanti_e_quarantena`, `upload_si_ferma_se_l_archivio_si_blocca_a_meta` |
| Import | as upload, per file; a re-run skips by SHA-256 | as upload | existing import tests, pass 2 |
| Purge | DB rows + audit row first, then files removed | a file that can't be removed stays as an orphan → quarantine, never a row without its file | `verifica_completa_trova_file_rovinati_e_mancanti` |
| Restore | works in `ripristino-in-corso/`; the current archive is set aside whole before the swap | wrong password or corrupt DB → nothing touched (see below) | `ripristino_da_backup_e_da_zip`, `audit_p4_copie_…` |
| Migrations | one transaction per migration, `user_version` updated in the same transaction (`db/schema.rs:344-349`) | a failed migration rolls back to the last complete version and is retried at the next open | reading |
| `--backup-db` | single instance lock + `BACKUP_MARKER` removed on every exit path | the app waits only for the backup, not another instance | `una_sola_istanza_alla_volta`, `il_segnale_di_backup_sparisce_anche_in_caso_di_errore`, `rifiuta_wal_pendente_e_staging_pericolosi` |

I did not add a failure-injection hook. No such hook exists, and a read-only folder does not stop file creation on Windows. The cases above are already covered by the existing orphan, missing-file and quarantine tests.

## Migrations — held for the fixtures that exist; gap P1-1 confirmed

- `db/upgrade_tests.rs` passes for v0.1.0, v0.2.0 and v0.3.0. `check_release` makes 47 field-by-field checks, covering:
  - schema version and the pre-migration copy (`.pre-vN`);
  - the audit chain;
  - personal data, contacts, dental fields, notes, documents (content decrypted) and teeth.
- **Pre-migration copy** (`db/mod.rs:551-591`): an encrypted `gestionale.db.pre-vN` is made with the same key through the SQLite backup API, then synced and renamed. If it can't be made, the migration does not start.
- **Newer schema with older code:** refused with `InvalidState` "Archivio creato da una versione più recente dell'app" and left untouched (`db/schema.rs:340-343`; existing test `db/tests.rs:246`).
- **P1-1 confirmed:** no fixture exists for schemas 11, 12 and 13 (v0.4.0, v0.7.0, v0.9.0). Generating one means writing to `src-tauri/fixtures/`, which this audit's rules forbid, so it stays for the owner (procedure in `fixtures/archivi/LEGGIMI.md`).

## Queries and performance — no finding

- **Indexes:**
  - patients: `(last_name, first_name, birth_date)`, a `NOCASE` name index and `deleted_at`;
  - documents: `(patient_id, deleted_at, created_at)`;
  - notes: `(patient_id, visit_date, created_at)` and partial `next_visit_date`;
  - appointments: `(day, start_min)` and `(patient_id, day)`;
  - audit: `(target_id, timestamp)`.
- Filters and statistics use aggregate sub-queries, not one query per patient.
- **Scale test.** `cargo test --locked audit_p4_scala -- --ignored --nocapture`, **debug build**, on this PC.
  - Data: 5,000 patients (100 in the trash), 50,000 documents (rows only), 20,000 visits, 3,000 appointments, 20,000 audit rows.
  - Seed time: rows 6.1 s, audit rows 11.5 s.

| Operation | ms |
|---|---|
| search_patients "ros" | 9 |
| search_patients "a" (1 character) | 7 |
| search_patients "333 0004" | 0 |
| list_patients name, page 1 | 7 |
| list_patients created, page 1 | 86 |
| list_patients lastOpened, page 1 | 85 |
| list_patients youngest / oldest, page 1 | 16 / 14 |
| list_patients name, last page | 2 |
| filter not_seen_months=12 | 20 |
| filter never_visited | 17 |
| filter recall=Next30 | 191 |
| filter age 18-65 + missing phone | 11 |
| filter document_category=Foto | 169 |
| filter document_missing | 3 |
| filter privacy_missing + search | 10 |
| list_recalls | 59 |
| list_appointments today | 4 |
| get_stats | 257 |
| get_patient / list_documents | 7 / 0 |
| list_trash (100 patients, 1,000 documents) | 53 |
| export_audit_csv (20k rows) | 1,027 |
| verify_audit_now (full chain) | 343 |
| lock (with snapshot) / unlock (with audit check) | 14 / 5 |

- Every interactive list is under 260 ms in a debug build.
- The audit CSV export, at about 1 s for 20k rows, is a file export with a progress state, not an interactive list.
- No finding. `EXPLAIN QUERY PLAN` was not needed, because no time came close to the threshold.

## Backup, restore, recovery

- **Full round trip** (`audit_p4_copie_rovinate_e_ripristino_completo`):
  - `backup_full`, then `restore_backup` into a fresh data dir: 1 patient, 3 documents (300 KB, 1.3 MB and 2.3 MB, crossing chunk boundaries), 0 missing, audit OK;
  - every document exported and compared byte for byte with the original;
  - `verify_audit_now` OK;
  - then `recover_vault` with the **recovery key** from the original archive, with a new password: audit OK and all 3 documents listed.
- **Corrupt copies** (`audit_p4_copie_…`). For each copy a different archive is in use and locked. When restore refuses, the archive in use is checked afterwards: it still unlocks with 2 patients.

| Copy | `verify_backup` | `restore_backup` | Archive in use |
|---|---|---|---|
| DB truncated by half | `CORRUPTED` | `CORRUPTED` | untouched |
| DB replaced with random bytes | `CORRUPTED` | `CORRUPTED` | untouched |
| `vault.meta` missing | `INVALID_INPUT` | `INVALID_INPUT` | untouched |
| Wrong password | `WRONG_PASSWORD` | `WRONG_PASSWORD` | untouched |
| One `.enc` missing | Ok, `missing_files = 1` | Ok, reports 1 missing; old archive set aside | replaced (the user was told 1 file is missing) |
| One `.enc` with 1 byte flipped | **Ok, `missing_files = 0`** | **Ok, nothing reported**; the document then fails to open with `CORRUPTED` | replaced → **P4-1** |

- **Copy from a newer version:** refused through the schema check above (`InvalidState`). There is no separate restore test.
- **Disk full or read-only destination:**
  - existing `export_fallito_non_lascia_zip_parziali` and `download_senza_registro_non_lascia_il_file_in_chiaro` cover exports;
  - the backup writes into a staging name and renames (backup.rs:456-540);
  - a disk-full condition was not simulated.
- **Cloud folders:**
  - **exports:** `src/components/useSafeSavePath.tsx:25-35` asks *Choose another / Save anyway / Cancel*, so it is a warning that can be overridden;
  - **backups:** the default destination avoids Documents and Desktop (`commands/backup_config.rs:54-55`);
  - **Needs human check:** whether "Save anyway" is intended for a full archive ZIP, and whether the backup folder picker shows the same warning (only the export path was read).

## Failure recovery and timeouts

- **Phone server:**
  - It runs on its own thread (`phone/mod.rs`), never the UI thread.
  - Every socket has a read timeout (3 s head, 10 s body) and a 90 s per-request deadline. Pass 3's P3-2 shows these deadlines are long enough to block a paired phone.
  - A phone that disappears mid-upload: the body read fails → `HttpError::Io` → nothing is decrypted or saved (`open_sealed` needs the whole body before the AEAD check). Existing test `phone/tests.rs:658` covers the parser's `Io` path, and the AEAD makes partial saves impossible.
- **Updates:**
  - Signatures are verified by `tauri-plugin-updater` with the minisign `pubkey` in `tauri.conf.json:67`.
  - No pubkey configured → `InvalidState` (`tauri_api.rs:732-745`). Timeout `UPDATE_TIMEOUT` on the builder (`:744`).
  - Not testable at unit level without the network or a mock server; not run (`check_update` is on the forbidden list).
- **Preview:**
  - TIFF: `Limits` for maximum side 12,000 and allocation 768 MiB (`preview.rs:96-100`).
  - DICOM: rows and columns are checked before decoding (`:117-127`).
  - Existing tests: `file_danneggiati_non_bloccano_nulla` and `dicom_troppo_grande_si_rifiuta_prima_di_decodificare`.
  - Not limited: the number of DICOM frames (only frame 0 is decoded) and the declared bit depth. The 768 MiB cap covers TIFF only.

## Findings

### P4-1 · Medium · Verified Bug · "Verifica copia" and restore don't detect a damaged document in the backup
- **Where:** `src-tauri/src/commands/restore.rs:188`
  ```rust
  let missing = c.storage.check_consistency(&s.db)?.missing_files.len() as u32;
  ```
  `check_consistency` checks that each `.enc` **exists**. It does not open it or check its tag or size.
- **Evidence:** `cargo test --locked audit_p4_verifica_della_copia_non_controlla_i_documenti -- --ignored --nocapture`:
  ```
  verifica di una copia con un documento alterato: (1, 1, 0, true)
  ripristino: (1, 1, 0, true); apertura del documento: Err(Corrupted)
  ```
- **Impact:**
  - The user runs "Verifica copia", sees "everything OK", and later restores a backup whose radiographs don't open.
  - The restore replaces the working archive (it is set aside, not lost), so the damage is found only when someone opens the document.
  - The nightly backup does keep a good copy when the *source* is damaged (`un_documento_alterato_non_cancella_la_copia_buona_del_backup`). This finding is about damage on the **backup medium**, such as a failing USB drive, which is exactly what verification is for.
- **Fix idea:**
  - In `verify_backup` (and before the swap in `restore_backup`), run the existing full check on the copy, the one behind `verifica_completa_trova_file_rovinati_e_mancanti`. It decrypts each `.enc` with its ID as AAD and compares SHA-256 and size with the DB row.
  - Report the damaged files separately from the missing ones, with progress, because it reads every byte.
- **Regression test:** `backup::tests::audit_p4_verifica_della_copia_non_controlla_i_documenti` (ignored `audit P4-1`).

### P4-2 · Low · Verified (= P1-1) · No upgrade fixture for schemas 11, 12 and 13
See pass 1. Blocker 6 of the rubric ("migration fixtures fail") is **not** hit: the fixtures that exist pass. But the archives created by the three latest releases are not covered.

## Not covered
- A disk-full simulation, and killing the process mid-write (WAL behaviour was only read, not tested).
- Update download and signature failure, which need the network or a mock update server.
- The DICOM frame count and bit depth limits (only read).
- A scale test in a release build, on studio hardware or on a slow USB backup disk.
- The backup folder picker's cloud warning (only the export path was read).
