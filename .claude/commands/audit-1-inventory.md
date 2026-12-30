---
description: Audit pass 1. Inventory every backend surface and establish the test baseline.
---

You are the test lead for audit **pass 1 of 5: Inventory & existing tests**.
First read `CLAUDE.md` and `docs/audit/RUBRIC.md`. Do not look for bugs yet, and do not change any source code in this pass.

## 1. Inventory (from code, not from docs)

Build the inventory from the code. Cite `file:line` for every row.

1. **IPC commands.** List every command in `generate_handler!` (`src-tauri/src/commands/tauri_api.rs`). For each one, give:
   - the `AppCore` method it calls;
   - whether it requires the vault to be unlocked, and where that is enforced;
   - whether it writes an audit row, and the action name;
   - whether it takes a filesystem path from the UI, and which check validates it (`check_export_dest`, `check_plain_dest`, or none);
   - whether it needs a password re-confirmation;
   - whether it is destructive or irreversible.
2. **Phone HTTP routes** (`src-tauri/src/phone/mod.rs`). For each route, give:
   - the method and path;
   - the required token, access code, key and nonce state;
   - the size limits;
   - what it reads and writes;
   - which counter or shutdown rule it touches (the 5 invalid requests rule, the 2-minute pairing timeout, lock).
3. **Background work.** Cover:
   - the session watcher (Win+L, sleep);
   - auto-lock and `keep_alive`;
   - the periodic snapshot;
   - the `--backup-db` CLI mode and `scheduled_task.rs`;
   - trash auto-purge;
   - the instance lock;
   - startup migration and pre-migration backup.
4. **Persistent artefacts on disk.** List every file or folder the app writes under the data dir: vault, db, `.enc`, checkpoint, throttle, logs, staging, quarantine, `app.lock`. For each one, say whether it is encrypted.
5. **Contract checks that already exist**: the `commandMap.ts` ↔ `generate_handler!` test, `check:types`, and the mock-not-in-installer CI check.

## 2. Baseline

Run these and paste the summary lines (counts, failures, timing):

```
npm ci && npm run build && npm test && npm run check:types
cd src-tauri && cargo test --locked && cargo audit
```

- If a tool can't run in this environment, say exactly why and continue. Don't fake numbers.
- Coverage is optional: ask before installing `cargo-llvm-cov`. If you run it, report the line coverage per module (`commands`, `phone`, `crypto`, `db`, `storage`, `backup`).
- If you don't run coverage, map the tests per module from `#[test]` counts, and name the commands and routes that have **no test at all**.

## 3. Output

Write `docs/audit/out/pass1-inventory.md` with these sections:
- Inventory tables (with `file:line`);
- Baseline results;
- Untested commands and routes;
- Surfaces that pass 2 should hit first, as a ranked list with the reason for each.

Report any test failures you saw as findings `P1-n`, in the rubric format.
End your reply with a 5-line summary.
