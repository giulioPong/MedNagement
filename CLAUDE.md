# MedNagement: notes for Claude

MedNagement is a single-user Windows desktop app built with Tauri 2: a Rust backend in `src-tauri/` and a React 19 + TypeScript UI in `src/`.
It stores dental patient records in a SQLCipher database, along with AES-256-GCM `.enc` documents and an HMAC-chained audit log.
The documentation, identifiers and test names are in Italian.

**This is real medical data software. Treat every patient field as GDPR special-category data.**

## What "the backend" is here

There is no web API, no Docker and no multi-user login. The surfaces that matter are:

| Surface | Where | How to exercise it |
|---|---|---|
| Tauri IPC commands (~75) | `src-tauri/src/commands/*.rs`, registered in `generate_handler!` in `commands/tauri_api.rs`; contract in `src/api/commandMap.ts` | Rust tests on `AppCore` (helpers `core()`, `core_with()`, `tmpdir()` in `commands/tests.rs`) |
| Phone LAN HTTP server (the **only** network-reachable code) | `src-tauri/src/phone/` routes `GET /`, `POST /abbina`, `/paziente`, `/file`, `/scheda`, `/fine` | Rust tests (`start(quick())`, `send(addr, raw_request)` in `phone/tests.rs`), fuzz target `fuzz/fuzz_targets/http.rs` |
| Crypto / keystore / recovery | `src-tauri/src/crypto/` | `crypto/tests.rs` |
| DB schema + migrations | `src-tauri/src/db/schema.rs`, fixtures in `src-tauri/fixtures/archivi/vX.Y.Z` | `db/upgrade_tests.rs` |
| Backup / restore / scheduled task | `src-tauri/src/backup.rs`, `scheduled_task.rs`, `commands/restore.rs` | `backup/tests.rs` |
| Storage, integrity, quarantine, import/export | `src-tauri/src/storage/` | `storage/tests.rs` |

`npm run e2e` runs Playwright against the **mock API** (`src/api/mock.ts`). It does NOT exercise Rust: never cite it as backend evidence.

## Commands (exact)

Run from the repo root unless noted. CI runs the Rust tests on Windows, because SQLCipher needs vendored OpenSSL and Strawberry Perl.

```powershell
npm ci
npm run build                 # tsc + vite build; REQUIRED before any cargo build/test (generate_context! needs dist/)
npm test                      # Vitest (UI)
npm run check:types           # TS types generated from Rust DTOs must be up to date
npm run e2e                   # Playwright, mock API only

cd src-tauri
cargo test --locked                           # all Rust tests (~270)
cargo test --locked phone::                   # one module
cargo test --locked -- --nocapture <name>     # one test, with output
cargo audit                                   # reads src-tauri/.cargo/audit.toml
cargo +nightly fuzz run --target x86_64-unknown-linux-gnu http -- -max_total_time=60   # Linux/WSL, from src-tauri/fuzz
```

The toolchain is pinned in `src-tauri/rust-toolchain.toml` (1.100.0). Do not change it.
Coverage is optional: `cargo llvm-cov --locked --html` from `src-tauri/`, after `cargo install cargo-llvm-cov`. Ask before installing it.

## Running the real app safely (sandbox)

The data folder is resolved by `default_data_dir()` (`backup.rs`) from the **`APPDATA` environment variable** → `%APPDATA%\com.p0ng.mednagement`.
On a machine with a real archive, ALWAYS redirect it:

```powershell
$env:APPDATA = "C:\mn-audit\appdata"   # throwaway; never the real profile
$env:MEDNAGEMENT_LOG = "debug"
npm run tauri dev
```

- Create a new archive in the sandbox with a throwaway password. Do not copy a real studio archive in.
- `src-tauri/fixtures/archivi/*` (password `archivio di prova`) are read-only migration fixtures. **Never modify them.** Tests copy them to temp dirs.

## Never do these during an audit

- Never point anything at a real archive (the real `%APPDATA%\com.p0ng.mednagement`, or a studio backup drive).
- Never invoke against a live app: `uninstall_app`, `install_update`, `check_update` (network), `open_problem_email`, or `configure_backup` / `run_backup_now` / `disable_backup` (they create or alter a **real Windows scheduled task**). Test these only through Rust unit tests with temp dirs.
- Never run `scripts/release.ps1`, sign, publish, or push.
- Never edit fixtures, `Cargo.lock` or `package-lock.json` unless a fix requires it, and say so if it does.
- Never weaken a test to make it pass.

## Audit workflow

The audit runs as separate passes, each started in a **fresh session** (`/clear` first):
`/audit-1-inventory` → `/audit-2-functional` → `/audit-3-security` → `/audit-4-data-reliability` → `/audit-5-verify-and-score`.
Each pass reads the earlier passes' output from `docs/audit/out/` and writes its own there.
The evidence rules, severity scale, release blockers and scoring are in `docs/audit/RUBRIC.md`. Read it at the start of every pass.
