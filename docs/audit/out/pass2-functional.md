# Pass 2 — Functional & edge cases

- **Commit:** `00f2b10` + new tests only (`src-tauri/src/commands/tests.rs`, `src-tauri/src/phone/tests.rs`). No source code changed.
- **Environment:** as pass 1 (Windows, `APPDATA=C:\mn-audit\appdata`, Strawberry Perl first on `PATH`).
- **Final suite:** `cargo test --locked` → **363 passed, 0 failed, 3 ignored** (2 × `audit P2-1`, plus the pre-existing `misura_registro_grande`), run twice in a row.
- New tests: 16 (`audit_*`), 14 in `commands/tests.rs`, 2 in `phone/tests.rs`. Run one with `cargo test --locked <name> -- --nocapture`; the ignored ones with `-- --ignored`.

## 1. What was tried

| Area (pass 1 rank) | Test | Result |
|---|---|---|
| Lock state across commands (#1) | `audit_ogni_comando_rifiuta_l_archivio_bloccato` — 62 `AppCore` calls after `lock()` | **Pass.** Every call returns `LOCKED`; no export file, no uninstall marker, nothing changed after unlock. Note: `list_patients` validates `sort` before the lock check (an invalid sort gives `INVALID_INPUT` instead of `LOCKED`), same for `export_archive_zip`'s destination; no data is touched either way |
| Phone: patient not opened (#2) | `audit_telefono_su_scheda_non_aperta` | **Pass.** `/scheda` (note, read) and `/file` for a patient never shown on the PC are refused; nothing written. A patient shown earlier in the same link stays writable after the PC moves on (200) — matches the documented rule (phone/mod.rs:16-17) |
| Phone: same request id, different file (#2) | `audit_telefono_stesso_invio_file_diverso` | **Pass (by design).** Second send returns 200 with the first reply; the second file is not saved. Digest excludes file bytes on purpose (phone/mod.rs:746). See observation O-1 |
| Phone: text limits, malformed JSON, 256 KB (#2) | `audit_telefono_limiti_di_testo` | **Pass.** 10k-char first name → 422 "Testo troppo lungo." (same limit as the PC); unknown field / wrong type / unknown op → 422; body > 256 KB → 413; link stays open |
| Phone: 50 MB boundaries, empty file | `phone::tests::audit_dimensioni_dei_file_ai_limiti` | **Pass.** 50 MB exact → 200, 50 MB + 1 → 413, rejections not counted as failures. Body over `MAX_BODY` → 413 **or a reset connection** (see P2-2). Empty file → 200 (see O-2) |
| Phone: held `/attesa` | `phone::tests::audit_attesa_aperta_non_ferma_il_server` | **Pass.** Server keeps answering; the held request gets 403 when the link ends |
| Phone + PC writing the same patient | `audit_telefono_e_pc_insieme_sulla_stessa_scheda` — 40 notes from each side in parallel | **Pass.** No errors, 80 notes, `verify_audit_now` ok |
| Snapshot during long upload; lock during export | `audit_snapshot_durante_il_caricamento_e_blocco_durante_l_export` — 6 × 8 MB upload with 1 358 snapshots in parallel; lock 30 ms into a ZIP export | **Pass.** All uploaded, `verify_archive` clean; export returns `LOCKED` and leaves no file in the destination |
| Export destination tricks (#8) | `audit_export_verso_la_cartella_dei_dati_per_vie_traverse` — `\\?\` prefix, upper case, `..`, NTFS junction outside → data dir | **Pass.** All refused (`check_plain_dest` canonicalises the parent) |
| Patient fields, dates, CF, UUIDs | `audit_dati_del_paziente_ai_margini` | **Pass.** Empty/whitespace names refused; 100 chars ok, 101 / 10k / 1 MB refused; 29 Feb only in leap years; 1900-01-01 and today ok, 1899, tomorrow, 9999 refused; CF normalised, 15 chars or symbols refused; wrong check character **accepted** (same as UI, `src/patientValidation.ts:171`, consistent); bad UUIDs → `NOT_FOUND` |
| Control chars, RTL, emoji, NUL | `audit_caratteri_di_controllo_nei_nomi_e_nelle_note` | **FAIL → P2-1** (ignored) |
| …and in exports | `audit_nomi_con_caratteri_di_controllo_negli_export` | **FAIL → P2-1** (ignored) |
| Agenda boundaries, statuses, recalls | `audit_agenda_margini_stati_e_richiami` | **Pass.** Past midnight, zero length, `start=1440`, `u16::MAX`, 29 Feb 2023, label+patient, neither → refused; future appointments can't be `completato`/`assente`; update to a no-patient label and delete (untested before) work; double delete → `NOT_FOUND`. README promise holds: booking removes the recall, `annullato` and `assente` bring it back; a trashed patient disappears and its appointment can't be edited |
| Trash state machine | `audit_cestino_doppie_operazioni_e_definitivo` | **Pass.** Double delete / double restore → `INVALID_STATE`; reassign to trashed patient → `PATIENT_IN_TRASH`, to same patient → `INVALID_STATE`; privacy document of another patient refused; after purge the privacy reference is cleared (FK `ON DELETE SET NULL`), restore/open → `NOT_FOUND`; repeated purge returns `Ok` with zero counts |
| Teeth, privacy dates, print templates (pass 1: untested) | `audit_denti_e_modelli_di_stampa` | **Pass.** FDI codes outside 11–48 / 51–85 refused (12 values), valid edge values ok; unknown condition refused, duplicates collapsed; document teeth sorted/deduplicated; privacy date < 1990 or > tomorrow refused; templates: whitespace → default, 20 000 chars ok, 20 001 refused without touching the file, corrupt `modelli.json` → defaults |
| Upload sizes at chunk boundaries | `audit_caricamenti_ai_confini_dei_blocchi` — 0, 1, 1 MiB ± 1, 2 MiB ± 1 | **Pass.** All round-trip byte-exact via `export_document`; archive check clean. 0-byte file accepted (O-2) |
| Import twice | existing `import_crea_abbina_categorizza_e_si_puo_rilanciare` (commands/tests.rs:917) | Covered by the existing suite; not duplicated |
| Same phone nonce re-sent | existing `abbinamento_una_volta_poi_foto_cifrate` (phone/tests.rs:255, 409) | Covered |
| Lock racing an upload | existing `upload_si_ferma_se_l_archivio_si_blocca_a_meta` (commands/tests.rs:335) | Covered |
| UI ↔ Rust contract | read `src/patientValidation.ts:161-189` vs `db/patients.rs:18-56`, `:509-518` | Consistent on names (non-empty), CF (16 alphanumerics, no checksum on either side), address (3–300 chars; Rust also refuses control chars). Neither side refuses control chars in first/last name (P2-1). Nothing found that the UI blocks but Rust accepts |

## 2. Findings

### P2-1 · Medium · Verified Bug · Control and bidi characters accepted in patient names and copied into exports
- **Where:** `src-tauri/src/commands/patients.rs:145-152` and `src-tauri/src/db/patients.rs:24-27`
  ```rust
  check_len(f.first_name, MAX_NAME_CHARS)?;
  check_len(f.last_name, MAX_NAME_CHARS)?;
  ```
  ```rust
  let (first, last) = (first.trim(), last.trim());
  if first.is_empty() || last.is_empty() {
  ```
  Only length and emptiness are checked. The address in the same function family does refuse control characters (`db/patients.rs:513`: `a.chars().any(char::is_control)`), and so do phone file names (`commands/phone.rs:78`).
- **Evidence:** `cargo test --locked audit_caratteri_di_controllo -- --ignored --nocapture`
  ```
  nomi accettati con caratteri di controllo: ["NUL", "ESC", "CR", "RLO", "BOM"]; nota con NUL: Ok("accettata")
  ```
  `cargo test --locked audit_nomi_con_caratteri_di_controllo_negli_export -- --ignored --nocapture` → export succeeds and `00_Scheda_paziente.txt` contains
  ```
  Cognome:          Ros\rsi\u{1b}[2J\r\nNome:             Ma\0rio\u{202e}
  ```
- **Impact:** a name with U+202E (right-to-left override) displays reversed in lists, agenda, phone page and printouts, so one patient can look like another (wrong-patient risk). NUL, CR and ESC sequences reach the exported record handed to other clinicians and the audit CSV; NUL can truncate the name in other software. Reachable only by someone who can type or import into the archive (bounded), but imports from folders (`import_directory`) and pasted text make it plausible by accident.
- **Fix idea:** in `create_patient` / `update_patient_from` (DB layer, so phone and import are covered too) refuse `char::is_control` and the bidi format characters (U+200E–U+200F, U+202A–U+202E, U+2066–U+2069) and strip a leading BOM in first name, last name, guardian name and birth place; keep `\n`/`\t` allowed only in multi-line note bodies.
- **Regression test:** `commands::tests::audit_caratteri_di_controllo_nei_nomi_e_nelle_note`, `commands::tests::audit_nomi_con_caratteri_di_controllo_negli_export` (currently `#[ignore = "audit P2-1"]`).

### P2-2 · Low · Verified Bug · Oversized phone body: the 413 may never reach the client
- **Where:** `src-tauri/src/phone/http.rs:99-101`
  ```rust
  let len = head.content_length()?;
  if len > max {
      return Err(HttpError::BodyTooLarge);
  ```
  The server replies 413 and closes without draining the body (phone/mod.rs:672-674).
- **Evidence:** in the first full-suite run the 50 MB + 4 KB request failed in the client helper `send` at `phone/tests.rs:217` with `expect("risposta HTTP")` — the connection was reset and no response was read; it passed when run alone. The test now accepts either a 413 or an empty response and prints which it got.
- **Impact:** a client that sends more than ~50 MB sees a network error instead of "File troppo grande". The bundled page checks the size before sending (`phone/app.js:19`, `:593`), so normal users don't hit it. No data effect.
- **Fix idea:** after writing the 413, `shutdown(Write)` and drain (with the existing deadline) a bounded amount before closing, or accept and discard up to `MAX_BODY + slack`.
- **Regression test:** `phone::tests::audit_dimensioni_dei_file_ai_limiti` (tighten to `== 413` after the fix).

### Observations (not findings)
- **O-1** `/file` with a repeated request id and different bytes: the second file is dropped silently with a 200 (`phone/mod.rs:746`). Intentional (a retried photo may be re-encoded) and the page uses a fresh random id per send. Worth a second look in pass 3 only as a threat-model question (needs the session key anyway).
- **O-2** 0-byte files are accepted from the PC and the phone and stored as documents. Needs human check: harmless, but an empty "referto" may hide a failed scan.
- **O-3** Validation-before-lock ordering in `filter_patients` (sort) and `export_archive_zip` (destination): returns `INVALID_INPUT` while locked; no data read. Not a finding.
- **O-4** Repeated `purge_trash` of an already purged id returns `Ok` with zero counts rather than `NOT_FOUND`. Acceptable for an idempotent cleanup.

## 3. Not covered, and why
- **Migration fixtures 10 → 14 (pass 1 rank #3)** — needs fixtures built by v0.4.0/v0.7.0/v0.9.0 binaries; left for pass 4 (P1-1).
- **Audit gaps (rank #4)** and **recovery-key two-step flow (rank #5)** — threat-model questions; pass 3. The two-step flow is already covered by `blocco_prima_di_confermare_la_chiave_di_recupero` and `chiusura_improvvisa_prima_di_confermare_la_chiave`.
- **Restore / verify backup (rank #6)** — pass 4 (existing `ciclo_completo_backup_e_ripristino` covers the happy path).
- **Commands that touch the real system:** `configure_backup`, `run_backup_now`, `disable_backup`, `check_update`, `install_update`, `uninstall_app`, `open_problem_email` — not called, per `CLAUDE.md`.
- **UI-only behaviour** (`npm run e2e`) — mock API, not backend evidence.
- **1 MB strings in notes / anamnesis** — not separately tested; the same `check_len` pattern was verified for names and templates.
- **Fuzzing** — needs Linux/WSL nightly; not run.
