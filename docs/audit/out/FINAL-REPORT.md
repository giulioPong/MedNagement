# MedNagement — final audit report

- **Audited commit:** `main` `00f2b10` (v0.9.0 + PR #59), branch `audit`.
- **Changes on the branch:** the audit tests plus the fixes below. Committed locally on `audit`, `fix/telefono-richieste-lente`, `fix/telefono-vpn` and `test/archivi-release-mancanti` (PRs 64–67).
- **PR #63 merged in:** it fixed P4-1, P3-4 and P3-3 independently. The four branches now contain it; where the two overlapped, its version was kept (details in §3). The audit passes did not cover the rest of PR #63.
- **Environment:** Windows 10 Pro, Rust 1.100.0 (pinned), Node 24, Strawberry Perl for SQLCipher, `APPDATA=C:\mn-audit\appdata`. The real app was never started, and no real archive or scheduled task was touched.
- **Pass reports:** [pass1-inventory.md](pass1-inventory.md), [pass2-functional.md](pass2-functional.md), [pass3-security.md](pass3-security.md), [pass4-data-reliability.md](pass4-data-reliability.md).

## 1. Verdict: **PASS WITH RISKS**

No release blocker is hit, and no finding is Critical or High. Two blockers could not be fully proven in this environment (5 and 8): see the notes in the table.

| # | Blocker | Status | Evidence |
|---|---|---|---|
| 1 | Verified Critical | not hit | no Critical in passes 1–4 |
| 2 | Verified High in crypto / keystore / phone / lock / audit / migrations / backup | not hit | P3-1 and P4-1 were challenged by an independent reviewer and confirmed **Medium** (§5) |
| 3 | Plaintext patient data outside the vault (temp, logs, cache, crash) | not hit | [pass 3, boundary E](pass3-security.md#boundary-e--leaks-held-static) |
| 4 | Phone change without token / key / nonce, or on a patient not opened | not hit | [pass 3, boundary B](pass3-security.md#boundary-b--phone-server-held-for-confidentiality-and-integrity-broken-for-availability-p3-2-interface-selection-weaker-than-the-doc-says-p3-4) and pass 2 `audit_telefono_su_scheda_non_aperta` |
| 5 | Panic reachable from the phone HTTP parser | not hit in tests; **fuzz not run here** (no nightly, no WSL). The CI `fuzz` job runs it on Linux | pass 3 |
| 6 | Migration fixture fails or loses data | not hit: all six fixtures (v0.1.0, v0.2.0, v0.3.0, v0.4.0, v0.7.0, v0.9.0) open and migrate without loss | [pass 4, migrations](pass4-data-reliability.md#migrations--held-for-the-fixtures-that-exist-gap-p1-1-confirmed) |
| 7 | Suite failing | not hit, all green (§3 of this report) | below |
| 8 | Mock or `__DEMO__` reachable in production | not hit in code read; the CI check runs only after merge, and `release.ps1` could not be read (P1-2, *Needs human check*) | pass 1 |

## 2. Scores per area

Deductions follow rubric §5 and count the findings **still open after the fixes**. The "before fixes" column shows the code as audited.

| Area | Before fixes | After fixes (arithmetic) |
|---|---|---|
| Functional | 10 − 1.5 (P2-1 M) − 0.5 (P2-2 L) − 0.5 (P1-3 L) = **7.5** | **10.0** |
| Security | 10 − 1.5 (P3-1 M) − 1.5 (P3-2 M) − 0.5 (P3-3 L) − 0.75 (P3-4 M, static ½) = **5.75** | **10.0** |
| Data and reliability | 10 − 1.5 (P4-1 M) = **8.5** | **10.0** |
| Test baseline | 10 − 0.5 (P1-1 = P4-2 L) = **9.5** | **10.0** |
| **Overall (minimum)** | **5.75** | **10.0** (no open finding; the *Needs human check* items in §4 are not scored) |

- No High is left as Static Risk or *Needs human check*, so no area is capped at 6.0.
- P1-1 is counted once, under Test baseline (before the fixes).

## 3. Fixed

| ID | What was wrong | Change | Regression test |
|---|---|---|---|
| P2-1 (Medium) | First and last names accepted NUL, ESC, CR and bidi/zero-width marks, which were copied as-is into `00_Scheda_paziente.txt` | `db/mod.rs`: `clean_patient_fields` refuses control and invisible format characters; `create_patient` now uses the same function as `update_patient_from` (`db/patients.rs`). `storage/export.rs`: the text record drops those characters too, for archives created before the fix | `commands::tests::audit_caratteri_di_controllo_nei_nomi_e_nelle_note`, `commands::tests::audit_nomi_con_caratteri_di_controllo_negli_export` |
| P3-1 (Medium) | A plaintext export could be written into the data folder (including `vault\`) through `\\localhost\C$\…`, because the guard compared path prefixes only | `commands/util.rs`: `check_plain_dest` also compares the **volume serial and folder index** (`GetFileInformationByHandle`) of every ancestor of the destination with the data folder. This catches shares, mapped drives and `subst` | `commands::tests::audit_p3_export_nella_cartella_dei_dati_da_una_condivisione` |
| P3-3 (Low) | `docs/sicurezza.md` said the phone does not receive the birth date; it does (to tell namesakes apart) | doc corrected; code unchanged | `commands::tests::audit_p3_telefono_campi_riservati_e_agenda_spenta` now asserts that the birth date is sent and the fiscal code and guardian are not |
| P4-1 (Medium) | "Verifica copia" and restore only checked that each `.enc` **existed**, so a damaged document in the backup passed as OK | `commands/restore.rs`: `inspect_copy` decrypts every document with `verify_all_checked`. The new DTO field `corrupted_files` (name from PR #63) is shown in `RestoreDialog.tsx` (types regenerated, mock updated) | `backup::tests::audit_p4_verifica_della_copia_non_controlla_i_documenti`, `backup::tests::audit_p4_copie_rovinate_e_ripristino_completo` |
| P3-2 (Medium) | A device on the Wi-Fi with no key could stall the paired phone: a half-sent `/abbina` held the single-threaded server for up to 90 s and was never counted | `phone/mod.rs`: connections that have sent nothing wait aside (max 16, 10 s) without blocking others; headers must arrive within 3 s in total; the `/abbina` body within 1 s. A stalled head or `/abbina` counts towards the 5 invalid requests. Branch `fix/telefono-richieste-lente` | `phone::tests::audit_p3_richiesta_lasciata_a_meta_non_ferma_il_server`, `phone::tests::audit_p3_connessioni_mute_non_fanno_aspettare`, `phone::tests::audit_p3_richieste_lente_ripetute_spengono_il_server` |
| P2-2 (Low) | An oversized body got a 413 without the rest being read, so the phone could see a network reset instead of the message | `phone/mod.rs` `linger`: after the 413 (paired phone only) the server stops writing and discards incoming data for at most 2 s | `phone::tests::audit_dimensioni_dei_file_ai_limiti` now requires the 413 |
| P3-4 (Medium, static) | With a full-tunnel VPN holding the default route with a private IP, the phone server bound to the VPN address | `phone/adapters.rs`: the default-route address is used only if it belongs to an Ethernet/Wi-Fi adapter that is not a VPN or an unknown virtual adapter by its description; otherwise a physical adapter is chosen, or none. Hyper-V external switches stay allowed. Merged with the longer VPN name list of PR #63; if Windows cannot list the adapters, the default route is used (PR #63 behaviour). Branch `fix/telefono-vpn`. Tested with a fake adapter list, not with a real VPN | `phone::adapters::tests::audit_p3_la_rotta_predefinita_di_una_vpn_non_si_usa`, `phone::adapters::tests::audit_p3_la_rotta_predefinita_dello_studio_resta_la_prima_scelta` |
| P1-1 = P4-2 (Low) | No upgrade fixtures for v0.4.0, v0.7.0 and v0.9.0 (schemas 11–13) | Archives generated with each release's own code, copied into `fixtures/archivi/` by the owner; existing fixtures unchanged. `upgrade_tests.rs` also checks the guardian, the search index and the appointments. Branch `test/archivi-release-mancanti` | `db::upgrade_tests::aggiornamento_da_v0_4_0`, `aggiornamento_da_v0_7_0`, `aggiornamento_da_v0_9_0` |
| P1-3 (Low) | No tests for print templates | covered by pass 2 | `commands::tests::audit_denti_e_modelli_di_stampa` |

Public DTO change: `RestoreReport.corruptedFiles: number`. Ran `npm run gen:types`. Updated `mock.ts`. `commandMap.ts` is unchanged (same command).

Behaviour change to note: verifying or restoring a copy now reads and decrypts every document, so it takes longer on a large archive. Measured on this PC with optimised code and local disks: 1 GB (25 documents) in 7 s; a USB backup disk will be slower. The restore dialog already shows a spinner and "può volerci qualche minuto", so no progress bar was added.

## 4. Open

| ID | Sev. / label | What | Suggested owner action |
|---|---|---|---|
| P1-2 | Needs human check | The mock/demo check runs only in `sito.yml` after merge | Confirm that `scripts/release.ps1` repeats it, or add it to the PR workflow |
| — | Needs human check | A corrupted or deleted `vault/unlock.throttle` resets the throttle | Within the threat model (offline brute force is possible anyway). Decide whether a corrupted file should count as "locked" |
| — | Needs human check | `set_trash_settings` (it can switch on automatic purge) writes no audit row | Decide whether settings changes belong in the access log |
| — | Needs human check | Cloud folders: exports show an overridable warning, "Save anyway" | Confirm this is intended for the full archive ZIP, and check that the backup folder picker warns too |
| — | Note | Rolling back DB + checkpoint together to an older copy is undetectable | By design (= restoring a backup) |

## 5. Dismissed / re-rated

- **P3-1 and P4-1 as High.** An independent reviewer that had not seen the earlier reasoning reproduced both and argued for Medium:
  - **P3-1:** the destination comes from the user's own save dialog. Reaching the data folder needs a deliberately typed admin-share path, so this is "validation with bounded impact", not attacker-controlled traversal.
  - **P4-1:** the restored archive opens; only the damaged document fails. The previous archive is set aside, not deleted. "Restore that can produce an archive that won't open" does not apply.
- Both were kept as Medium and are now fixed.
- Nothing was dismissed outright.

## Final run (after the fixes)

```
npm run build          ✓ built
npm test               Tests 269 passed (269)
npm run check:types    Tipi allineati alle DTO di Rust (73 file).
npm run e2e            6 passed (45.5s)
cargo test --locked    392 passed; 0 failed; 2 ignored
                       (ignored: scale measurement, pre-existing misura_registro_grande)
                       (on test/archivi-release-mancanti, with PR #63 merged in;
                       audit 384, fix/telefono-richieste-lente 387, fix/telefono-vpn 389, 0 failed)
cargo clippy           clean with -D warnings, on all four branches
npm run lint           clean (oxlint)
cargo audit            2 allowed warnings (chrono RUSTSEC-2026-0543, encoding RUSTSEC-2021-0153)
```

## 6. Coverage of the audit

- **Not run:**
  - fuzzing (no nightly toolchain or WSL here);
  - coverage (`cargo-llvm-cov` not installed, which needs your OK);
  - the real app and WebView (CSP, Tauri capabilities at runtime);
  - update download and signatures (network);
  - real scheduled task commands (forbidden);
  - a real VPN or multi-adapter machine;
  - disk-full simulation and killing the process mid-write;
  - Windows ACLs on the data folder.
- **e2e** runs against the mock API only and is not backend evidence.
- **Scale:** debug build, 5,000 patients, 50,000 documents. Every interactive list stays under 260 ms.

## 7. Human spot-check list

No Critical or High survived. Worth a look by hand anyway:

1. **P3-1 fix.** `cargo test --locked audit_p3_export_nella_cartella_dei_dati_da_una_condivisione -- --nocapture`. It needs the `C$` admin share enabled; on a machine without it the test skips.
2. **P4-1 fix.** `cargo test --locked audit_p4_ -- --nocapture`. Also try "Verifica copia" on a real (test) backup and judge whether the wait without progress is acceptable.
3. **P3-2 / P2-2 fix.** `cargo test --locked phone::`. Then try the phone link on the real studio Wi-Fi with a real phone: pairing, photos, a file just under 50 MB, and the page left open in the background (its spare connections now wait aside for up to 10 s).
4. **P2-1.** Check that no real patient name in use contains characters that are now refused, such as zero-width joiners in names written in non-Latin scripts.
