# Pass 3 — Security & access boundaries

- **Commit:** `00f2b10` + audit tests only. No source code changed.
- **Final suite:** `cargo test --locked` → **370 passed, 0 failed, 5 ignored** (`audit P2-1` ×2, `audit P3-1`, `audit P3-2`, `misura_registro_grande`).
- New tests this pass: 9 (`audit_p3_*`), 6 in `commands/tests.rs`, 3 in `phone/tests.rs`.
- Threat model read from `docs/sicurezza.md`. These limits are declared there and **not** reported as findings:
  - an active MITM on the studio Wi-Fi (`:134-141`);
  - appointments with no patient missing from the audit log (`:57-58`);
  - the exported patient ZIP being plaintext (`:164`);
  - a compromised PC (`:158`).

## Boundary A — locked vs unlocked: **held**

- **Every command while locked.** Pass 2 `audit_ogni_comando_rifiuta_l_archivio_bloccato` calls 62 `AppCore` methods after `lock()`: all return `LOCKED` and nothing is written. These run while locked by design:
  - `status`, `setup_vault`, `unlock`, `recover_vault`, `lock_vault`;
  - `phone_stop`, `phone_status`, `problem_report`, `get_preferences`;
  - `verify_backup`, `restore_backup` (restore is refused while *unlocked*, restore.rs:214);
  - `check_update`, `read_license`, `log_frontend_error`.

  None of them returns patient data. `verify_backup` needs the backup's password and shares the throttle (restore.rs:201).
- **Lock during a running operation.** Long operations re-check `still_current(epoch)` (commands/mod.rs:541) between chunks and items. Verified by:
  - pass 2 `audit_snapshot_durante_il_caricamento_e_blocco_durante_l_export`: the export returns `LOCKED` and leaves no file;
  - existing `upload_si_ferma_se_l_archivio_si_blocca_a_meta`, `viewer_ed_export_non_consegnano_nulla_se_la_sessione_finisce` and `export_di_un_documento_si_ferma_se_l_archivio_si_blocca`.
- **Key material.**
  - `Keys` holds `Zeroizing<[u8; 32]>` (crypto/mod.rs:146-154).
  - Phone secrets are `Zeroizing` (phone/mod.rs:415-420), and decrypted phone bodies and replies are `Zeroizing` (mod.rs:666-690, :459).
  - `open_document` returns `Zeroizing<Vec<u8>>` (documents.rs:242).
  - An operation already running keeps a clone of `Keys` until its next `still_current` check. This is bounded by one chunk or one item, and the clone is zeroised on drop.
  - Not zeroised: the patient-record text built for the ZIP export (`storage/export.rs:352`, `Vec<u8>`) — hardening only.
- **Throttle.** `audit_p3_limite_ai_tentativi_e_il_suo_file`:
  - 5 failures → `TOO_MANY_ATTEMPTS`, still active after a restart (new `AppCore`);
  - a corrupted or deleted `vault/unlock.throttle` lets the next unlock through (`commands/throttle.rs:24-28` treats an unreadable file as no attempts).

  **Within the threat model:** anyone who can write that file can also copy `vault.meta` and brute-force Argon2id offline, where no throttle applies. *Needs human check* only for the fail-open choice on a corrupted file.
- **Password re-checked in Rust.** `audit_p3_password_ricontrollata_in_rust`: these all return `WRONG_PASSWORD` with a wrong or missing password, and change nothing:
  - `purge_trash` (default setting), `set_trash_settings`, `export_archive_zip`;
  - `prepare_uninstall(delete_data)`, `change_password`, `regenerate_recovery_key`.

  All of these share the one unlock throttle: the 6th wrong password in a row is refused with `TOO_MANY_ATTEMPTS`.

## Boundary B — phone server: **held for confidentiality and integrity, broken for availability (P3-2); interface selection weaker than the doc says (P3-4)**

| Attack | Result | Evidence |
|---|---|---|
| No token / wrong token / reused token | 403 | existing `abbinamento_una_volta_poi_foto_cifrate` (token consumed), `lo_stesso_telefono_rientra_quante_volte_vuole_un_altro_no` |
| Second phone after pairing | 403, not counted | same tests; mod.rs:640 |
| Replayed nonce | 409, counted | existing test phone/tests.rs:255 |
| Truncated ciphertext, bit-flipped tag or body, short body | 400, counted; 5th → `TooManyFailures`; nothing saved | `audit_p3_cifrato_alterato_o_troncato_conta_come_tentativo` |
| Wrong `Host` (DNS rebinding) | 421 | existing `host_diverso_rifiutato` |
| Oversized head / body | 431 / 413 (body: see P2-2) | `http_rifiuta_richieste_ambigue`, pass 2 `audit_dimensioni_dei_file_ai_limiti` |
| Chunked / duplicate `Content-Length` | refused | existing `http_rifiuta_richieste_ambigue` |
| Slow request (head sent, body withheld) | **paired phone waits 9.9 s; not counted** | `audit_p3_richiesta_lasciata_a_meta_non_ferma_il_server` → **P3-2** |
| Patient not opened on the PC | refused | pass 2 `audit_telefono_su_scheda_non_aperta` |
| Birth date, fiscal code, guardian, other `patientId` via `contacts` | 422, unchanged | `audit_p3_telefono_campi_riservati_e_agenda_spenta` |
| Extra JSON fields / wrong types | 422 | pass 2 `audit_telefono_limiti_di_testo`; `deny_unknown_fields` commands/phone.rs:138 |
| Appointment / day while agenda disabled | 422, nothing written | `audit_p3_telefono_campi_riservati_e_agenda_spenta` |
| PDF sent as Photo / Paper | 415; name ignored, content decides | `audit_p3_foto_che_non_e_un_jpeg` |
| 5 invalid requests | server stops (`TooManyFailures`) | `troppi_tentativi_spengono_il_server`, `audit_p3_cifrato_…` |
| Fiscal code sent to the phone | no | `audit_p3_telefono_…` (card printed) |
| Birth date sent to the phone | **yes** | same test → **P3-3** |
| Bind address | default-route IPv4 if private, else first physical private adapter | phone/mod.rs:401-412, adapters.rs:18-24 → **P3-4** |
| Fuzz target `fuzz/fuzz_targets/http.rs` | **not run** | no nightly toolchain, no WSL distribution on this machine; CI job `fuzz` runs it for 60 s on Linux |

## Boundary C — IPC arguments: **broken for export destinations (P3-1), held elsewhere**

- **Destination tricks refused** (pass 2 `audit_export_verso_la_cartella_dei_dati_per_vie_traverse`, `audit_p3_destinazioni_strane`):
  - `..`, upper case, a `\\?\` prefix and an NTFS junction;
  - `\\.\NUL`, `\\.\PhysicalDrive0\…`, an unknown UNC server, a relative `NUL`, an empty path.
- `CON.zip` fails cleanly with `CLEANUP_FAILED`. A 633-character `\\?\` path works.
- **Admin share `\\localhost\C$\…` pointing into the data dir: accepted** → **P3-1**.
- **Quarantine names** (`audit_p3_quarantena_con_nomi_che_sono_percorsi`): `..\vault.meta`, `../vault.meta`, an absolute path, an empty name, `.enc` and `vault.meta` are all refused by `open_quarantined` and `restore_quarantined`. Names must be `<uuid>.enc` (storage/fsutil.rs:35-40, integrity.rs:95).
- **Source paths** (upload, import): symlinks are refused, and so is anything under the canonical vault (documents.rs:181-193, import.rs:97-103). A UNC alias of the vault would pass as well, but the only effect is re-encrypting ciphertext as a new document: no confidentiality impact.
- **Document IDs:**
  - The AAD binds `header ‖ document id`, so swapped or renamed `.enc` files fail: existing `chiave_o_document_id_sbagliati_falliscono` and `apertura_rileva_file_alterati_troncati_scambiati_o_mancanti`.
  - After a purge, `open_document` returns `NOT_FOUND` (pass 2 `audit_cestino_doppie_operazioni_e_definitivo`).

## Boundary D — crypto and integrity: **held** (existing tests, all passing in the final run)

- **Argon2 parameters clamped:** `limiti_parametri_argon2_letti_dal_file`.
- **Any byte changed in `vault.meta` blocks unlock:** `qualsiasi_byte_alterato_in_vault_meta_impedisce_lo_sblocco`.
- **`.enc` tampering** (reorder, truncate, append, swap, header edit) is caught by `alterazioni_del_file_vengono_rilevate`, `dimensione_blocco_nel_header_validata` and `decrypt_to_vec_rispetta_il_limite_e_non_restituisce_dati_parziali` (no partial plaintext).
- **Audit chain** (edit, delete, gap, truncation, wrong key, checkpoint) is caught by:
  - `audit_rileva_modifica_cancellazione_e_buchi`, `audit_troncamento_in_coda_visibile_solo_con_checkpoint_o_alla_scrittura_successiva`;
  - `audit_checkpoint_e_chiave_errata_non_validano`, `audit_tampered_indica_la_riga`;
  - `troncamento_del_registro_accessi_segnalato_allo_sblocco`, `riga_vecchia_alterata_scoperta_dal_controllo_completo`.
- **Rolling back the checkpoint *together with* the database** to an older copy is not detectable by design: that is a backup restore. *Needs human check*, consistent with the doc.
- **DB writes without an audit call.** An awk scan of every `db/*.rs` function containing `INSERT/UPDATE/DELETE` without `audit_append`, `log_audit` or `mark_audit` finds only:
  - `db/patients.rs:244` `touch_patient_opened`: the "recently opened" order, no patient data;
  - `db/settings.rs:31` `set_setting`, used by `set_trash_settings` and the audit full-check timestamp.

  Appointments with no patient are declared (`sicurezza.md:57-58`). `set_trash_settings` can switch on automatic, irreversible purging without an audit row. It is password-gated and logged by `tracing` (trash_settings.rs:44), and each automatic purge writes `PURGE_*` rows. *Needs human check* (Low): whether a settings change belongs in the access log.

## Boundary E — leaks: **held** (static)

- **Rust logs:**
  - every `tracing::` call with a variable logs a `code`, an `io::ErrorKind`, a count or a version (grep in pass 3);
  - none logs names, fiscal codes, emails, phones or document names;
  - `backup_config.rs:77` and `storage/recovery.rs:42` log an `io::Error` display, which may contain a filesystem path (no patient data).
- **Panic hook** (logging.rs:61-76): only `file:line` and the thread name, never the payload.
- **Frontend errors:** scrubbed in `src/errorReporting.ts:24-47` (paths, quoted text, fiscal codes, emails, dates, long numbers). Rust adds only length clipping and control-char removal (`clip_log_text`, tauri_api.rs:1015). Under the "compromised WebView" assumption the WebView already reads all data, so this is not an additional leak.
- **Errors to the UI:** existing `errori_serializzati_senza_dettagli_interni`. Phone error texts are fixed strings (commands/phone.rs:199-222).
- **Plaintext temp files:** `temp_dir` is used only by `scheduled_task.rs:113` (task XML, no patient data) and in tests. Previews are decoded in memory (`preview.rs`). Restore works in `ripristino-in-corso/` with encrypted files. Exports write their partial file in the chosen destination and remove it on failure (existing `export_fallito_non_lascia_zip_parziali`, `download_senza_registro_non_lascia_il_file_in_chiaro`).

## Findings

### P3-1 · Medium · Verified Bug · Plaintext export into the data folder through an admin-share path
- **Where:** `src-tauri/src/commands/util.rs:33-38`
  ```rust
  let parent_canon = fs::canonicalize(&parent).map_err(...)?;
  if let Ok(data) = fs::canonicalize(data_dir)
      && parent_canon.starts_with(&data)
  ```
  `canonicalize` of `\\localhost\C$\…` yields `\\?\UNC\localhost\C$\…`, which never `starts_with` `\\?\C:\…`.
- **Evidence:** `cargo test --locked audit_p3_export_nella_cartella_dei_dati_da_una_condivisione -- --ignored --nocapture`:
  ```
  cartella dei dati come condivisione: \\localhost\C$\Users\…\gestionale-cmd-04b99ea8-…
  export via UNC: zip None, documento None, file in chiaro nella cartella dei dati:
    ["…\\vault\\paziente.zip", "…\\logs-rx.jpg"]
  ```
- **Impact:** the guard meant to keep plaintext out of the data folder is bypassed. Both `export_patient_zip` and `export_document` can write into it, including `vault\`. The same holds for any path that reaches the folder through a share or a mapped network drive.
  - The nightly backup copies only `.enc`, `vault.meta`, `vault.recovery` and `archive.id` (backup.rs:488-540), so the stated reason for the guard is not reached.
  - What remains is plaintext patient data in a folder the user does not look at.
  - Not rated High because the destination is still one the user (or the WebView) chose. Rubric line "path traversal on export" — pass 5 to confirm the rating.
- **Fix idea:** compare volume identity instead of path prefixes. Use `same_file::Handle` or `GetFileInformationByHandle` (volume serial and file index) on each ancestor of the destination against the data dir. Alternatively, refuse any destination whose canonical form starts with `\\?\UNC\` when it resolves to a local share (`\\localhost`, `\\127.0.0.1`, the machine name).
- **Regression test:** `commands::tests::audit_p3_export_nella_cartella_dei_dati_da_una_condivisione` (ignored `audit P3-1`).

### P3-2 · Medium · Verified Bug · Anyone on the LAN can stall the phone link without a key, and it is never counted
- **Where:** `src-tauri/src/phone/mod.rs:560-575` and `:617-618` → `:666-673`. The server handles one connection at a time. `/abbina` reads the body (`open_box`) before any credential check. A read that times out ends as `HttpError::Io` → `Outcome::Ok` (not a failure). Timeouts: head 3 s per read, body 10 s per read (`READ_TIMEOUT`, :91), 90 s per request (`REQUEST_DEADLINE`, :90).
- **Evidence:** `cargo test --locked audit_p3_richiesta_lasciata_a_meta_non_ferma_il_server -- --ignored --nocapture`:
  ```
  risposta al telefono abbinato dopo 9.9024565s (stato 200)
  il telefono abbinato ha aspettato 9.9024565s per una richiesta lenta di altri
  ```
  The server was still running afterwards: the stall did not count towards `MAX_FAILURES`.
- **Impact:** a guest on the same Wi-Fi with no QR, token or key can keep the phone link unusable. Sending one byte every < 10 s holds a connection for 90 s, and the next connection takes over, indefinitely. Uploads and notes time out on the phone. Only availability is affected; no data. The doc promises a shutdown "dopo 5 richieste non valide" (`sicurezza.md:82`), and these requests never count.
- **Fix idea:**
  - count a request that hits a timeout or deadline as `Failure`;
  - shorten the per-read timeout before pairing;
  - give `/abbina` a short total deadline (it is 72 bytes);
  - optionally accept connections on a small worker pool so one slow client cannot block the paired phone.
- **Regression test:** `phone::tests::audit_p3_richiesta_lasciata_a_meta_non_ferma_il_server` (ignored `audit P3-2`).

### P3-3 · Low · Verified Bug · The phone receives the birth date, while the security doc says it doesn't
- **Where:** `src-tauri/src/commands/phone.rs:182-183` (`/// Solo da mostrare: si cambia dal computer.` `birth_date: String,`) and :300 (follow target). Compare with `docs/sicurezza.md:99-100`: "Data di nascita, codice fiscale e tutore si cambiano solo dal computer: il telefono non li riceve e non li può toccare."
- **Evidence:** `audit_p3_telefono_campi_riservati_e_agenda_spenta` prints the decrypted card:
  `{"lastName":"Rossi","firstName":"Mario","birthDate":"1980-05-12",…}`. Writes are refused (422), as documented.
- **Impact:** one more identifier on a device that can be lost while linked. The code is intentional (it tells namesakes apart); the documentation is wrong.
- **Fix idea:** correct `sicurezza.md` ("non li può toccare; vede solo la data di nascita, per distinguere gli omonimi"), or drop the field if it isn't needed.
- **Regression test:** extend `audit_p3_telefono_campi_riservati_e_agenda_spenta` to assert whichever is decided.

### P3-4 · Medium · Static Risk · With a full-tunnel VPN, the phone server binds to the VPN address
- **Where:** `src-tauri/src/phone/mod.rs:401-412`
  ```rust
  pub fn lan_ipv4() -> Option<Ipv4Addr> {
      default_route_ipv4().or_else(adapters::private_ipv4)
  ...
      IpAddr::V4(v4) if v4.is_private() => Some(v4),
  ```
  The virtual and VPN adapter filter (adapters.rs:24) applies only to the fallback. When a VPN with a private address (WireGuard, OpenVPN, corporate 10.x) holds the default route, `default_route_ipv4` returns that address first.
- **Evidence:** code reading only; no VPN available here.
- **Impact:** the port opens on the VPN network, reachable by other VPN peers, against `sicurezza.md:79-80` ("mai su VPN o indirizzi pubblici"). The QR then also shows an address the phone can't reach, so the feature fails visibly. Exposure is limited to the pairing window or link lifetime, with the same crypto protections.
- **Fix idea:** check the default-route address against the adapter list (`adapters::private_ipv4` logic: physical Ethernet/Wi-Fi only, not virtual or VPN) before accepting it.
- **Regression test:** unit test on the selection function with a fake adapter list where the default route is a WireGuard adapter.

## Release-blocker mapping (rubric §4)

| Blocker | Status after pass 3 |
|---|---|
| 1 Verified Critical | none |
| 2 Verified High in crypto / keystore / phone / lock / audit / migrations / backup | none (P3-2 is Medium, phone availability; pass 5 to confirm) |
| 3 Plaintext patient data on disk outside the vault (temp, logs, cache, crash) | none found. P3-1 writes plaintext only where an export was requested, though into the data folder |
| 4 Phone change without valid token/access/key/nonce, or on a patient not opened | held |
| 5 Panic reachable from the phone HTTP parser | none seen in tests; **fuzz not run here** |
| 6 Migration fixtures | pass 4 |
| 7 Suite failing | green (370 / 0 / 5 ignored) |
| 8 Mock reachable in production | not re-checked here (P1-2) |

## Not tested
- Fuzzing (no nightly or WSL here).
- A real VPN or multi-adapter machine (P3-4 is static).
- WebView-side CSP and Tauri capabilities at runtime: the app was not launched.
- Windows ACLs on the data folder.
