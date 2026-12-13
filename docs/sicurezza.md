# MedNagement: architettura di sicurezza

Come MedNagement protegge i dati dei pazienti, per chi vuole verificarlo nel codice. Per una
descrizione non tecnica, da allegare al registro dei trattamenti, c'è la
[scheda tecnica privacy](privacy-scheda-tecnica.md).

## Gerarchia delle chiavi

Lo schema di [`src-tauri/src/crypto/mod.rs`](../src-tauri/src/crypto/mod.rs).

```mermaid
flowchart LR
    PW["Password<br/>min. 10 caratteri"] --> A["Argon2id<br/>64 MiB · 3 passate"]
    RK["Chiave di recupero<br/>160 bit, solo su carta"] --> A
    A -- KEK --> W["AES-256-GCM<br/>unwrap, header in AAD"]
    W --> MK[["Master key<br/>32 B casuali<br/>vault.meta e vault.recovery"]]
    MK --> H["HKDF-SHA256"]
    H --> DB["Chiave database<br/>SQLCipher, AES-256"]
    H --> FK["Chiave file"]
    FK -- "HKDF(salt del file)" --> F["Chiave per documento<br/>AES-256-GCM STREAM-BE32"]
    H --> AK["Chiave registro<br/>catena HMAC-SHA256"]
```

- **Una master key, due modi per aprirla.** `vault.meta` la custodisce cifrata con la chiave
  derivata dalla password, `vault.recovery` con quella derivata dalla chiave di recupero
  (stesso formato, vedi [`recovery.rs`](../src-tauri/src/crypto/recovery.rs)). Cambiare password
  o rientrare con la chiave di recupero vuol dire ricifrare 32 byte: database e documenti non
  si toccano.
- **Parametri difesi.** I parametri di Argon2id letti da `vault.meta` sono limitati a un
  intervallo sicuro (niente downgrade, niente richieste di memoria assurde) e l'header è
  autenticato come AAD: alterarlo fa fallire l'apertura.
- **Chiavi solo in RAM**, azzerate quando non servono più (`zeroize`).

## Documenti cifrati (`.enc`)

```text
"DENC" | ver u8 | chunk_size u32 LE | file_salt[16] | nonce_prefix[7]   ← header (32 B)
blocco_0 | blocco_1 | ... | blocco_ultimo     (ognuno: ciphertext + tag GCM da 16 B)
```

- Una chiave per file: `HKDF(chiave file, salt = file_salt)`. Nessun riuso di nonce possibile.
- Cifratura a blocchi da 1 MiB (STREAM-BE32): il nonce di ogni blocco è
  `prefisso ‖ contatore u32 BE ‖ flag ultimo blocco`, quindi riordinare, togliere, aggiungere
  o troncare blocchi fa fallire il tag.
- L'AAD di ogni blocco è `header ‖ id del documento`: due file non si possono scambiare tra loro.
- Dimensione e SHA-256 si verificano a ogni apertura.
- I documenti si decifrano in streaming in Rust e si mostrano **solo in memoria**: anche file da
  gigabyte non passano dalla WebView, e nessuna copia in chiaro finisce su disco. TIFF e DICOM
  si convertono in PNG in memoria ([`preview.rs`](../src-tauri/src/preview.rs)).

## Registro degli accessi

Tabella a sola aggiunta nel database cifrato. Ogni riga è legata alla precedente da un HMAC-SHA256
con una chiave dedicata, e un checkpoint esterno al database ricorda l'ultimo anello: modifiche,
cancellazioni e troncamenti vengono rilevati e segnalati all'apertura. Il registro contiene solo
identificativi, mai nomi o dati clinici.

## Superficie d'attacco

- **CSP** della WebView (`tauri.conf.json`): `default-src 'self'`, `connect-src` solo verso
  l'IPC di Tauri, nessuna risorsa remota.
- **IPC stretto**: l'interfaccia passa a Rust solo percorsi e identificativi; è Rust ad aprire,
  cifrare e decifrare i file.
- **Permessi Tauri minimi**: solo le finestre native di apertura e salvataggio.
- Menu contestuale della WebView disattivato ("Salva immagine con nome" salverebbe in chiaro).
- **Aggiornamenti firmati** con minisign: la chiave privata non sta nel repository, e un
  aggiornamento con firma non valida viene scartato.
- **Log diagnostici** con soli nomi dei comandi, codici d'errore e durate.

## Modello delle minacce

| Minaccia | Difesa |
|---|---|
| Furto del PC o del disco del backup | Database SQLCipher e documenti `.enc`: senza password o chiave di recupero non si leggono. |
| Password provata per tentativi | Argon2id a 64 MiB per tentativo; dopo 5 errori un'attesa crescente fino a 5 minuti, anche riavviando l'app. |
| Documenti alterati, troncati o scambiati | Tag GCM per blocco, id del documento nell'AAD, dimensione e SHA-256 verificati a ogni apertura. |
| Registro degli accessi manomesso | Catena HMAC con checkpoint esterno, verificata all'apertura. |
| Esfiltrazione dalla WebView | CSP restrittiva, nessuna risorsa remota, permessi Tauri minimi. |
| Aggiornamento contraffatto | Firma minisign verificata prima dell'installazione. |
| Postazione lasciata aperta | Blocco dopo 5–30 minuti di inattività e subito con Win+L, cambio utente o sospensione. |

### Fuori dal perimetro

- **Un PC già compromesso**: malware, keylogger o un amministratore malevolo possono leggere la
  password o ciò che l'app mostra.
- **L'archivio aperto e incustodito**: chi ha davanti lo schermo sbloccato vede ciò che vede lo
  studio.
- **L'attribuzione alle persone**: c'è una sola password per lo studio. Il registro dice *cosa* e
  *quando*, non *quale persona*.
- **Lo ZIP esportato** per il paziente è in chiaro, per scelta: va consegnato e poi cancellato.

### Requisiti operativi

- **Backup su un disco esterno o di rete.** Di serie va sullo stesso disco dei dati: protegge dagli
  errori, non da guasti, furti o ransomware.
- **Chiave di recupero su carta**, in un luogo sicuro. Persa insieme alla password, i dati non si
  recuperano: è il prezzo della cifratura.
- **Windows in ordine**: account con password, BitLocker, aggiornamenti e antivirus attivi.

## Verifiche

- `cargo test`: crittografia (formati, manomissioni, limiti dei parametri), database, migrazioni,
  comandi, backup.
- Migrazioni provate anche su archivi reali delle release pubblicate
  (`src-tauri/fixtures/archivi`).
- Vitest e Playwright sull'interfaccia, `cargo audit` sulle dipendenze: tutto in CI a ogni pull
  request ([`controlli.yml`](../.github/workflows/controlli.yml)).
