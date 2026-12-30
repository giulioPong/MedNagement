---
description: Audit pass 5. Verify findings, fix them with regression tests, re-run everything, and score.
---

You are running audit **pass 5 of 5: Verify, fix, lock in, score**.
First read `CLAUDE.md`, `docs/audit/RUBRIC.md` and every file in `docs/audit/out/`.

## 1. Challenge every Critical and High first

For each one, act as a sceptical reviewer trying to prove it **wrong**:
- Re-read the full call path, including centralised checks in `AppCore`, `keystore`, serde attributes (`deny_unknown_fields`) and the phone dispatcher.
- Re-run the failing test from a clean `cargo test --locked <name> -- --include-ignored`.
- If the code already handles it, mark the finding **Dismissed** and explain why.
- If you can, run this step as a **subagent that has not seen the earlier reasoning**. Give it only the finding text and the repo.

Make a list for the human to spot-check by hand: every Critical and High that survives, each with the exact command that reproduces it.

## 2. Fix, one finding at a time

For each surviving Verified finding, in severity order:
1. Remove the `#[ignore]` from its test, so it fails.
2. Make the smallest correct fix.
3. Make sure the test passes and the rest of its module still passes.
4. Write the regression test name into the finding.

Constraints:
- Don't touch fixtures. Don't weaken any assertion. Don't change public DTOs unless you have to; if you do, run `npm run gen:types` and update `commandMap.ts` and `mock.ts` if needed.
- Static Risks are not fixed in this pass unless they're cheap and obviously safe. Otherwise they go to the backlog.
- **Stop and ask the human** before any fix that changes the crypto format, the DB schema (it would need a new migration and fixture) or the behaviour of the phone protocol.

## 3. Re-run everything

```
npm run build && npm test && npm run check:types && npm run e2e
cd src-tauri && cargo test --locked && cargo audit
```

Repeat until everything is green. Run the fuzz target too, if the environment allows. Paste the summary lines.

## 4. Final report

Write `docs/audit/out/FINAL-REPORT.md` with these sections:

1. **Verdict**: `PASS` / `PASS WITH RISKS` / `FAIL – BLOCK RELEASE`. List every rubric blocker as hit or not hit, with a link to its evidence.
2. **Scores per area**: Functional, Security, Data and Reliability, Test baseline. Show the arithmetic from the rubric. The overall score is the minimum of the areas.
3. **Fixed**: ID, one line on what was wrong, the commit or diff summary, and the regression test.
4. **Open**: Verified items not fixed, Static Risks and Needs-human-check items, each with a suggested owner action.
5. **Dismissed**: ID and why.
6. **Coverage of the audit**: what was not tested and why (environment, time, out of scope).
7. **Human spot-check list**.

Do not commit or push. Show `git status` and `git diff --stat` at the end. Then stop for review.
