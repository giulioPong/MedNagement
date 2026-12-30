# Pass 1 — Inventory & existing tests

- **Audited commit:** `00f2b10` (branch `audit` = `main` after PR #59). Working tree: only the audit kit files (`CLAUDE.md`, `docs/audit/`, `.claude/commands/`, `.claude/settings.json`).
- **Date:** 2026-12-20. Windows 10 Pro 19045, Node 24.14.1, rustc 1.100.0 (pinned), Strawberry Perl first on `PATH`.
- **Sandbox:** every command, `cargo test` included, ran with `APPDATA=C:\mn-audit\appdata` (the test `identificativo_coincide_con_tauri_conf` calls `default_data_dir()`, which can rename a legacy data folder). The real archive was never touched; the app was not launched.
- **Scope of this pass:** inventory from code and baseline. No source code changed, no bug hunting. Observations useful later are listed as *leads*, not findings.
- Paths below are relative to `src-tauri/src/` unless they start with `src/`, `.github/` or `src-tauri/`.

## 1. Inventory

### 1.1 Guards (centralised — read these before calling anything "missing")

| Guard | Where | What it does |
|---|---|---|
| `auth()` | `commands/mod.rs:514` | `keystore.keys()`; on `Locked` it also closes the session. Fails with `LOCKED` |
| `with_db(f)` | `commands/mod.rs:526` | `auth()` + session DB must exist |
| `op_session()` | `commands/mod.rs:534` | `auth()` + epoch, for long operations |
| `still_current(epoch)` | `commands/mod.rs:541` | still unlocked **and** same session as at start; re-checked inside long loops |
| `begin_op()` | `commands/mod.rs:509` | shutdown waits for it (taken before `auth()`) |
| `serialize_auth()` | `commands/mod.rs` (`auth_serial`, :141) | one unlock / password check at a time |
| `check_password(pw)` | `commands/uninstall.rs:48` | re-asks the archive password, shares the unlock throttle (`unlock.throttle`) |
| `check_export_dest` / `check_plain_dest` | `commands/util.rs:7` / `:24` | extension check; parent must exist (canonicalised), be outside the data dir and outside any `MedNagement-backup` folder |
| Audit append | `db/*.rs` via `audit_append` (inside the same transaction as the write), `Db::log_audit` in `commands/*` | HMAC chain; external checkpoint `vault/audit.checkpoint` |

### 1.2 IPC commands (78 in `generate_handler!`, `commands/tauri_api.rs:1254-1334`)

Legend — **Lock**: `auth` = `self.auth()`, `db` = `with_db`, `op` = `op_session` + `still_current`, `—` = works while locked. **Path**: path received from the UI. **Pw**: password re-confirmation. **Destr.**: destructive / irreversible.

| # | Command (wrapper) | `AppCore` method | Lock | Audit row | Path & check | Pw | Destr. |
|---|---|---|---|---|---|---|---|
| 1 | `status` (tauri_api:151) | `status` mod.rs:250 | — (by design) | — | — | — | — |
| 2 | `setup_vault` (:157) | `setup_vault` mod.rs:263 | — (refuses if `vault.meta` exists) | — | — | — | — |
| 3 | `unlock` (:166) | `unlock` mod.rs:380 | — (throttled) | — | — | — | — |
| 4 | `lock_vault` (:201) | `lock` mod.rs:416 | — | — | — | — | — |
| 5 | `recover_vault` (:177) | `recover_vault` mod.rs:301 | only while **locked** (:303), throttled | `CHANGE_PASSWORD` mod.rs:321 | — | recovery key | rewrites `vault.meta` |
| 6 | `regenerate_recovery_key` (:188) | mod.rs:330 | auth :331, throttled | — (written on confirm) | — | yes | — |
| 7 | `confirm_recovery_key` (:195) | mod.rs:359 | auth :361 + same epoch | `CHANGE_PASSWORD` `recovery_key_renewed=1` mod.rs:374 (failure only logged) | — | — | old key invalidated |
| 8 | `keep_alive` (:212) | mod.rs:452 | auth | — | — | — | — |
| 9 | `change_password` (:218) | mod.rs:658 | auth :660, throttled | `CHANGE_PASSWORD` mod.rs:668 | — | old pw | — |
| 10 | `search_patients` (:226) | patients.rs:7 | db | — | — | — | — |
| 11 | `create_patient` (:235) | patients.rs:154 | db | `CREATE_PATIENT` db/patients.rs:53 | — | — | — |
| 12 | `update_patient` (:269) | patients.rs:161 | db | `UPDATE_PATIENT` db/patients.rs:167 | — | — | — |
| 13 | `get_patient` (:306) | patients.rs:171 | auth | `VIEW_PATIENT` patients.rs:184 (rate-limited per patient) | — | — | — |
| 14 | `delete_patient` (:312) | patients.rs:202 | db | `DELETE_PATIENT` db/patients.rs:77 | — | — | soft (trash) |
| 15 | `restore_patient` (:320) | patients.rs:205 / `restore_patient_without_fiscal_code` :209 | db | `RESTORE_PATIENT` db/patients.rs:118 | — | — | — |
| 16 | `list_documents` (:335) | documents.rs:43 | db | — | — | — | — |
| 17 | `delete_document` (:341) | documents.rs:47 | db | `DELETE_FILE` db/documents.rs:82 | — | — | soft |
| 18 | `restore_document` (:347) | documents.rs:50 | db | `RESTORE_FILE` db/documents.rs:108 | — | — | — |
| 19 | `reassign_document` (:360) | documents.rs:53 | db | `REASSIGN_DOCUMENT` db/documents.rs:312 | — | — | — |
| 20 | `update_document_category` (:354) | documents.rs:56 | db | `UPDATE_DOCUMENT` db/documents.rs:336 | — | — | — |
| 21 | `list_trash` (:366) | documents.rs:60 | db | — | — | — | — |
| 22 | `upload_documents` (:372) | documents.rs:88 | op + auth :114 | `UPLOAD_FILE` db/documents.rs:66 | **source** paths, no dest check (symlinks refused, vault excluded) | — | — |
| 23 | `phone_start` (:403) | phone.rs:242 | auth :245 | — | — | — | opens LAN port |
| 24 | `phone_patient` (:422) | phone.rs:292 | db (but `None` clears target) | — | — | — | — |
| 25 | `phone_stop` (:428) | phone.rs:319 | — (by design) | — | — | — | — |
| 26 | `phone_status` (:438) | phone.rs:323 | — | — | — | — | — |
| 27 | `open_document` (:389) | documents.rs:242 | op | `OPEN_FILE` storage/upload.rs:108 | — (bytes returned in memory) | — | — |
| 28 | `export_patient_zip` (:660) | documents.rs:285 | op | `EXPORT_ZIP` storage/export.rs:536 | dest: `check_export_dest` | — | plaintext out |
| 29 | `list_patients` (:645) | `filter_patients` patients.rs:29 | db | — | — | — | — |
| 30 | `list_notes` (:444) | patients.rs:61 | db | — | — | — | — |
| 31 | `add_note` (:505) | patients.rs:74 | db | `UPDATE_PATIENT` db/notes.rs:190 | — | — | — |
| 32 | `update_note` (:511) | patients.rs:79 | db | `UPDATE_PATIENT` db/notes.rs:208 | — | — | — |
| 33 | `delete_note` (:638) | patients.rs:141 | db | `UPDATE_PATIENT` db/notes.rs:218 | — | — | hard |
| 34 | `list_recalls` (:518) | patients.rs:85 | db | — | — | — | — |
| 35 | `list_appointments` (:552) | patients.rs:102 | db | — | — | — | — |
| 36 | `add_appointment` (:558) | patients.rs:111 | db | `UPDATE_PATIENT` db/appointments.rs:181 **only if `patient_id`** | — | — | — |
| 37 | `update_appointment` (:564) | patients.rs:116 | db | db/appointments.rs:204 only for linked patients | — | — | — |
| 38 | `set_appointment_status` (:570) | patients.rs:121 | db | db/appointments.rs:219 only if linked | — | — | — |
| 39 | `delete_appointment` (:577) | patients.rs:125 | db | db/appointments.rs:232 only if linked | — | — | **hard delete** (`secure_delete`) |
| 40 | `get_stats` (:600) | system.rs:289 | db | — | — | — | — |
| 41 | `problem_report` (:584) | support.rs:87 | — (by design) | — | `logs_file` is a name only (`logs_name`) | — | — |
| 42 | `open_problem_email` (:592) | support.rs:93 | — | — | — | — | opens mail client |
| 43 | `save_anamnesis` (:620) | patients.rs:131 | db | `UPDATE_PATIENT` db/anamnesis.rs:76 | — | — | — |
| 44 | `export_archive_zip` (:920) | uninstall.rs:66 | op | `EXPORT_ZIP` uninstall.rs:96 | dest: `check_export_dest` | **yes** | — |
| 45 | `uninstall_app` (:939) | `prepare_uninstall` uninstall.rs:105 | auth :106 | — | — | yes if `delete_data` | **launches uninstaller, can delete data dir** |
| 46 | `backup_config` (:877) | backup_config.rs:96 | auth | — | — | — | — |
| 47 | `configure_backup` (:884) | backup_config.rs:136 | auth | — | backup folder path | — | **real scheduled task** |
| 48 | `run_backup_now` (:891) | backup_config.rs:170 | auth | — | — | — | runs scheduled task |
| 49 | `disable_backup` (:897) | backup_config.rs:195 | auth | — | — | — | **removes scheduled task** |
| 50 | `verify_backup` (:904) | restore.rs:199 | — (password attempts serialised) | — | **source** path | backup pw | — |
| 51 | `restore_backup` (:911) | restore.rs:210 | only while **locked** (:214) | — | **source** path | backup pw | **replaces archive** (old moved aside) |
| 52 | `set_tooth` (:844) | dental.rs:64 | db | `UPDATE_PATIENT` db/dental.rs:123 | — | — | — |
| 53 | `set_document_teeth` (:850) | dental.rs:69 | db | `UPDATE_DOCUMENT` db/dental.rs:141 | — | — | — |
| 54 | `set_privacy` (:857) | dental.rs:73 | db | `UPDATE_PATIENT` db/dental.rs:193 | — | — | — |
| 55 | `get_print_templates` (:863) | `print_templates` dental.rs:81 | auth | — | — | — | — |
| 56 | `set_print_templates` (:869) | dental.rs:86 | auth | **none** (writes `modelli.json`) | — | — | — |
| 57 | `get_trash_settings` (:828) | trash_settings.rs:23 | db | — | — | — | — |
| 58 | `set_trash_settings` (:835) | trash_settings.rs:27 | auth | **none** (only `tracing::info!` :44) | — | **yes** | enables auto-purge |
| 59 | `export_document` (:654) | documents.rs:275 | op | `EXPORT_ZIP` `single_file=1` storage/export.rs:457 (plain file removed if the audit write fails) | dest: `check_plain_dest` | — | plaintext out |
| 60 | `export_audit_csv` (:686) | audit.rs:43 | op | `EXPORT_AUDIT` audit.rs:97 | dest: `check_export_dest` | — | — |
| 61 | `preview_import` (:667) | import.rs:193 | op | — (no writes, import.rs:192) | **source** dir | — | — |
| 62 | `import_directory` (:674) | import.rs:220 | op + auth per item (:232, :274) | as manual insert (`CREATE_PATIENT`, `UPLOAD_FILE`) | **source** dir | — | — |
| 63 | `run_maintenance` (:1137) | `maintenance` documents.rs:300 | op | `PURGE_*` on auto-purge | — | — | **auto-purge if retention set** (:318) |
| 64 | `purge_trash` (:1126) | documents.rs:349 | op | `PURGE_FILE` db/documents.rs:162, `PURGE_PATIENT` :191 | — | if setting on | **irreversible** |
| 65 | `get_preferences` (:1041) | preferences.rs:159 | — (by design) | — | — | — | — |
| 66 | `set_preferences` (:1047) | preferences.rs:164 | auth | **none** (writes `preferences.json`) | — | — | can disable agenda / change idle timeout |
| 67 | `backup_status` (:1053) | system.rs:57 | auth | — | — | — | — |
| 68 | `audit_status` (:1059) | system.rs:69 | auth | — | — | — | — |
| 69 | `verify_audit_now` (:1065) | system.rs:75 | auth | — | — | — | — |
| 70 | `system_info` (:1071) | system.rs:85 | db | — | — | — | — |
| 71 | `verify_archive` (:1078) | system.rs:97 | op | — | — | — | may quarantine |
| 72 | `list_quarantine` (:1089) | system.rs:141 | auth | — | — | — | — |
| 73 | `open_quarantined` (:1096) | system.rs:159 | auth | `OPEN_FILE` system.rs:164 | — | — | — |
| 74 | `restore_quarantined` (:1106) | system.rs:175 → storage/integrity.rs:215 | op | `UPLOAD_FILE` (via `add_document_with_details` db/documents.rs:42/66) | — | — | — |
| 75 | `export_logs` (:1119) | system.rs:197 | auth | — | dest: `check_export_dest` | — | — |
| 76 | `check_update` (:749) | — (wrapper only) | — | — | — | — | **network** |
| 77 | `install_update` (:768) | — (wrapper only) | `status().unlocked` (tauri_api:770) | — | — | — | **installs, restarts** |
| 78 | `read_license` (:1021), `log_frontend_error` (:998) | — (wrapper only) | — | — | — (`which` selects a bundled file) | — | — |

(78 = rows 1–77 with row 78 holding two commands.)

### 1.3 Phone HTTP routes (`phone/mod.rs`, dispatcher `handle` :560)

Common to all routes (`handle` :560-597): `HEAD_TIMEOUT` 3 s (:94), `READ_TIMEOUT` 10 s (:91), `REQUEST_DEADLINE` 90 s (:90), head ≤ `MAX_HEAD` 8 KB (phone/http.rs:10, 431 otherwise), `Host` must equal `ip:port` → 421 (:578-580), `Transfer-Encoding` / duplicate `Content-Length` refused (`http.rs`). Unknown route → 404, not counted.
Shutdown rules (`run` :493-549): `stop` flag; `hooks.alive()` false (vault locked / new session) → `End::Locked`; not paired within `PAIRING_WINDOW` 2 min (:70, :502) → `PairingExpired`; `Failure` or `Replay` outcomes reach `MAX_FAILURES` 5 (:75, :510-514) → `TooManyFailures`. Server is single-threaded; one request at a time.
`open_sealed` (:654): access header `x-accesso` (constant-time, :610) **then** `open_box` (:666): body ≥ 40 B, nonce not in `seen_nonces` (else 409 `Replay`, counted), XSalsa20-Poly1305 with the QR key (else 400 `Failure`, counted), nonce recorded only after successful decrypt (:690).

| Route | Needs | Size limit | Reads / writes | Counters / shutdown |
|---|---|---|---|---|
| `GET /` (:582) | nothing | — | static page, strict CSP (:103) | — |
| `GET /app.js`, `GET /nacl.js` (:588-589) | nothing | — | static JS | — |
| `POST /abbina` (:617) | QR key + fresh nonce; body `token‖access` (32 B) | 72 B | first valid token sets the access code; a later one with the same access just refreshes `last_seen` | bad key → `Failure`; right key but other phone → 403 **not** counted (:640) |
| `POST /paziente` (:696) | access + key + nonce | 41 B | reads the PC's current target (`follow`) and agenda flag; sealed reply | as `open_sealed` |
| `POST /attesa` (:728) | access + key + nonce | 41 B | holds the TCP stream until the link ends; answered in `run` (:531-539) with 423/403 | **replay not counted** (:731), by design |
| `POST /file` (:738) | access + key + nonce; plaintext = 16-B request id ‖ kind ‖ patient ‖ name ‖ file | `MAX_BODY` ≈ 50 MB + headers (:84); file ≤ `MAX_FILE_BYTES` 50 MB (:79) → 413 | JPEG sniff for Photo/Paper → 415 (:751); `alive()` → 423 + `Locked`; idempotency cache `done` (≤256, :456) keyed by id + digest **without the file bytes** (:746); then `hooks.save` → `AppCore::save_phone_file` (commands/phone.rs:485: `still_current`, `phone_may_use`) | — |
| `POST /scheda` (:787) | access + key + nonce | `MAX_RECORD_BODY` 256 KB (:86) | `{"outcomeOf"}` query (:795); else `hooks.record` → `AppCore::phone_record` (commands/phone.rs:343: `still_current`, `PhoneEnvelope` `deny_unknown_fields` :138, `phone_may_use` :351, agenda pref :353, audit marked `from_phone=1` :357); idempotency cache as above | — |
| `POST /fine` (:844) | access + key + nonce; body `0` or `1` | 41 B | `1` → `hooks.lock` (locks the archive) | ends the link (`PhoneDisconnected` / `PhoneLocked`) |

`phone_may_use` (commands/phone.rs:328): the patient must be in the `opened` set (patients shown on the PC since the link started). `lan_ipv4` returns private IPv4 only.

### 1.4 Background work

| What | Where | Notes |
|---|---|---|
| Instance lock `app.lock` | backup.rs:130-170, acquired tauri_api.rs:1162 | held for the app's lifetime; `--backup-db` uses `try_acquire` (backup.rs:351) and the `backup.running` marker (:43) |
| Session watcher (Win+L, user switch, sleep, logoff) | session_watcher.rs; started tauri_api.rs:1197 | `SessionDisconnected` always locks; the others follow preference `locks_on_session_events` (preferences.rs:153) |
| Idle lock + warning | tauri_api.rs:1222-1250: every `WATCH_INTERVAL` 5 s (:51) → `expire_if_idle` (mod.rs:458), `idle_warning` (mod.rs:469, last 60 s) → event `idle-warning` | timeout from preferences (`idle_timeout` preferences.rs:131; default `IDLE_TIMEOUT` 15 min tauri_api.rs:50); `keep_alive` (mod.rs:452) |
| Periodic snapshot | every 360 ticks = 30 min (tauri_api.rs:52, :1243) → `snapshot_db` (mod.rs:684) | into `backup-staging/` |
| `--backup-db <staging>` / `--backup <folder>` CLI | main.rs:8 → `backup::cli_main` backup.rs:704 | run by the Windows scheduled task |
| Scheduled task | scheduled_task.rs (`TASK_NAME` :14); temp XML `%TEMP%\mednagement-task-<pid>.xml` (:113); test build uses a fake | created by `configure_backup`, and silently by `spawn_backup_setup` (tauri_api.rs:110) after setup/unlock/recover |
| Maintenance after unlock | `spawn_maintenance` tauri_api.rs:129 → `maintenance` documents.rs:300 | interrupted purge recovery, orphan quarantine, **auto-purge only if a retention is set** (:318-325) |
| Startup migration | `db/schema.rs:333` `migrate` (14 migrations, schema.rs:5-6) | pre-migration copy `gestionale.db.pre-vN` (db/mod.rs:543-556) |
| Phone server thread | phone/mod.rs:329 (`telefono` thread) | see 1.3 |

### 1.5 Persistent artefacts under the data dir (`%APPDATA%\com.p0ng.mednagement`, `default_data_dir` backup.rs:177)

| Artefact | Defined at | Encrypted? |
|---|---|---|
| `vault/vault.meta` | storage | wrapped master key (Argon2 + AEAD) |
| `vault/vault.recovery` (+ `.tmp`, legacy `.bak`) | storage/recovery.rs | wrapped with the recovery key |
| `vault/*.enc` documents | storage | **AES-256-GCM** |
| `vault/tmp/`, `vault/quarantine/` (backup.rs:63), `vault/purging/` | storage | contents `.enc` |
| `vault/audit.checkpoint` | backup.rs:44 | **plain** (HMAC values, no patient data) |
| `vault/archive.id` | backup.rs:66 | plain id |
| `vault/unlock.throttle` | commands/throttle.rs:10 | plain counter |
| `gestionale.db` (+ `-wal`, `-shm`) | backup.rs:39 | **SQLCipher** |
| `gestionale.db.pre-vN` | db/mod.rs:543 | SQLCipher (same key) |
| `backup-staging/` | backup.rs:40 | SQLCipher snapshot + checkpoint |
| `backup-last.json`, `backup-db.log` | backup.rs:82, :45 | plain (status only) |
| `logs/mednagement*.log`, `logs/crash.log` | logging.rs:22-28 | **plain** — must not contain patient data (check in pass 3) |
| `preferences.json` | preferences.rs:8 | plain (includes studio name) |
| `backup.json` | backup_config.rs:14 | plain (backup folder path, time) |
| `modelli.json` | dental.rs:9 | plain (print templates: free text) |
| `app.lock`, `backup.running` | backup.rs:41, :43 | empty markers |
| `ripristino-in-corso/` | restore.rs:16 | working copy of a backup being restored (encrypted contents) |
| `archivio-sostituito-*` / `sostituiti/` | restore.rs, backup.rs:58 | previous archive, encrypted |
| `uninstall-delete-data` | uninstall.rs:20 | plain marker |
| Outside data dir: backup folder `MedNagement-backup/` (`storico/`, `eliminati/`, `sostituiti/`, `LEGGIMI.txt`, `da-togliere.txt`) | backup.rs:47-67 | encrypted copies + plain readme |
| Outside data dir: `%TEMP%\mednagement-task-<pid>.xml` | scheduled_task.rs:113 | plain, no patient data |

### 1.6 Contract checks that exist

| Check | Where | Runs in |
|---|---|---|
| `commandMap.ts` ↔ `generate_handler!` | test `la_mappa_dei_comandi_coincide_con_rust` commands/tests.rs:1966 | `cargo test` (CI `controlli.yml`, job rust) |
| TS types generated from Rust DTOs | `npm run check:types` → `scripts/gen-types.mjs --check` (package.json:17) | CI `controlli.yml` |
| Mock / demo data not in the installer build | `.github/workflows/sito.yml:49-51` (grep `dist/assets/*.js` for `ABCD-EFGH-JKMN-PQRS` and `Studio Dentistico Bianchi`) | **only** `sito.yml`: on push to `main` with a path filter, and on release. Not on PRs, not in `controlli.yml` — see P1-2 |
| Migration fixtures | `db/upgrade_tests.rs:31-33`, test `archivi_di_prova_per_ogni_release` :220 | `cargo test` — only v0.1.0, v0.2.0, v0.3.0 (see P1-1) |
| Phone HTTP fuzz | `src-tauri/fuzz/fuzz_targets/http.rs` | CI job fuzz, 60 s (Linux). Not run in this pass |

## 2. Baseline (commit `00f2b10`, branch and HEAD checked unchanged before and after each step)

| Step | Result | Time |
|---|---|---|
| `npm ci` | OK | 39 s |
| `npm run build` | OK; warning: a chunk is larger than 500 kB after minification | 2 s |
| `npm test` (Vitest) | **46 files, 260 tests passed**, 0 failed | 25 s |
| `npm run check:types` | "Tipi allineati alle DTO di Rust (73 file)" | 10 s |
| `cargo test --locked` | **349 passed, 0 failed, 1 ignored** (`misura_registro_grande`, a timing measurement); doc-tests 0 | 44 s (incremental build) |
| `cargo audit` | exit 0; 2 allowed warnings, both *unmaintained*: `chrono` RUSTSEC-2026-0543, `encoding` RUSTSEC-2021-0153. `.cargo/audit.toml` also ignores RUSTSEC-2026-0459 | 5 s |

- `git status` after the run: only the kit files; the generated `src/api/generated/*` were not rewritten.
- Not run: coverage (`cargo-llvm-cov` is not installed; installing it needs the user's OK), `npm run e2e` (mock only, not backend evidence), fuzz (needs Linux/WSL nightly).

### Tests per module (`#[test]` count)

| Module | Tests |
|---|---|
| `commands/tests.rs` | 88 |
| `db/tests.rs` | 75 |
| `storage/tests.rs` (+ integrity 1) | 33 |
| `backup/tests.rs` | 22 |
| `phone/tests.rs` (+ adapters 2) | 21 |
| `crypto/tests.rs` (+ recovery 3) | 22 |
| `preview.rs` | 6 |
| `commands/support.rs` | 5 |
| `db/upgrade_tests.rs` | 4 |
| `session_watcher.rs`, `scheduled_task.rs` | 2 + 2 |
| `logging.rs`, `commands/tauri_api.rs`, `commands/backup_config.rs` | 1 each |

Total `#[test]` = 282; `cargo test` reports 349 because some tests are generated in loops/macros or counted per case.

## 3. Untested commands and routes

**`AppCore` methods with no call from any Rust test** (only the IPC wrapper calls them; some are tested one layer down in `db/tests.rs`):

| Method | Tested at DB layer? |
|---|---|
| `set_tooth`, `set_document_teeth`, `set_privacy` | yes (`db/tests.rs`) |
| `update_appointment`, `delete_appointment` | yes (db) |
| `update_document_category` | yes (db) |
| `restore_patient_without_fiscal_code` | yes (db) |
| `filter_patients` | indirectly, via `list_patients` |
| `print_templates`, `set_print_templates` | **no** |
| `open_problem_email` | no (opens the mail client — test only `mailto`) |

**Commands with no `AppCore` method and no test:** `check_update`, `install_update`, `uninstall_app` (only `prepare_uninstall` is tested), `read_license`, `log_frontend_error` (`clip_log_text` aside).

**Thinly tested (one test call each):** `add_appointment`, `set_appointment_status`, `reassign_document`, `delete_note`, `system_info`, `disable_backup`.

**Phone routes:** every route has at least one test (`GET /`, `/app.js`, `/nacl.js`, `/abbina`, `/paziente`, `/attesa`, `/file`, `/scheda` incl. `outcomeOf`, `/fine`), plus 409 replay, 421 Host, `TooManyFailures`, `PairingExpired`, `PhoneLocked`. Not seen in tests: a `/file` retry with the **same request id and a different file** (digest excludes the file bytes), and `/attesa` replays never counting towards `MAX_FAILURES`.

## 4. What pass 2 should hit first (ranked)

1. **Lock state across all 78 commands.** One table-driven test: lock (and lock mid-operation via a second epoch) then call every command; expect `LOCKED` except the by-design list (`status`, `setup_vault`, `unlock`, `lock_vault`, `recover_vault`, `phone_stop`, `phone_status`, `problem_report`, `get_preferences`, `verify_backup`, `restore_backup`, `check_update`, `read_license`, `log_frontend_error`). Reason: High per rubric if any slips; centralised guards make it cheap to prove.
2. **Phone write paths (`/scheda`, `/file`).** Patient not opened, patient opened then the PC switched, agenda disabled, lock between decrypt and save (`alive` checked before the cache lookup at :754 and inside `save_phone_file`), idempotency cache with same id / different content. Reason: only network-reachable code; release blockers 4–5.
3. **Migration path 10 → 14 on real archives.** Fixtures stop at schema 10; schemas 11, 12, 13 shipped in v0.4.0, v0.7.0, v0.9.0 and V14 is unreleased. Reason: blocker 6, and V14 is new since the last release.
4. **Writes without an audit row.** `set_trash_settings` (enables automatic irreversible purge), appointments with no patient (add/update/status/hard delete), `set_preferences`, `set_print_templates`. Reason: rubric High "a write that skips the audit log" — needs a decision on intent (these are not patient rows).
5. **Recovery-key two-step flow (new since 0.9.0).** `regenerate_recovery_key` → lock → `confirm_recovery_key` must fail; crash between `commit_recovery` write and rename; audit failure after commit only logged (mod.rs:374). Reason: crypto/keystore area, new code.
6. **Restore / verify backup.** `restore_backup` only while locked; a copy that won't open must leave the current archive in place; `verify_backup` works locked and shares the throttle. Reason: blocker 2 (backup/restore).
7. **Untested `AppCore` methods** in section 3 (templates, appointments update/delete, tooth/privacy) — cheap functional tests.
8. **Export destinations.** `check_plain_dest` with junctions / UNC / `\\?\` paths into the data dir. Reason: path traversal on export is High.

## 5. Findings

No test failed in the baseline. The following were observed while building the inventory.

### P1-1 · Low · Verified Bug · Migration fixtures missing for three released schemas
- **Where:** `src-tauri/fixtures/archivi/` (contains only `v0.1.0`, `v0.2.0`, `v0.3.0`); `src-tauri/src/db/upgrade_tests.rs:31-33`
  ```rust
  Release { tag: "v0.1.0", schema: 2, clinical: false, dental: false },
  Release { tag: "v0.2.0", schema: 7, clinical: true, dental: false },
  Release { tag: "v0.3.0", schema: 10, clinical: true, dental: true },
  ```
- **Evidence:** schema per tag, from `git show <tag>:src-tauri/src/db/schema.rs`: v0.4.0 = 11, v0.7.0 = 12, v0.9.0 = 13 (main = 14). `fixtures/archivi/LEGGIMI.md:20`: "Va fatto per ogni release che aggiunge una migrazione, subito dopo averla pubblicata."
- **Impact:** an archive created by v0.4.0–v0.9.0 (the installed base) is never opened by a test; a migration (11→14) that loses a field would not be caught. This is a gap in the guard for release blocker 6, not a known data loss.
- **Fix idea:** generate fixtures with the v0.4.0, v0.7.0 and v0.9.0 binaries using `fixtures/archivi/generatori/` (needs those builds; fixtures are read-only for the audit, so this is for the user).
- **Regression test:** add the three `Release` rows in `upgrade_tests.rs`.

### P1-2 · Low · Needs human check · The "mock not in the installer" check does not guard PRs or the installer build
- **Where:** `.github/workflows/sito.yml:49-51` is the only place; `.github/workflows/controlli.yml` has no equivalent. `sito.yml` triggers on push to `main` with a `paths` filter (`sito.yml:11-14`) and after a release.
- **Evidence:** `grep -n 'ABCD-EFGH\|mock\|__DEMO__' .github/workflows/*.yml` → only `sito.yml:49` and `:51`.
- **Impact:** a PR that makes `src/api/mock.ts` reachable in production passes CI; the check fires after merge, and only if the changed paths match the filter. Whether `scripts/release.ps1` runs its own check could not be verified: reading that file is denied by the audit kit's settings.
- **Fix idea:** move the `dist/assets` grep into `controlli.yml` (job frontend), after `npm run build`.
- **Regression test:** CI step in `controlli.yml`.

### P1-3 · Low · Verified Bug · Two `AppCore` commands with no test at any layer
- **Where:** `commands/dental.rs:81` `print_templates`, `:86` `set_print_templates`.
- **Evidence:** `grep -rnE '\.(print_templates|set_print_templates)\(' src-tauri/src` → only `commands/tauri_api.rs:865` and `:871`.
- **Impact:** validation and size limits of `modelli.json` (plaintext, free text that may hold patient data if the user types it) are untested.
- **Fix idea / regression test:** tests in `commands/tests.rs` (pass 2).

### Leads for later passes (not findings yet)
- `set_trash_settings` writes no audit row (trash_settings.rs:41-44); appointments without a patient write none (db/appointments.rs:180, :218, :229) — pass 3/4, needs intent.
- `/file` idempotency digest excludes the file bytes (phone/mod.rs:746, comment says on purpose) — pass 3.
- `/attesa` replays are never counted (phone/mod.rs:731, documented) — pass 3, check it cannot be used to hold the single-threaded server.
- `confirm_recovery_key` only logs a failed audit write (commands/mod.rs:373-375) — pass 3.
- `check_update` has no lock check (network call while locked) — pass 3, needs intent.
