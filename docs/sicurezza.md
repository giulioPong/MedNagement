# MedNagement: architettura di sicurezza

Come MedNagement protegge i dati dei pazienti, per chi vuole verificarlo nel codice. Per una
descrizione non tecnica, da allegare al registro dei trattamenti, c'è la
[scheda tecnica privacy](privacy-scheda-tecnica.md).

## Gerarchia delle chiavi

Lo schema di [`src-tauri/src/crypto/mod.rs`](../src-tauri/src/crypto/mod.rs).

```mermaid
flowchart LR
    PW["Password"] --> A["Argon2id<br/>64 MiB · 3 passate"]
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
  si toccano. Una chiave di recupero nuova resta in memoria finché non la si conferma; poi un solo
  `rename` la rende valida e toglie la precedente.
- **Nuova master key su richiesta** ([`key_rotation.rs`](../src-tauri/src/commands/key_rotation.rs),
  Impostazioni → Password scoperta da altri). Cambiare password lascia la stessa master key: chi ha una
  vecchia copia di `vault.meta` e la vecchia password aprirebbe anche le copie future. Qui invece cambia
  tutto: vedi [Nuova chiave principale](#nuova-chiave-principale).
- **Parametri difesi.** I parametri di Argon2id letti da `vault.meta` sono limitati a un
  intervallo sicuro (niente downgrade, niente richieste di memoria assurde) e l'header è
  autenticato come AAD: alterarlo fa fallire l'apertura.
- **Password nuove consigliate, non imposte**
  ([`passwordStrength.ts`](../src/passwordStrength.ts)): mentre si scrive, una barra dice quanto è
  robusta e un "?" quali criteri mancano (lunghezza, sequenze, parole comuni, solo cifre). Si rifiuta
  solo una password vuota. Chi ha una copia dei file può provare password senza limiti: con una
  semplice la cifratura protegge poco, e la scelta è dello studio.
- **Tentativi limitati nel programma**: dopo 5 errori l'attesa cresce, anche riavviando, aprendo
  un'altra copia o ripristinandola. Il limite non riguarda chi prova la password su una copia dei file
  con un programma suo: lì conta solo la password.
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
  si convertono in PNG in memoria ([`preview.rs`](../src-tauri/src/preview.rs)), in un processo a
  parte: un file malformato può far cadere quello, non il programma con l'archivio aperto. Quel processo può
  usare al massimo 1,5 GB di memoria: oltre, Windows gliela nega e l'anteprima non si apre.

## Nuova chiave principale

1. **Scambio.** Database ricifrato, nuovo `vault.meta` e nuovo `vault.recovery` si preparano in
   `chiave-in-corso/`, si rileggono e si sincronizzano su disco; poi compare il segnale `pronto` e i file
   prendono il posto dei vecchi. Prima del segnale non è cambiato nulla; dopo, un'interruzione si completa
   all'avvio o allo sblocco successivo, senza password.
2. **Documenti.** Si ricifrano uno alla volta in sottofondo: copia nuova in `tmp/`, sincronizzata e
   riletta, poi un `rename`. Ognuno è sempre tutto vecchio o tutto nuovo, e si apre in entrambi i casi.
   Pausa, blocco e chiusura fermano il lavoro entro un blocco da 1 MiB; l'elenco di quelli che mancano è
   nel database, quindi si riprende da lì.
3. **Backup.** I documenti ricifrati hanno la stessa lunghezza di prima. L'elenco `vault/ricifrati.txt`
   (nomi dei file e intestazioni, nessuna chiave) dice al backup, che lavora senza password, quali
   ricopiare. La versione di prima non si mette da parte.

Scelte e limiti:

- **Le vecchie chiavi dei documenti restano nel database**, cifrate con quella nuova: servono per i
  documenti non ancora ricifrati, quelli danneggiati e quelli rimasti nel backup. Chi può leggerle ha già
  la chiave nuova.
- **La chiave del registro non cambia**: ricalcolare la catena vorrebbe dire riscrivere il registro. Chi
  aveva la vecchia chiave potrebbe calcolare una riga valida, ma per scriverla gli serve la chiave nuova
  del database.
- **Le copie già fatte non cambiano.** ZIP, `archivio-sostituito-…`, `sostituiti/` e lo storico di 7
  giorni nel backup restano leggibili per chi ha anche il vecchio `vault.meta` e la vecchia password, e
  non lo sono con la nuova. Le copie del database fatte prima di un aggiornamento si cancellano.
- **Dischi SSD**: i blocchi dei vecchi file possono restare sul disco finché non vengono riusati.
  Per questo serve anche BitLocker.

## Registro degli accessi

Tabella a sola aggiunta nel database cifrato. Ogni riga è legata alla precedente da un HMAC-SHA256
con una chiave dedicata, e un checkpoint accanto al database ricorda l'ultimo anello. A ogni apertura
si controllano le righe recenti, e subito dopo, in sottofondo, tutto il registro; se il controllo completo
non arriva in fondo per 7 giorni, lo fa lo sblocco. Poi il registro si confronta con l'ultima copia
(quella del backup notturno e quella che l'app tiene sul computer): se alla copia risulta una riga che
qui manca, database e checkpoint sono stati riportati indietro insieme. L'avviso compare in alto e resta
nel registro. **Non si scopre** il ritorno indietro se chi lo fa cambia anche le copie, se il backup non è
attivo o il suo disco è scollegato, o se l'archivio è stato ripristinato dopo quella copia. Il registro contiene solo
identificativi, mai nomi o dati clinici. Gli appuntamenti di un paziente vi compaiono come modifiche
della sua scheda; quelli senza scheda non hanno un identificativo a cui riferirsi e non vi compaiono.
Un elenco di più pazienti lascia una riga la prima volta che mostra qualcuno dopo uno sblocco, senza dire
chi: per i singoli pazienti il registro annota l'apertura della scheda.

Oltre alle schede e ai documenti registra:

| Azione | Quando | Dettagli |
|---|---|---|
| `UNLOCK` | Archivio aperto | `recovery=1` se con la chiave di recupero |
| `PASSWORD_FAILED` | Password o chiave di recupero errata | `attempts` = quante; `last` = giorno e ora dell'ultima; `unlocked=1` se l'archivio era già aperto |
| `UPDATE_SETTINGS` | Cambio di blocco automatico, cestino o backup notturno | I valori nuovi (`0` = mai o spento) |
| `CHANGE_PASSWORD` | Password cambiata; con la nuova chiave principale, all'inizio e alla fine | `new_master_key=1` e documenti da ricifrare; poi `files_rekeyed` e `problems` |
| `RESTORE_ARCHIVE` | Archivio ripristinato da una copia, nel registro di quella copia | Pazienti e documenti |
| `VIEW_LIST` | Elenco aperto per la prima volta dopo uno sblocco | `patients`, `search`, `recalls`, `agenda` o `trash` |
| `AUDIT_ALERT` | Manca una riga presente nell'ultima copia | `missing_row` = il suo numero |

Ad archivio bloccato il registro non si può scrivere: gli errori si contano in `vault/unlock.throttle`
e si annotano al primo sblocco riuscito. Chi può modificare i file del computer può cancellare quel
conteggio prima che venga annotato.

## Superficie d'attacco

- **CSP** della WebView (`tauri.conf.json`): `default-src 'self'`, `connect-src` solo verso
  l'IPC di Tauri, nessuna risorsa remota.
- **IPC stretto**: l'interfaccia passa a Rust solo percorsi e identificativi; è Rust ad aprire,
  cifrare e decifrare i file.
- **Permessi Tauri minimi**: solo le finestre native di apertura e salvataggio.
- Menu contestuale della WebView disattivato ("Salva immagine con nome" salverebbe in chiaro) e
  nella barra dei PDF niente Salva né Stampa: i documenti in chiaro escono dai pulsanti del programma,
  che li annotano nel registro. Le scorciatoie da tastiera del visualizzatore dipendono da WebView2.
- **La finestra resta sulle sue pagine** ([`webview.rs`](../src-tauri/src/webview.rs)): un link verso
  l'esterno, anche dentro un PDF, si ferma e l'interfaccia mostra l'indirizzo. Solo con "Prosegui" si
  apre, nel browser del computer e mai dentro il programma. Passano soltanto siti e indirizzi email,
  non file o altri programmi. Nessun download.
- **Il browser integrato non ha rete**: nessun indirizzo gli è raggiungibile, così il sito di un link
  non viene contattato prima di "Prosegui" e la sua pagina non resta nella cache. A ogni avvio si
  cancellano cache e cronologia lasciate dalle versioni precedenti.
- **Niente completamento automatico**: WebView2 terrebbe in chiaro nel suo profilo i nomi scritti nei
  moduli. È spento, e a ogni avvio si sovrascrive e cancella ciò che le versioni precedenti possono
  aver salvato. Su un disco SSD una sovrascrittura non garantisce che i dati vecchi spariscano: per
  questo serve BitLocker.
- **Recapiti copiati** con un clic: fuori dalla cronologia degli appunti di Windows e dalla
  sincronizzazione con altri dispositivi. Restano negli appunti finché non si copia altro.
- **Il blocco automatico sta nel database cifrato**: modificare `preferences.json` non lo spegne.
- **Ripristino da ZIP**: percorsi controllati e dimensione estratta limitata, contro gli ZIP gonfiati.
- **Niente memoria nei dump** ([`crash.rs`](../src-tauri/src/crash.rs)): se il programma cade, Windows
  non deve salvare su disco la sua memoria, con le chiavi e i dati aperti. Non copre il browser
  integrato (WebView2), il file di paging e l'ibernazione: per quelli serve BitLocker.
- **Aggiornamenti firmati** con minisign: la chiave privata non sta nel repository, e un
  aggiornamento con firma non valida viene scartato.
- **Log diagnostici** con nomi dei comandi, codici d'errore e durate. Degli errori dell'interfaccia
  si registrano il tipo e la posizione nel programma; il testo solo se lo scrive il motore JavaScript,
  dopo aver tolto codici fiscali, email, telefoni, date e percorsi. Conservati 30 giorni, compreso
  `crash.log`.

### Dal telefono: foto, file, note, dati, anamnesi e appuntamenti

L'unica porta aperta sulla rete locale, e solo su richiesta: "Collega telefono", in
alto (`src-tauri/src/phone/`). Il telefono è nelle mani del dentista: serve a scattare
foto, inviare file, scrivere una nota di seduta, correggere nome, recapiti e anamnesi con il
paziente davanti e fissargli un appuntamento.

- **Acceso solo mentre serve**: il server ascolta sull'indirizzo della rete dello studio (mai su
  indirizzi pubblici; una VPN si riconosce dal tipo di scheda di rete o dal nome del driver e si evita,
  ma una che si presenta come una normale scheda di rete può sfuggire: l'indirizzo in uso è scritto
  sotto il QR), su una porta scelta dal sistema, e si spegne con
  "Disconnetti" (sul computer o sul telefono), al blocco dell'archivio, se nessuno si collega entro
  2 minuti e dopo 5 richieste non valide (anche quelle lasciate a metà da chi non ha il codice
  di accesso). Chi ascolta il Wi-Fi può copiare quel codice, che viaggia in chiaro, e tenere occupato il
  server con richieste lasciate a metà: dopo circa 3 minuti persi così in 10 il collegamento si spegne.
  Non legge nulla, e al blocco dell'archivio il server si spegne subito, anche a metà di una richiesta. Chiudere il browser del telefono non lo spegne: il computer
  mostra "Telefono in pausa". Il limite di tempo è quello del blocco dell'archivio: con il blocco
  automatico su "Mai" il collegamento dura finché non lo si chiude.
- **Segue la scheda aperta**: il telefono chiede ogni pochi secondi quale scheda è aperta sul
  computer (richiesta e risposta cifrate). Può leggere e scrivere solo nelle schede aperte sul
  computer da quando è collegato; con un'altra la richiesta è rifiutata.
- **Mai sulla scheda sbagliata**: ogni invio porta con sé la scheda che il telefono mostrava quando è
  stato preparato, non quella aperta quando arriva. Con qualcosa di non inviato, un campo attivo o la
  fotocamera aperta, la pagina non cambia scheda da sola: avvisa e lascia scegliere.
- **Dove vanno i file**: le foto in Foto, i
  documenti fotografati e i PDF in Documenti cartacei, gli altri file in Altro, con il nome scelto
  sul telefono (ripulito con la stessa regola dei nomi nell'esportazione). Le foto devono essere
  JPEG (controllato dal contenuto); gli altri file entrano come sono, fino a 50 MB, come quelli
  importati dal computer: il programma li mostra o li esporta, non li apre mai con altri programmi.
- **Cosa vede il telefono**: nome, data di nascita e allergie del paziente della scheda aperta, sempre
  in vista per non sbagliare persona e non dimenticare un'allergia; solo aprendo la sezione "Scheda",
  anche recapiti e anamnesi di quel paziente, per correggerli. Nella sezione
  "Agenda", gli orari occupati del giorno scelto: solo inizio e fine, mai di chi sono né il motivo. Mai elenchi, documenti,
  diario, odontogramma o schede non aperte sul computer. Data di nascita, codice fiscale e tutore si cambiano solo dal
  computer; codice fiscale e tutore il telefono non li riceve nemmeno.
- **Cosa scrive il telefono**: una nota nel diario clinico (data, motivo, testo, richiamo), nome e
  recapiti, l'anamnesi, un appuntamento nuovo per quel paziente (non può spostare né eliminare quelli che
  ci sono). Con l'agenda disattivata nelle Impostazioni il computer rifiuta queste richieste. Con gli stessi controlli dei moduli del computer; le richieste con campi in
  più o tipi sconosciuti vengono rifiutate.
- **Registro degli accessi**: ogni scheda mandata al telefono (una riga a ogni cambio di scheda), ogni
  scrittura dal telefono e l'apertura della sezione "Scheda" sono registrate come quelle fatte al
  computer, con in più `from_phone=1`. Se la riga non si può scrivere, il telefono non riceve la scheda.
- **Blocco dal telefono**: "Disconnetti e blocca l'archivio" sul telefono chiude il collegamento e
  blocca l'archivio sul computer (serve di nuovo la password). Richiede accesso e chiave come un
  invio; può solo chiudere, non aprire nulla.
- **Abbinamento**: il QR contiene un token di 128 bit, valido una volta sola; il primo telefono che
  lo usa registra un suo codice di accesso (128 bit), chi fotografa il QR dopo non entra. Token,
  chiave e codice di accesso restano nella memoria del browser del telefono, così riaprendolo lo stesso
  telefono rientra; la pagina li toglie subito dall'indirizzo e li cancella quando il collegamento si
  chiude (in navigazione privata, dove quella memoria può mancare, restano nell'indirizzo fino alla
  fine). La pagina in sé è uguale per tutti e non contiene dati.
- **Cifratura applicativa**: la chiave (256 bit) sta nel QR dopo `#`, parte che il browser non
  manda mai al server. Il telefono ridimensiona foto e documenti fotografati in JPEG (perdendo anche
  i dati nascosti, come la posizione; gli altri file partono come sono) e li cifra, nome compreso,
  con `nacl.secretbox`
  (XSalsa20-Poly1305); il PC li decifra in memoria e li cifra nell'archivio come ogni documento.
  Nessun file temporaneo in chiaro. Note, dati e anamnesi viaggiano allo stesso modo, e anche la
  risposta del computer (i dati attuali della scheda) torna cifrata con la stessa chiave.
- **Sulla rete passano solo dati cifrati**: chi ascolta il Wi-Fi non vede file né dati, non può inviarne
  (senza chiave non si decifrano: contano come tentativi falliti) né rimandare quelle viste (nonce
  già usato). La cronologia del browser del telefono può conservare l'indirizzo del QR con token e
  chiave (non il nome del paziente), anche se la pagina li toglie dalla barra. Dopo la chiusura del
  collegamento non danno più accesso a nulla, ma chi avesse anche registrato il traffico Wi-Fi di quel
  collegamento potrebbe decifrarlo: per questo conviene cancellare la cronologia.
- **Intestazioni**: Host verificato (contro il DNS rebinding), CSP che permette solo risorse dello
  stesso server, niente cache, niente referrer.
- **Blocco per inattività**: un salvataggio riuscito dal telefono conta come attività, perché qualcuno
  sta lavorando. La pagina lasciata aperta e la semplice lettura no: senza invii il PC si blocca, e
  con lui si chiude il collegamento.
- **Dettatura**: la pagina lo dice accanto alla nota. Su molti telefoni la dettatura della tastiera
  passa dai server di Apple o Google, quindi fuori dallo studio. Il programma non la può controllare.

**Limite dichiarato**: senza TLS (un certificato valido per un indirizzo di rete locale non si può
avere senza installazioni sul telefono), chi si mette **attivamente** in mezzo sulla rete dello
studio può alterare la pagina servita in HTTP e leggere la chiave. Con la chiave, finché il
collegamento è aperto, legge quello che passa (foto e file inviati, nome, data di nascita,
recapiti e anamnesi delle schede aperte) e può scrivere come il telefono: note nel diario, nome, recapiti e anamnesi delle schede
aperte sul computer durante il collegamento, segnati nel registro con `from_phone=1`. La protezione vale contro chi
ascolta, non contro chi controlla la rete. Per questo la rete del telefono dev'essere quella dello
studio, non quella data ai pazienti.

## Modello delle minacce

| Minaccia | Difesa |
|---|---|
| Furto del PC o del disco del backup | Database SQLCipher e documenti `.enc`: senza password o chiave di recupero non si leggono. |
| Password provata per tentativi | Argon2id a 64 MiB per tentativo; dopo 5 errori un'attesa crescente fino a 5 minuti, anche riavviando l'app. |
| Documenti alterati, troncati o scambiati | Tag GCM per blocco, id del documento nell'AAD, dimensione e SHA-256 verificati a ogni apertura. |
| Registro degli accessi manomesso | Catena HMAC con checkpoint: righe recenti verificate all'apertura, tutte subito dopo in sottofondo, e confronto con l'ultima copia. Limiti nella sezione del registro. |
| Esfiltrazione dalla WebView | CSP restrittiva, nessun accesso alla rete, nessuna risorsa remota, permessi Tauri minimi. |
| Aggiornamento contraffatto | Firma minisign verificata prima dell'installazione. |
| Postazione lasciata aperta | Blocco dopo 5–30 minuti di inattività (di serie 15) e subito con Win+L, cambio utente o sospensione. Le Impostazioni permettono di disattivarlo, salvo che al cambio utente. Un'importazione in corso conta come attività. |
| Foto, file e dati dal telefono intercettati sul Wi-Fi | Cifrati con la chiave del QR, che non passa dalla rete, in entrambe le direzioni; collegamento legato a un telefono e alle schede aperte sul computer, spento al blocco. |

### Fuori dal perimetro

- **Un PC già compromesso**: malware, keylogger o un amministratore malevolo possono leggere la
  password o ciò che l'app mostra.
- **L'archivio aperto e incustodito**: chi ha davanti lo schermo sbloccato vede ciò che vede lo
  studio.
- **L'attribuzione alle persone**: c'è una sola password per lo studio. Il registro dice *cosa* e
  *quando*, non *quale persona*.
- **Lo ZIP esportato** per il paziente è in chiaro, per scelta: va consegnato e poi cancellato.
- **Chi controlla la rete dello studio** mentre un telefono è collegato (vedi sopra).
- **Il telefono stesso**: se la fotocamera salva anche nella galleria, la copia sul telefono è
  fuori dall'archivio. Finché è collegato, chi prende in mano il telefono vede il nome, i recapiti e
  l'anamnesi del paziente aperto sul computer: se si perde, va disconnesso dal computer.
- **La dettatura vocale** delle tastiere, che spesso passa da servizi esterni.

### Requisiti operativi

- **Backup su un disco esterno o di rete.** Di serie va sullo stesso disco dei dati: protegge dagli
  errori, non da guasti, furti o ransomware.
- **Chiave di recupero su carta**, in un luogo sicuro. Persa insieme alla password, i dati non si
  recuperano: è il prezzo della cifratura.
- **BitLocker attivo** sul computer: l'archivio è già cifrato, ma Windows può scrivere pezzi della
  memoria nel file di paging e in quello di ibernazione. Come si attiva è nella
  [guida](guida-studio.md#6-proteggere-il-computer).
- **Windows in ordine**: account con password, aggiornamenti e antivirus attivi.

## Verifiche

- `cargo test`: crittografia (formati, manomissioni, limiti dei parametri), database, migrazioni,
  comandi, backup.
- Migrazioni provate anche su archivi reali delle release pubblicate
  (`src-tauri/fixtures/archivi`).
- Vitest e Playwright sull'interfaccia, `cargo audit` sulle dipendenze: tutto in CI a ogni pull
  request ([`controlli.yml`](../.github/workflows/controlli.yml)).
