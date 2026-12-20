---
description: Audit pass 3. Security, access boundaries, crypto, the phone server and data leaks.
---

You are running audit **pass 3 of 5: Security & access boundaries**.
First read `CLAUDE.md`, `docs/audit/RUBRIC.md`, `docs/sicurezza.md` (the stated threat model and the declared limits) and `docs/audit/out/pass1-inventory.md`.

This app has no multi-user model, so "User A reads User B's data" (IDOR/BOLA) becomes the boundaries below. Prove each boundary holds with a test, or break it with a test. Tests use the `audit_` prefix. Do not fix source code in this pass.

**Do not report the limits that `docs/sicurezza.md` already declares as new findings**, for example an active MITM on studio Wi-Fi without TLS. Only report them if the code is worse than what the document says.

## Boundary A: locked vs unlocked

- Call **every** command from pass 1's inventory while `Locked`. Each must return `ErrorCode::Locked`, or be explicitly allowed (`status`, `unlock`, `recover_vault` …). List any that return data or do work.
- Call `lock_vault` during an operation that is already running. After the lock, no key material or decrypted buffer should still be in use. Check `zeroize` usage on keys and plaintext buffers.
- Test the brute-force throttle: 5 failures followed by backoff, and the state persisting across restart (`vault/unlock.throttle`). Can deleting or editing that file reset it? If so, is that within the threat model?

## Boundary B: the phone server (the only network surface)

Using the `phone/tests.rs` harness, try each of these:
- no token, wrong token, or a reused pairing token;
- a second phone after pairing;
- a valid key with a replayed nonce, a truncated ciphertext, or a bit-flipped MAC;
- a wrong `Host` header (DNS rebinding);
- an oversized head (431) or body (413);
- chunked or duplicate `Content-Length`;
- slowloris-style partial requests, against the deadlines.

Also check these phone rules:
- `/scheda` and `/file` aimed at a patient **not opened on the desktop during the session** must be rejected;
- writing birth date, fiscal code or guardian from the phone must be rejected;
- extra JSON fields must be rejected;
- appointment writes must fail while the agenda is disabled;
- a non-JPEG sent as a "photo" must be rejected, judged by its content.

Check that the 5 invalid requests rule shuts the server down. Check that the server never binds to non-private or VPN interfaces (`phone/adapters.rs`, `mod.rs` around `is_private`). Run the fuzz target if the environment allows, and report crashes as findings.

## Boundary C: IPC arguments are untrusted (assume the WebView is compromised)

- Paths:
  - `..`, UNC paths (`\\server\share`), device paths (`\\.\`, `CON`, `NUL`), symlinks and junctions;
  - a destination inside the data dir;
  - a destination equal to the source;
  - long paths over 260 characters.
  Apply these to every export, import, upload, restore and verify-backup command. Read `check_export_dest` / `check_plain_dest` in `commands/util.rs` and try to get past them.
- Document IDs: can `open_document` or `export_document` reach a trashed or quarantined file, or the `.enc` of another patient, by ID games? The AAD binds the document ID. Confirm swapped `.enc` files fail.
- Destructive commands (`purge_trash`, the trash-password setting, `change_password`, `regenerate_recovery_key`): is the password really re-checked in Rust, not only in the UI?

## Boundary D: crypto and integrity

- Argon2 parameters read from `vault.meta` must be clamped (no downgrade, no huge memory). The header is used as AAD, so editing it must make unlocking fail.
- `.enc` files: try reorder, truncate, append, swap and header-edit. Each must fail, and none should produce a partial plaintext.
- The audit chain: edit a row, delete a row, truncate the table, roll back the checkpoint. Each must be detected on open. Is there any write path that skips `audit` (grep every DB write against the audit calls)?

## Boundary E: leaks

Leaks of fiscal code, names, email, phone numbers or paths into any of these:
- logs (`logging.rs`, `log_frontend_error`, `src/errorReporting.ts` scrubbing);
- `problem_report` and `export_logs`;
- panic messages;
- error strings returned to the UI or the phone.

Also look for plaintext temp files during preview, upload, import, export and restore. Grep for `tempfile`, `std::env::temp_dir`, `fs::write` and `File::create`, and check where each one writes.

## Output

Write `docs/audit/out/pass3-security.md` with:
- one section per boundary, saying held, broken or not tested, with evidence;
- findings `P3-n` in the rubric format;
- a list of which items match a **release blocker** from the rubric.

Failing tests stay in place, marked `#[ignore = "audit P3-n"]`.
End your reply with a 5-line summary.
