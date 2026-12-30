---
description: Audit pass 4. Transactions, migrations, queries, backup/restore and recovery from failure.
---

You are running audit **pass 4 of 5: Data & reliability**.
First read `CLAUDE.md`, `docs/audit/RUBRIC.md` and the earlier outputs in `docs/audit/out/`.
Tests use the `audit_` prefix. Do not fix source code in this pass.

## Transactions and atomicity

- For every command that writes more than one row or file, find the transaction boundary: DB row plus `.enc` file plus audit row. Examples are uploads, import, reassign, purge, restore and saving the anamnesis.
- Inject failures in the middle of an operation and check what is left behind. Ways to do it: a closure or hook if one exists, a read-only target dir, a file deleted between steps, or a panic in a test double. Expected: no orphan `.enc` files, no DB row pointing at a missing file, no audit row for work that didn't happen (and the reverse). Check whether `verify_archive` / integrity / quarantine detects whatever is left.
- Check how a crash during a write is handled: the WAL mode and checkpointing, and what happens if the process is killed during `--backup-db` (`BACKUP_MARKER`, instance lock).

## Migrations

- Run `db/upgrade_tests.rs`. Then, for **each** fixture `v0.1.0`, `v0.2.0` and `v0.3.0`, check row counts and that each field round-trips after migration. Add a test for any field that isn't asserted yet.
- What happens if a migration fails halfway? Check that a pre-migration encrypted copy exists, that it can be restored, and that the user isn't left with a half-migrated DB.
- Opening a DB from a **newer** schema version with older code: is it refused cleanly?

## Queries and performance

- Look for N+1 patterns: loops in `db/*.rs` or `commands/*.rs` that run a query per patient or document (lists, stats, recalls, filters, search).
- Compare `schema.rs` indexes against the `WHERE`, `ORDER BY` and `JOIN` columns of the hot queries:
  - `search_patients`, `list_patients` with filters;
  - `list_recalls`;
  - `list_appointments` by day or week;
  - `get_stats`;
  - audit export.
- Use `EXPLAIN QUERY PLAN` in a test to prove a full scan.
- Run a scale test: seed about 5,000 patients and 50,000 documents with a cheap KDF, as the fixtures do. Time the hot queries and the startup integrity check. Report the numbers, and a **Low/Medium** finding only if a time is clearly bad (> 1 s for an interactive list).

## Backup, restore, recovery

- Full round trip: backup, then restore into a fresh sandbox data dir, then unlock with the password **and** with the recovery key. Every patient, document (by SHA-256) and audit row must be present, and the audit chain must verify.
- Corrupt backups must be rejected by `verify_backup` / `restore_backup` before they overwrite anything: a truncated DB, a missing `.enc` file, the wrong password, or a backup from a newer version.
- Disk full or a read-only destination during backup and export must leave a clear error and no partial "valid-looking" output.
- Cloud-synced destinations (OneDrive, Dropbox, Google Drive): the warning logic exists. Is it only a warning, and is that what's intended? Mark it `Needs human check`.

## Failure recovery and timeouts

- The phone server: check it never blocks the UI thread, that every socket has a deadline, and what happens when the phone disappears mid-upload (no partial document saved).
- `check_update` / `install_update`: handling of timeouts and bad signatures. Use unit level only, no network.
- Preview: DICOM or TIFF decode of malformed or huge images. Look for memory blow-up or panics (`preview.rs`), using small crafted inputs.

## Output

Write `docs/audit/out/pass4-data-reliability.md` with:
- findings `P4-n` in the rubric format;
- the scale-test timings table;
- what you did not cover.

Failing tests stay in place, marked `#[ignore = "audit P4-n"]`.
End your reply with a 5-line summary.
