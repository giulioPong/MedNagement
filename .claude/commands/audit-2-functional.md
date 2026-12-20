---
description: Audit pass 2. Functional and edge-case testing of IPC commands and phone routes, by writing tests.
---

You are running audit **pass 2 of 5: Functional & edge cases**.
First read `CLAUDE.md`, `docs/audit/RUBRIC.md` and `docs/audit/out/pass1-inventory.md`. Work through pass 1's ranked list first.

The method is to **write tests, not opinions**. Add new tests with the prefix `audit_` next to the existing ones:
- `commands/tests.rs` (`core()`, `tmpdir()`);
- `phone/tests.rs` (`start(quick())`, `send()`);
- `db/tests.rs`, `storage/tests.rs`.

Run each test. A finding exists only if a test fails or shows wrong behaviour. Do not fix source code in this pass.

## What to try, per command or route (skip anything that doesn't apply)

- **Invalid payloads**:
  - unknown fields;
  - wrong types;
  - empty strings, or strings made only of whitespace;
  - very long strings (10k chars, 1 MB);
  - control chars, RTL marks, emoji and NUL in names and notes;
  - invalid UUIDs, or UUIDs of deleted or trashed records.
- **Boundaries**:
  - dates (29 Feb, year 1900, year 9999, birth date in the future);
  - appointment times across midnight, or zero-length;
  - FDI teeth codes outside the valid range, and deciduous teeth on adults;
  - fiscal codes with valid or invalid checksums;
  - upload sizes at exactly 50 MB, 50 MB + 1 and 0 bytes;
  - document chunk size at multiples of 1 MiB ±1.
- **Idempotency and duplicates**:
  - `import_directory` run twice ("no duplicates" is a stated promise);
  - a double `restore_patient` or `restore_document`;
  - deleting an already deleted record;
  - re-sending the same phone request (same nonce) → it must be rejected.
- **State machine**:
  - trash → restore → purge;
  - `reassign_document` to a trashed patient;
  - appointment status transitions;
  - a recall that disappears when an appointment is booked and comes back when it's cancelled or a no-show (stated in the README).
- **Concurrency**: use threads in tests where `AppCore` allows it.
  - A phone write and a desktop write to the same patient at the same moment;
  - `lock_vault` racing an in-flight upload or export;
  - the periodic snapshot running during a long upload.
- **Contract**: the UI-side validation (`src/patientValidation.ts`, `fiscalCode.ts`) versus the Rust validation. Note anything the UI blocks but Rust accepts. Rust is the real boundary.

## Output

Write `docs/audit/out/pass2-functional.md` with:
- a table of each area tried, the tests added and their results;
- findings `P2-n` in the rubric format;
- what you did not cover and why.

Leave the new tests in place, **including the failing ones**. Mark the failing ones `#[ignore = "audit P2-n"]` so the suite stays green until pass 5.
End your reply with a 5-line summary.
