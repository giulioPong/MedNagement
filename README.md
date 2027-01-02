<div align="center">

<img src="src-tauri/icons/icon.png" width="112" alt="Icona di MedNagement" />

# MedNagement

**Archivio documentale cifrato per studi dentistici.**
Schede dei pazienti, radiografie, consensi e preventivi in un unico posto: tutto sul PC dello studio, tutto cifrato, ogni accesso registrato.

![Tauri 2](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-2024-B7410E?logo=rust&logoColor=white)
![React 19](https://img.shields.io/badge/React-19-61DAFB?logo=react&logoColor=black)
![TypeScript](https://img.shields.io/badge/TypeScript-7-3178C6?logo=typescript&logoColor=white)
![SQLCipher](https://img.shields.io/badge/SQLCipher-AES--256-4FC4A3)
![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?logo=windows&logoColor=white)
[![Licenza Apache 2.0](https://img.shields.io/badge/licenza-Apache%202.0-D22128?logo=apache&logoColor=white)](LICENSE)
[![Controlli](https://github.com/giulioPong/MedNagement/actions/workflows/controlli.yml/badge.svg)](https://github.com/giulioPong/MedNagement/actions/workflows/controlli.yml)

**[Sito](https://giulioPong.github.io/MedNagement/)** · **[Prova la demo nel browser](https://giulioPong.github.io/MedNagement/demo/)** · **[Scarica per Windows](https://github.com/giulioPong/MedNagement/releases/latest)** · **[Architettura di sicurezza](docs/sicurezza.md)**

<img src="site/img/scheda.png" width="820" alt="Scheda di un paziente in MedNagement: allergie in rosso, denti da trattare, ultima visita, anamnesi e contatti." />

</div>

<table>
  <tr>
    <td width="50%"><img src="site/img/odontogramma.png" alt="Odontogramma FDI con lo stato dei denti" /><br/><sub><b>Odontogramma</b> FDI, anche dei decidui</sub></td>
    <td width="50%"><img src="site/img/anteprima.jpg" alt="Visualizzatore delle radiografie su fondo nero" /><br/><sub><b>Visualizzatore</b>: JPEG, PDF, TIFF e DICOM decifrati solo in RAM</sub></td>
  </tr>
  <tr>
    <td><img src="site/img/documenti.png" alt="Documenti del paziente divisi per categoria" /><br/><sub><b>Documenti</b> per categoria, trascinando file o cartelle</sub></td>
    <td><img src="site/img/diario.png" alt="Diario clinico con visite e richiami" /><br/><sub><b>Diario clinico</b> con denti, documenti collegati e richiami</sub></td>
  </tr>
</table>

<sub>Schermate dell'interfaccia vera con l'archivio simulato (dati inventati), rigenerate con <code>npm run screenshots</code>.</sub>

---

## Perché

In uno studio dentistico le radiografie finiscono spesso in cartelle sparse, i consensi in un faldone e i dati dei pazienti in un foglio di calcolo. MedNagement mette tutto in un archivio unico pensato per chi non è un informatico:

- **niente cloud**: i dati restano sul computer dello studio e nei suoi backup;
- **niente da configurare**: una password all'avvio, il resto lo fa l'app;
- **leggibile**: carattere Atkinson Hyperlegible, testo grande, tutto usabile da tastiera.

## In evidenza, per chi legge il codice

- **Cifratura a strati, nessun segreto su disco.** Argon2id → master key → HKDF-SHA256 deriva chiavi separate per database (SQLCipher), documenti e registro. I documenti sono cifrati con AES-256-GCM a blocchi da 1 MiB (STREAM, nonce con contatore e flag di fine) e decifrati in streaming in Rust: anche file da gigabyte non passano dalla WebView e non esistono copie in chiaro. Dettagli e modello delle minacce in [docs/sicurezza.md](docs/sicurezza.md).
- **Registro degli accessi a prova di manomissione.** Catena HMAC-SHA256 a sola aggiunta con un checkpoint fuori dal database: modifiche e troncamenti vengono rilevati all'apertura.
- **Contratto tra Rust e TypeScript verificato dai due lati.** I tipi delle DTO sono generati da Rust con `ts-rs` e la CI fallisce se non sono aggiornati (`npm run check:types`); un test Rust confronta [`commandMap.ts`](src/api/commandMap.ts) con i comandi registrati in `generate_handler!`, nomi e argomenti `Option` compresi.
- **Una sola interfaccia per app, test e demo.** Client vero e [API simulata](src/api/mock.ts) usano la stessa mappa dei comandi: la simulazione alimenta i test Playwright e la [demo pubblica](https://giulioPong.github.io/MedNagement/demo/), che è una build separata (`__DEMO__`). La CI controlla che il mock non entri mai nell'installer.
- **Migrazioni provate su archivi veri.** Ogni release con una migrazione aggiunge in [`src-tauri/fixtures/archivi`](src-tauri/fixtures/archivi) un archivio creato da quella versione; prima di migrare l'app salva una copia cifrata del database.
- **Log senza dati personali.** Degli errori dell'interfaccia si registrano tipo e posizione, e il testo solo se lo scrive il motore JavaScript, ripulito da codici fiscali, email, telefoni e percorsi; le source map restano fuori dall'installer, sono allegate alla release e [`decode-stack`](scripts/decode-stack.mjs) traduce gli stack.
- **Integrato con Windows senza privilegi.** Blocco immediato con Win+L, cambio utente o sospensione (regolabile); backup notturno con un'attività pianificata dell'utente; installer per utente, aggiornamenti firmati con minisign.
- **Dal telefono senza app e senza TLS, ma cifrato.** Un piccolo server HTTP sulla rete locale, acceso solo mentre un telefono è collegato: la chiave sta nel frammento dell'URL del QR (che il browser non invia mai), il telefono cifra con `nacl.secretbox` e Rust decifra con `crypto_secretbox`, anche le risposte con i dati della scheda; token monouso, accesso legato a un solo telefono, nonce mai ripetuti, Host verificato, `from_phone=1` nel registro degli accessi. Limiti dichiarati in [docs/sicurezza.md](docs/sicurezza.md).
- **Testato.** Oltre 300 test Rust (crittografia, migrazioni, comandi, backup), Vitest sull'interfaccia, Playwright end-to-end e `cargo audit`, a ogni pull request.

## Cosa fa

| | |
|---|---|
| 🗂️ **Schede dei pazienti** | Elenco ordinabile (più recenti, aperte di recente, cognome, età) e ricerca istantanea per cognome, nome o codice fiscale. **Filtri** per visite e richiami, età, denti da curare, privacy, recapiti e documenti, da combinare tra loro e con la ricerca. Ogni scheda ha quattro sezioni: **Panoramica**, **Odontogramma**, **Diario clinico** e **Documenti**, e si riapre sull'ultima consultata. La panoramica è divisa in riquadri: anamnesi (allergie, patologie, terapie, note cliniche), informativa privacy, recapiti che si copiano con un clic e dati anagrafici. Per i minori e le persone assistite si indica un **genitore, tutore legale o amministratore di sostegno**, con codice fiscale e recapiti. Le allergie compaiono in rosso sotto il nome, insieme a un breve riassunto clinico (denti da trattare, ultima visita, richiamo). |
| 🦷 **Odontogramma** | Schema dei denti (FDI, anche decidui) con lo stato di ognuno: carie, otturazione, devitalizzato, corona, ponte, impianto, da estrarre, mancante. Visite e documenti indicano i denti a cui si riferiscono e dal dente si ritrovano. |
| 🖨️ **Stampa e moduli** | Scheda del paziente (anche con il diario) e moduli già compilati, con il genitore o tutore quando c'è: consenso informato e informativa privacy, con testi modificabili nelle Impostazioni. Si stampano o si salvano in PDF; la copia firmata si carica con un clic. L'informativa firmata (data e documento) resta registrata nella scheda. |
| 📅 **Visite e richiami** | Il diario clinico raccoglie le visite: data, motivo, note, documenti collegati (si aprono con un clic) e data del richiamo. La pagina iniziale mostra i richiami scaduti da poco o in arrivo entro un mese. |
| 📱 **Dal telefono** | Si inquadra un codice QR una volta e il telefono, sul Wi-Fi dello studio, segue la scheda aperta sul computer: si scattano foto (anche più di fila), si fotografano documenti, si carica qualsiasi file, si scrive o si detta una nota di seduta e si correggono recapiti e anamnesi con il paziente davanti, e si fissa il prossimo appuntamento. Tutto arriva subito nella scheda giusta, anche se intanto sul computer se ne apre un'altra. Nessuna app e nessun internet: i dati sono cifrati sul telefono con una chiave che sta nel QR. Il collegamento dura finché non ci si disconnette, dal computer o dal telefono, o l'archivio si blocca. |
| 🩻 **Documenti** | Trascina file o intere cartelle nella scheda. Categorie colorate: Panoramica, Endorale, Scan 3D, Foto, Consenso, Preventivo, Certificato, Referto, Documenti cartacei, Altro. Ordinamento per data, nome, categoria o dimensione. |
| 🗓️ **Agenda** | Il giorno diviso in mattina e pomeriggio, con gli spazi liberi da cliccare, o la settimana in un calendario a colonne. Per pazienti con o senza scheda. Chi ha un appuntamento esce dai richiami e ci torna da solo se lo annulla o non si presenta. Chi non la usa la disattiva nelle Impostazioni. Nessuna sincronizzazione con calendari esterni e nessun messaggio ai pazienti. |
| 📊 **Pagina iniziale** | Si apre dopo lo sblocco e cliccando il logo: ricerca e nuovo paziente a portata di clic, pazienti e documenti in archivio, visite e schede nuove degli ultimi 12 mesi, richiami da fare, gli appuntamenti di oggi con il prossimo in evidenza e spazio occupato dall'archivio rispetto allo spazio libero sul disco del backup. I nomi compaiono solo nella giornata e nei richiami; i numeri sono conteggi, e aprirla non scrive nulla nel registro degli accessi. |
| 🔍 **Anteprima** | Visualizzatore a tutto schermo, a fondo scuro come un negatoscopio: zoom, negativo, luminosità, contrasto. JPEG, PNG, WebP, GIF, BMP, PDF e anche **TIFF e DICOM**, convertiti al volo in memoria (finestra DICOM, MONOCHROME1, TIFF a 16 bit). |
| 📦 **Importazione dello storico** | Importazione guidata di un archivio esistente organizzato in cartelle, con anteprima prima di scrivere e senza doppioni se la si ripete. |
| 🗑️ **Cestino** | Tutto si ripristina in qualsiasi momento. Di serie nulla si elimina da solo (la documentazione clinica va conservata per anni) e l'eliminazione definitiva chiede conferma e password. Nelle Impostazioni si può attivare lo svuotamento automatico (dopo 30 giorni – 1 anno) e togliere la password, confermando con la password stessa. |
| 📤 **Esportazione** | ZIP di un paziente con la scheda completa (anagrafica, anamnesi, diario clinico e appuntamenti, in testo e JSON) e tutti i documenti, per le richieste di accesso e portabilità dei dati (GDPR, artt. 15 e 20). La finestra propone la cartella Download e avvisa se quella scelta è sincronizzata con OneDrive, Dropbox o Google Drive. |
| 📋 **Registro degli accessi** | Ogni sblocco, password errata, apertura, modifica ed esportazione è registrata ed esportabile in CSV per Excel. Il registro contiene solo identificativi, mai nomi. |
| 🔄 **Aggiornamenti** | Controllo dopo lo sblocco, installazione solo su clic. Ogni aggiornamento è firmato: se la firma non corrisponde viene scartato. |

## Per lo studio

- [Sito e demo nel browser](https://giulioPong.github.io/MedNagement/): presentazione per gli studi e prova dell'interfaccia con dati inventati.
- [Guida per lo studio](docs/guida-studio.md): primo avvio, chiave di recupero, backup, cambio di computer, richieste dei pazienti.
- [Scheda tecnica per il registro dei trattamenti](docs/privacy-scheda-tecnica.md): come il programma tratta e protegge i dati, da allegare al registro (art. 30 GDPR) e alla documentazione delle misure di sicurezza (art. 32).

## Sicurezza

MedNagement tratta dati sanitari: la sicurezza non è un'aggiunta, è il modo in cui è costruito. Gerarchia delle chiavi, formato dei file cifrati e modello delle minacce sono in [docs/sicurezza.md](docs/sicurezza.md).

| Livello | Come |
|---|---|
| **Password** | Mentre la si sceglie una barra dice quanto è sicura; una semplice è ammessa. Argon2id (64 MiB, 3 iterazioni) deriva la chiave che apre la chiave principale. Dopo 5 tentativi sbagliati l'attesa cresce fino a 5 minuti, anche riavviando l'app. |
| **Chiave di recupero** | 160 bit casuali, stampati una volta su un foglio di emergenza (32 caratteri a gruppi di 4). Nessuna copia negli appunti. |
| **Password scoperta** | Su richiesta cambia la chiave principale e ricifra database e documenti, con stima del tempo, pausa e ripresa anche dopo aver chiuso il programma. |
| **Database** | SQLCipher: anagrafiche e metadati cifrati con AES-256. |
| **Documenti** | AES-256-GCM a blocchi, una chiave derivata per file; l'identificativo del documento è autenticato insieme al contenuto, quindi i file non si possono scambiare tra loro. Dimensione e SHA-256 verificati a ogni apertura. |
| **In memoria** | I documenti si decifrano solo in RAM, mai su disco; i buffer vengono azzerati. Il menu "Salva immagine con nome" della WebView è disattivato. |
| **Blocco** | Di serie dopo 15 minuti di inattività (da 5 a 30, o mai, dalle Impostazioni) e subito con Win+L o la sospensione del computer (con "Mai" si può togliere anche questo). Con il cambio utente e la disconnessione, sempre. |
| **Registro** | Catena HMAC a sola aggiunta, con un checkpoint: le righe recenti si verificano a ogni apertura, tutte subito dopo in sottofondo, e si confrontano con l'ultimo backup. |
| **Superficie d'attacco** | CSP restrittiva, nessuna risorsa remota nella WebView, permessi Tauri ridotti al minimo (solo le finestre di apertura e salvataggio). Nessuna porta in ascolto, tranne mentre un telefono è collegato: solo sulla rete locale, per un telefono e per le schede aperte sul computer, chiusa al blocco. |
| **Log diagnostici** | Nomi dei comandi, codici d'errore e durate; degli errori dell'interfaccia tipo e posizione nel programma, e il testo solo se è del motore JavaScript, ripulito. Niente dati dei pazienti, niente percorsi. 30 giorni. |

## Architettura

```mermaid
flowchart LR
    UI["Interfaccia<br/>React 19 + TypeScript"] -- "IPC Tauri<br/>(solo percorsi e id)" --> CORE["AppCore<br/>Rust"]
    CORE --> KS["KeyStore<br/>chiavi solo in RAM"]
    CORE --> DB[("gestionale.db<br/>SQLCipher")]
    CORE --> ST["vault/<br/>documenti .enc"]
    CORE --> AU["Registro accessi<br/>catena HMAC"]
    WIN["Win+L / sospensione"] -.-> CORE
    TEL["Telefono<br/>(rete dello studio)"] -- "HTTP, file e dati cifrati<br/>con la chiave del QR" --> CORE
    BK["--backup<br/>attività pianificata"] -.-> DB
```

L'interfaccia non legge mai i file: passa a Rust solo percorsi e identificativi. Rust apre, cifra e decifra in streaming, così anche file da gigabyte non passano dalla WebView.

### Struttura del codice

```text
src/                      interfaccia React
  screens/                schermate (pagina iniziale, ricerca, scheda, cestino, importazione, impostazioni)
  components/             visualizzatore, finestre di dialogo, campo data
  api/                    comandi verso Rust (e archivio simulato per lo sviluppo)
src-tauri/src/
  commands/               comandi Tauri: sessione, pazienti, documenti, impostazioni
  crypto/                 derivazione delle chiavi, cifratura dei file, chiave di recupero
  db/                     schema, migrazioni, ricerca, registro degli accessi
  storage/                cartella vault, upload, esportazione, verifica, quarantena
  phone/                  "Collega telefono": server HTTP locale, pagina e cifratura del telefono
  preview.rs              conversione TIFF e DICOM in PNG
  session_watcher.rs      blocco con Win+L e sospensione
  backup.rs               cartella dati, istanza unica, --backup e --backup-db
  scheduled_task.rs       attività pianificata di Windows per il backup notturno
  logging.rs              log diagnostici a rotazione
```

## Cartella dei dati

Tutto sta in `%APPDATA%\com.p0ng.mednagement`:

```text
vault\                    vault.meta, vault.recovery, documenti cifrati (*.enc), checkpoint del registro
  quarantine\             file senza scheda (mai cancellati in automatico)
gestionale.db             database SQLCipher
gestionale.db.pre-vN      copia cifrata fatta prima di ogni aggiornamento dello schema (mai cancellata in automatico)
archivio-sostituito-…\    archivio messo da parte da un ripristino (mai cancellato in automatico)
modelli.json              testi dei moduli da stampare, se personalizzati (in chiaro, senza dati dei pazienti)
backup-staging\           snapshot cifrato del database, al blocco e ogni 30 minuti
backup-last.json          esito dell'ultimo backup notturno, mostrato in Impostazioni
preferences.json          preferenze dell'interfaccia (testo, sfondo, orario dello studio); il blocco automatico vale solo dal database
logs\                     log diagnostici, un file al giorno, 30 giorni
```

## Backup notturno

Si attiva da solo alla prima apertura dell'archivio: cartella dell'utente di Windows (`C:\Users\<nome>\MedNagement-backup`, non Documenti, spesso sincronizzata con OneDrive) alle 19:00, con un primo backup subito. Da **Impostazioni → Backup** si cambiano cartella (meglio un disco esterno sempre collegato) e ora, o lo si disattiva (e l'app non lo riattiva da sola). L'app crea un'attività pianificata di Windows con l'utente attuale, senza privilegi di amministratore né password salvate. Se a quell'ora il computer è spento, il backup parte appena si riaccende. "Esegui backup adesso" fa la stessa copia subito.

Il backup va in `<cartella>\MedNagement-backup\`, con la stessa struttura della cartella dei dati. Schede e documenti sono cifrati; in chiaro ci sono solo i testi dei moduli da stampare:

```
gestionale.db, audit.checkpoint   copia coerente del database (con l'app aperta: il suo ultimo snapshot)
vault\                            chiavi avvolte e documenti .enc (si copiano solo i nuovi)
modelli.json                      testi dei moduli da stampare, se personalizzati
storico\AAAA-MM-GG\               il database degli ultimi 7 giorni
LEGGIMI.txt                       come rimetterlo in uso
```

Non serve la password: si copiano file già cifrati. L'attività avvia `mednagement.exe --backup "<cartella>"` (codici di uscita: `0` riuscito, `1` non eseguito, `2` argomenti non validi; `--data-dir` se la cartella dei dati è altrove). L'esito compare in **Impostazioni → Backup**, con un allarme rosso se l'ultimo è fallito o ha più di 48 ore; "Verifica che si riapra" apre la copia in una cartella di prova, come un ripristino, e controlla ogni documento, senza toccare l'archivio in uso. Resta anche `--backup-db <cartella>`, che copia il solo database.

**Ripristino**: nella schermata della password, **Ripristina da una copia**, scegliendo la cartella del backup (o il disco) oppure lo ZIP completo salvato dalle Impostazioni o prima di disinstallare. La copia si controlla con la sua password; poi prende il posto dell'archivio attuale, che non viene cancellato ma messo da parte in `archivio-sostituito-<data>\` nella cartella dei dati. Se il computer si spegne a metà, all'avvio successivo l'app rimette al suo posto l'archivio di prima.

## Sviluppo

### Requisiti (Windows)

- Node.js e npm
- Rust con toolchain MSVC (`rustup`) e Visual Studio C++ Build Tools
- WebView2 Runtime (già presente su Windows 11 e sui Windows 10 aggiornati)
- [Strawberry Perl](https://strawberryperl.com) x64 nel `PATH`, per compilare SQLCipher con OpenSSL incluso

> Compila da PowerShell o dal Prompt dei comandi, non da Git Bash: lì cargo troverebbe il Perl di Git, che non basta a OpenSSL.

### Avvio

```powershell
npm install
npm run tauri dev
```

Per lavorare solo sull'interfaccia, `npm run dev` apre l'app nel browser con un archivio simulato (password `prova prova 123`). Parametri utili nell'indirizzo: `?nuovo` (archivio da creare), `?audit` (registro alterato), `?backupko` (backup fallito), `?offline` (aggiornamenti non raggiungibili). L'archivio simulato non entra mai nella build.

### Test

```powershell
cd src-tauri; cargo test     # crittografia, database, migrazioni, comandi, backup
cd ..; npm run lint          # oxlint: regole di React e codice sospetto
npm test                     # Vitest: date, formati, avvisi
npm run e2e                  # Playwright sull'interfaccia con l'archivio simulato
```

Le migrazioni si provano anche su archivi **veri** delle release pubblicate (`src-tauri/fixtures/archivi`, vedi il suo LEGGIMI): a ogni release con una migrazione se ne aggiunge uno.

Gli stessi controlli, più `cargo audit`, girano su GitHub a ogni pull request e a ogni push su `main` (`.github/workflows/controlli.yml`).

### Release

Le release sono installer NSIS per utente (nessun permesso di amministratore), firmati per l'aggiornamento automatico con una chiave minisign che non sta nel repository.

```powershell
.\scripts\release.ps1 -Notes "Descrizione delle novità"
```

Lo script si ferma se i controlli automatici su quel commit di `main` non sono verdi (serve `gh` collegato a GitHub). Poi controlla che la versione coincida in `tauri.conf.json`, `Cargo.toml` e `package.json`, chiede la password della chiave senza salvarla, compila, firma e genera `latest.json`. Con `-Publish`, e dopo conferma, pubblica la release su GitHub: le copie installate la vedranno come aggiornamento. Le note finiscono in un file pubblico: mai nomi di persone o dello studio.

Prima di aggiornare lo schema del database l'app salva da sola una copia cifrata (`gestionale.db.pre-vN`): se una versione nuova avesse un problema, quella precedente può ancora aprire i dati.

## Licenza

MedNagement è distribuito con licenza [Apache 2.0](LICENSE). Copyright e attribuzioni sono in [NOTICE](NOTICE).

L'app include componenti di terze parti (librerie Rust e npm, SQLCipher, OpenSSL, il carattere Atkinson Hyperlegible), ognuno con la propria licenza. L'elenco completo con i testi è in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt): si genera con `node scripts/third-party-notices.mjs`, viene installato insieme all'app e si legge da **Impostazioni → Avanzate → Licenze di terze parti**.
