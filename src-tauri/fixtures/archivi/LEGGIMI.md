# Archivi di prova delle release pubblicate

Ogni cartella `vX.Y.Z` contiene un archivio **creato dal codice di quella release**, non simulato:

```text
vault.meta        chiave principale avvolta dalla password "archivio di prova"
gestionale.db     database SQLCipher allo schema di quella release
<uuid>.enc        documenti cifrati
```

I dati sono inventati (Mario Rossi, Anna Bianchi). I parametri Argon2 sono ridotti, come nei test,
perché i test restino veloci.

I test di `src-tauri/src/db/upgrade_tests.rs` copiano ogni archivio in una cartella temporanea, lo
sbloccano con la versione attuale, lo migrano e controllano che non si sia perso nulla. **I file qui
non vanno mai modificati**: rappresentano ciò che c'è sui computer degli studi.

## Aggiungere la release nuova

Va fatto per ogni release che aggiunge una migrazione, subito dopo averla pubblicata.

1. Crea un worktree sul tag: `git worktree add ..\wt-fixture vX.Y.Z`.
2. In fondo a `src-tauri/src/db/tests.rs` del worktree aggiungi un test `#[ignore]` chiamato
   `genera_archivio_di_prova`, che:
   - crea il vault con `create_vault_with_params("archivio di prova", KdfParams { m_kib: 8, t: 2, p: 1 })`
     e scrive `vault.meta`;
   - crea `gestionale.db` con `Db::create`;
   - scrive gli stessi dati delle release precedenti, più quelli che la release nuova sa salvare;
   - cifra i documenti con `encrypt_stream` accanto al database;
   - chiude con `PRAGMA wal_checkpoint(TRUNCATE)` e `journal_mode = DELETE`, così resta un solo file.

   I generatori delle release già fatte sono in `generatori/`: copia quello dell'ultima e
   aggiungi i dati nuovi.
3. Copia `dist` nel worktree, poi da PowerShell:

   ```powershell
   $env:FIXTURE_OUT = "<repo>\src-tauri\fixtures\archivi\vX.Y.Z"
   cd ..\wt-fixture\src-tauri
   cargo test --lib -- --ignored --exact db::tests::genera_archivio_di_prova
   ```

4. Aggiungi la release in `RELEASES` e un test `aggiornamento_da_vX_Y_Z` in `upgrade_tests.rs`, con i
   controlli dei dati nuovi.
5. Togli il worktree: `git worktree remove ..\wt-fixture --force`.
