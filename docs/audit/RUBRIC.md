# Audit rubric: evidence, severity, blockers, score

Every audit pass follows this file. If a pass prompt and this file disagree, this file wins.

## 1. Evidence rules (no evidence, no finding)

A finding counts only if it has **at least one** of:

- `file:line`, with the quoted line(s) and an explanation of the exact code path;
- a **failing test** you wrote, with the command and the failing output pasted (trimmed);
- an **observed response**: a raw HTTP request and response from the phone server, a `CommandError` / `ErrorCode` returned by an `AppCore` call, a SQLite row, or a file found on disk.

Rules:

- **Read before you claim "missing".** Before reporting missing validation, auth or lock checks, trace the call path through `commands/mod.rs`, `commands/util.rs`, `keystore`, the DTO deserialisation (`deny_unknown_fields`?) and the phone dispatcher. Many checks are centralised. If the check exists elsewhere, the finding is void.
- **Do not count test cases you did not run.** If the toolchain is unavailable (for example, no Windows or Perl for SQLCipher), say so and label the result `Static Risk`.
- **Report numbers as you found them.** Each pass states what it covered and what it did not.
- Mark anything unclear as `Needs human check`, not as a finding.

## 2. Labels

| Label | Meaning |
|---|---|
| **Verified Bug** | Reproduced against running code: a failing test or an observed response. |
| **Static Risk** | Spotted by reading code. Plausible, not reproduced. |
| **Needs human check** | Depends on intent, threat model or environment (for example, Windows ACLs). |

Use IDs `P<pass>-<n>` (for example, `P3-4`) so later passes can refer to findings.

## 3. Severity (for a medical-records app)

| Severity | Examples |
|---|---|
| **Critical** | Patient data readable without the password or key. Plaintext patient data written to disk. A phone request accepted without valid pairing or key. A silent data loss or corruption path. |
| **High** | A command works while `Locked`. The phone reads or writes a patient not opened during the session. A write that skips the audit log. Audit tampering left undetected. A panic reachable from the network. Path traversal on export. A migration that loses a field. Restore that can produce an archive that won't open. |
| **Medium** | Missing input validation with a bounded impact. Leaks in logs or crash reports (CF, email, phone, paths). Bypassing the brute-force throttle. Race conditions with recoverable effects. A missing index on a hot query. |
| **Low** | Hardening, unclear errors, perf on rare paths, test gaps. |

## 4. Release blockers: any one forces FAIL / BLOCK RELEASE

The numeric score cannot override these.

1. Any **Verified** Critical.
2. Any **Verified** High in: crypto, keystore, phone server, lock state, audit chain, migrations, backup/restore.
3. Plaintext patient data found on disk outside the vault: temp files, logs, WebView cache, or crash reports.
4. A phone request that changes data without a valid token, access code, key and fresh nonce, or that touches a patient not opened during the session.
5. A panic or crash reachable from the phone HTTP parser (fuzz or test).
6. Any migration fixture (`fixtures/archivi/v*`) that fails to open, or that loses data, with the current code.
7. `cargo test --locked`, `npm test`, `npm run check:types` or `cargo audit` failing on the audited commit, unless the failure is documented as environment-only.
8. The mock API (`src/api/mock.ts`) or `__DEMO__` code reachable in the production build.

## 5. Score (only meaningful if there are no blockers)

Start at **10.0 per area**. The areas are Functional, Security, Data and Reliability, and Test baseline.

| Finding | Deduction |
|---|---|
| Verified High | −3.0 |
| Verified Medium | −1.5 |
| Verified Low | −0.5 |
| Static Risk | half of the above, capped at −3.0 per area |

- The floor is 0. Overall = the lowest area score, not the average, so one weak area can't hide behind strong ones.
- If any High is still `Static Risk` or `Needs human check`, cap that area at **6.0** until it has been verified or dismissed.
- Show the arithmetic.

## 6. Finding format (use exactly this)

```markdown
### P3-2 · High · Verified Bug · Phone can write to a patient not opened this session
- **Where:** src-tauri/src/phone/mod.rs:612
- **Evidence:** test `phone::tests::p3_2_scheda_su_paziente_non_aperto` fails:
  `assert_eq!(resp.status, 403)` → got 200. Command: `cargo test --locked p3_2 -- --nocapture`
- **Impact:** …
- **Fix idea:** …
- **Regression test:** (file and test name, written in pass 5)
```

## 7. Output files

`docs/audit/out/pass1-inventory.md` … `pass4-data-reliability.md`, and `docs/audit/out/FINAL-REPORT.md`.
New tests written by the audit are named with the prefix `audit_` (or `p<pass>_<n>_`) so they are easy to find.
