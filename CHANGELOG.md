# Novità di MedNagement

Le stesse note, più brevi, accompagnano ogni release su GitHub e l'avviso di aggiornamento
nell'app. Le versioni precedenti alla 0.4.0 sono descritte nelle
[release su GitHub](https://github.com/giulioPong/MedNagement/releases).

## Prossima versione

**Documenti**
- Un pulsante per stampare immagini e PDF mentre li guardi.
- Le immagini si girano a destra e a sinistra, e restano come le lasci. Il file originale non cambia.

**Password e blocco**
- Mentre scegli una password, una barra dice quanto è sicura e il "?" accanto mostra i criteri
  rispettati e quelli no. Non c'è più una lunghezza minima: anche una password semplice è ammessa.
- L'attesa dopo le password sbagliate resta anche se nel frattempo si apre o si ripristina un'altra copia.
- Il blocco automatico non si può più spegnere modificando un file nella cartella dei dati.
- Con un telefono collegato, allo scadere del tempo la scheda sparisce subito dallo schermo.

**Se qualcuno scopre la password**
- Impostazioni → "Password scoperta da altri" cambia la chiave che protegge tutto, e cifra di nuovo
  database e documenti. Prima di iniziare calcola quanto ci vuole; poi una barra mostra quanto manca.
- Intanto si lavora. Si può mettere in pausa o chiudere il programma e riprendere più tardi.
- Serve stampare un nuovo foglio di recupero, e il backup successivo ricopia tutti i documenti.

**Registro degli accessi**
- Registra anche sblocchi, password errate, cambi di blocco automatico, cestino e backup, e ripristini.
- Registra anche l'apertura degli elenchi di pazienti, una volta per sblocco.
- Dopo ogni sblocco si controlla per intero, senza far aspettare, e si confronta con l'ultimo backup: un
  avviso compare se l'archivio sembra tornato a una versione precedente.

**Dati dei pazienti**
- Se il programma si chiude per un errore, Windows non salva su disco la sua memoria con i dati aperti.
- Il browser integrato non conserva più i nomi scritti nei moduli, e quelli già salvati si cancellano
  all'avvio.
- Telefono ed email copiati con un clic non finiscono nella cronologia degli appunti di Windows.
- I PDF si salvano e si stampano solo con i pulsanti del programma.
- Un link dentro un documento chiede prima di aprire il sito, mostrando l'indirizzo. Finché non scegli
  "Prosegui" il sito non viene contattato, e all'avvio si cancella ciò che ne era rimasto sul computer.
- Al blocco il collegamento con il telefono si spegne subito, anche a metà di un invio.
- La pagina del telefono toglie la chiave dall'indirizzo appena si collega e la dimentica alla fine.

**Più solido**
- Una radiografia DICOM o TIFF danneggiata non fa più chiudere il programma né riempie la memoria.
- Per sostituire l'archivio con una copia serve una conferma in più, e uno ZIP gonfiato ad arte non
  riempie il disco.

## 0.9.1

**Da fare dopo l'aggiornamento**
- **Ristampa il foglio di recupero** se l'hai stampato con la 0.9.0: poteva uscire senza la chiave. Se non
  hai la chiave scritta altrove, generane una nuova dalle Impostazioni.

**Dati al sicuro**
- Computer e telefono non si cancellano più le modifiche a vicenda: se la stessa scheda è cambiata da
  tutte e due le parti si vedono le due versioni e si sceglie.
- Una chiave di recupero nuova vale solo dopo la conferma; fino ad allora resta valida la precedente.
- Un minuto prima del blocco per inattività compare un conto alla rovescia, e dopo lo sblocco si sa se
  c'erano modifiche non salvate.
- Bozze del diario, dell'anamnesi e dei denti di un documento non si perdono più per una nota arrivata dal
  telefono, un aggiornamento non riuscito o un cambio di documento.
- Se solo alcuni file di un modulo firmato si caricano, si vede quali mancano.

**Riconoscere il paziente**
- Nome e data di nascita vanno sempre insieme, così gli omonimi si distinguono. Nella scheda restano in
  vista con le allergie anche scorrendo.
- "Nessuna allergia nota" è diverso da "Allergie non indicate".
- La ricerca dice quando ci sono altri risultati, e Invio non apre più il paziente della ricerca di prima.

**Telefono**
- Al blocco dell'archivio, o a schermo spento, la pagina del telefono non mostra più i dati del paziente.
- Se la risposta si perde, riprovare non salva due volte la stessa nota o lo stesso file.
- Un altro dispositivo sulla stessa rete non può più bloccare il telefono collegato con richieste lente.
- Con un file troppo grande si legge il motivo invece di un errore di rete.

**Correzioni**
- Un appuntamento fissato dalla scheda parte dal primo spazio libero.
- "Togli" sull'informativa firmata chiede conferma.
- Diario, odontogramma, cestino e pagina iniziale dicono quando non si sono caricati, con "Riprova".
- Bordi, errori ed etichette più leggibili; tastiera e lettori di schermo funzionano in più punti.
- Le preferenze non tornano più indietro da sole quando se ne cambia un'altra.
- La data della privacy si scrive senza che il modulo si chiuda a metà.
- "Verifica che si riapra" e il ripristino controllano ogni documento della copia. L'avviso sui
  documenti cambiati nell'archivio resta in vista 30 giorni.
- Import: "NICOLÒ" e "Nicolò" sono riconosciuti come la stessa persona.
- Se il computer si spegne durante un ripristino, all'avvio torna l'archivio di prima. Uno spegnimento
  durante un'eliminazione non lascia più un file vuoto al posto di un documento.
- Con la chiave di recupero la password cambia solo dopo che l'archivio si è aperto.
- "Password dimenticata?" è giusto anche subito dopo un ripristino.
- Un codice fiscale tolto apposta non si ricompila da solo riaprendo "Modifica dati".
- I denti di un documento cambiati dall'elenco non si perdono senza avviso.
- "La giornata" passa al giorno nuovo anche se il programma è aperto a mezzanotte.
- Nell'esportazione, allergie, patologie e terapie mai compilate risultano "Non indicate" invece di
  "Nessuna indicata".

**Backup e sicurezza**
- Nomi e cognomi con caratteri invisibili o di controllo vengono rifiutati.
- Le esportazioni in chiaro non possono più finire nella cartella dei dati passando da una condivisione di
  rete.
- I testi dei moduli da stampare entrano nel backup, nello ZIP dell'archivio e nel ripristino.
- Nel registro degli accessi c'è una riga per ogni scheda mandata al telefono.
- "Collega telefono" evita le VPN riconosciute anche quando sono la connessione principale.
- Nei log non finisce più il testo degli errori che potrebbe contenere un nome; anche `crash.log` tiene
  solo gli ultimi 30 giorni.
- La scheda per il registro dei trattamenti dice cosa riceve il telefono, cosa si può disattivare e
  quali copie restano dopo un'eliminazione definitiva.

## 0.9.0

**Nuove funzioni**
- **Agenda**, prima voce del menu in alto. Il programma ricorda l'ultima vista usata.
  - **Giorno**: mattina e pomeriggio affiancati, con gli appuntamenti in ordine e, in mezzo, gli spazi
    liberi da cliccare per fissare. Il prossimo è in evidenza.
  - **Settimana**: un calendario a colonne, con l'altezza secondo la durata. Si clicca uno spazio vuoto
    per fissare a quell'ora.
  - Un clic su un appuntamento mostra allergie, telefono, stato, "Apri scheda" e i pulsanti per
    anticiparlo o posticiparlo di 15 o 30 minuti.
  - Per un paziente con scheda o senza ("Mario, tel. 333…", "Fornitore"). "Fissa appuntamento" c'è anche
    nella scheda del paziente.
  - Durata a scelta dall'elenco o personalizzata, in minuti.
  - Quattro stati: Fissato, Completato, Annullato, Assente. Annullati e assenti restano in vista,
    sbiaditi, e il loro spazio torna libero.
  - Se due appuntamenti si sovrappongono lo segnala, senza bloccare.
- **Richiami e agenda insieme**: chi ha un appuntamento fissato non compare tra i richiami da fare. Se
  viene annullato, il paziente non si presenta o il giorno passa senza esito, ci torna da solo.
- **"La giornata"** nella pagina iniziale: chi è il prossimo e tra quanto, con le sue allergie, a che
  punto si è, gli impegni di oggi e quanti ce ne sono domani. Avvisa se un appuntamento passato è rimasto
  senza esito.
- **Agenda nelle Impostazioni**: orario dello studio (apertura, chiusura e pausa) e la scelta di
  **disattivarla**. Chi non la usa non la vede più nel menu, nella pagina iniziale, nelle schede e sul
  telefono. Gli appuntamenti già scritti restano e tornano riattivandola.
- **Appuntamenti dal telefono**: nella sezione "Agenda" si fissa il prossimo appuntamento del paziente
  aperto sul computer, vedendo gli orari già occupati di quel giorno.
- **Scheda del paziente più leggibile**: prossimo appuntamento, ultima visita, numero di visite, denti
  da trattare e allergie si leggono meglio sotto il nome, con il valore in evidenza.
- **Calendario in tutti i campi data**: cliccando il campo si apre il mese, con gli elenchi di mese e
  anno per le date lontane. Si può sempre scrivere la data a mano.

**Correzioni**
- Cambiare il nome dello studio e subito dopo testo, sfondo o blocco automatico non rimette più il nome
  di prima.

**Dati**
- Lo ZIP del paziente contiene anche i suoi appuntamenti.
- Il database si aggiorna da solo alla prima apertura, dopo averne salvato una copia cifrata.

## 0.8.0

**Nuove funzioni**
- **Filtri nell'elenco dei pazienti**, da combinare tra loro e con la ricerca per nome:
  - **Visite e richiami**: chi non viene da 6 mesi, 1 o 2 anni, chi non ha visite registrate,
    richiami scaduti o entro 30, 60 o 90 giorni, visite in un periodo.
  - **Età**: da, fino a, o tutti e due.
  - **Denti e cure**: denti da curare, o una condizione dell'odontogramma.
  - **Documenti e dati**: privacy non firmata, recapiti mancanti, con o senza una categoria di
    documenti.
- **Un solo collegamento con il telefono per tutti i pazienti**: "Collega telefono" è in alto,
  accanto a "Blocca archivio", e sostituisce "Dal telefono" nella scheda. Si inquadra il codice una
  volta: poi il telefono segue da solo la scheda aperta sul computer.
  - Se sul telefono c'è una nota o una foto non ancora inviata, la pagina resta su quel paziente e
    avvisa che sul computer ne è aperto un altro. Ogni invio va alla scheda per cui è stato
    preparato.
  - Il pulsante diventa verde, "Telefono connesso", o dice "Telefono in pausa" se lo schermo è
    spento, la pagina è chiusa o il telefono è fuori dal Wi-Fi.
  - Il collegamento resta attivo finché non si preme "Disconnetti", sul computer o sul telefono, o
    finché l'archivio non si blocca. Chiudere il browser non lo interrompe più: riaprendo la pagina
    si riprende. Se la rete cade, quello che è scritto sul telefono resta lì e si può riprovare.
- **Barra in alto fissa o a scomparsa**, a scelta in Impostazioni → Blocco automatico e aspetto. Di
  serie resta a scomparsa: sparisce scorrendo e torna portando il mouse in cima.

**Cambiamenti**
- Salvare qualcosa dal telefono ora conta come attività e rinvia il blocco automatico. La pagina
  lasciata aperta no.
- Tolta dalle Impostazioni la durata del collegamento con il telefono: non serve più.
- Il nome del paziente non è più nel codice QR, quindi non resta nella cronologia del telefono.

**Correzioni**
- Dal telefono, sezione Nota: su iPhone le caselle delle date non escono più dallo schermo.

## 0.7.0

L'aggiornamento porta il database alla versione 12 dello schema (un indice nuovo e l'indice di
ricerca ricostruito una volta, nessun dato cambia). Prima di farlo mette da parte una copia
cifrata del database com'era.

**Nuove funzioni**
- **Il telefono alla poltrona**: la pagina che si apre dal QR di "Dal telefono" ha tre sezioni.
  - **Foto e file**: più foto di fila prima di inviarle, con le anteprime e la possibilità di
    togliere quelle venute male, poi un solo invio (numerate da sole, "Nome (1)", "Nome (2)"…).
    Lo stesso per le pagine di un documento e per i file.
  - **Nota**: una nota di seduta scritta o dettata, con data, motivo e prossimo controllo, va
    dritta nel diario clinico. La pagina avverte che la dettatura di molte tastiere passa dai
    server di Apple o Google.
  - **Scheda**: nome, cellulare, email e indirizzo e l'anamnesi (allergie, patologie, terapie, note
    cliniche) si correggono dal telefono con il paziente davanti. Data di nascita, codice fiscale e
    tutore restano solo sul computer.
- "Dal telefono" ora c'è anche in alto nella scheda, accanto a "Modifica dati". Sul computer la
  scheda e il diario si aggiornano da soli quando arriva qualcosa dal telefono.
- L'app parte con lo **sfondo chiaro**. Chi aveva già salvato una preferenza la ritrova com'era;
  lo sfondo scuro resta in Impostazioni → Sfondo.

**Correzioni**
- "Dal telefono" funziona anche in una rete dello studio senza router verso l'esterno (indirizzi
  messi a mano): prima diceva che il computer non era collegato a una rete locale.

**Sotto il cofano**
- Anche note, dati e anamnesi dal telefono sono segnati nel registro degli accessi
  (`from_phone=1`), come l'apertura della sezione "Scheda". Le risposte del computer al telefono
  sono cifrate con la chiave del QR.
- **Eliminazione definitiva senza residui nell'archivio in uso** (le copie già fatte restano): le pagine liberate nel database vengono azzerate,
  l'indice di ricerca non conserva più nome e codice fiscale delle schede eliminate e il file
  `-wal` si svuota subito dopo. Il database si aggiorna (schema 12) e all'aggiornamento l'indice
  di ricerca viene ricostruito una volta.
- **Backup notturno dopo un blackout**: se l'app non si era chiusa correttamente, il backup non
  si ferma più fino alla riapertura dell'app. Copia l'ultima copia salvata dall'app e lo segnala
  come avviso nelle Impostazioni.
- L'elenco dei pazienti ordinato per nome usa un indice. Versione di Rust fissata
  (`src-tauri/rust-toolchain.toml`) e un minuto di fuzzing del server "Dal telefono" a ogni
  controllo automatico.

## 0.6.0

Il database non cambia dalla 0.5.0: l'aggiornamento non tocca l'archivio.

**Nuove funzioni**
- **Foto e documenti dal telefono**: nella scheda del paziente, sezione Documenti, "Dal telefono"
  apre un codice QR da inquadrare con il telefono collegato al Wi-Fi dello studio. Dal telefono si
  scattano foto (categoria Foto), si fotografano documenti di carta o si carica qualsiasi file, come
  le scansioni di più pagine in PDF (Documenti cartacei; gli altri file in Altro), dando a ciascuno
  un nome. Arrivano subito nella scheda, senza cavi, app o internet. Viaggiano cifrati e valgono
  solo per quel paziente. Dal telefono ci si può disconnettere, anche bloccando l'archivio sul
  computer. Il collegamento si chiude da solo al blocco dell'archivio e dopo un tempo senza invii
  scelto nelle Impostazioni (di serie 20 minuti, oppure nessun limite). Dettagli e limiti in
  `docs/sicurezza.md`.

**Correzioni**
- "Disinstalla" nelle Impostazioni (Avanzate) non avviava il disinstallatore di Windows: il
  percorso di PowerShell era scritto male (dalla 0.3.1). Chi deve disinstallare una versione
  precedente può usare Impostazioni di Windows → App.

**Sotto il cofano**
- Nel registro degli accessi i file arrivati dal telefono sono segnati (`from_phone=1`).
- I nomi scelti sul telefono seguono la stessa regola dei nomi nell'esportazione (anche per i nomi
  riservati di Windows, come `CON`).
- Le attività di sistema (`schtasks.exe`, PowerShell) si avviano sempre dalla cartella di Windows.

## 0.5.0

**Nuove funzioni**
- **Segnala un problema** (Impostazioni → Assistenza, e nella schermata d'errore): prepara
  un'email all'assistenza con la descrizione, la versione dell'app e di Windows, e salva i log da
  allegare, senza dati dei pazienti. Non parte nulla da solo: l'email la manda chi la scrive.
  Le segnalazioni arrivano sempre all'assistenza di MedNagement: l'indirizzo non si cambia.
- Nella scheda del paziente, sotto il nome, compare anche il numero di visite registrate.
- La barra in alto si nasconde scorrendo la pagina verso il basso e riappare avvicinando il
  mouse al bordo superiore della finestra. Cambiando sezione la pagina nuova parte dall'alto.
- Animazioni brevi in tutto il programma: le schermate e le finestre entrano con una
  dissolvenza, i messaggi scendono dall'alto, i numeri e i grafici della pagina iniziale compaiono
  uno dopo l'altro e la linea sotto la sezione attiva si allarga dal centro. Si possono
  disattivare in Impostazioni → Blocco, testo e sfondo.

**Correzioni**
- Nella demo online le finestre per salvare e scegliere i file non si bloccano più nei browser
  che non permettono `prompt()`.

**Sotto il cofano**
- Tauri 2.13 (con la WebView `wry` 0.58) e Playwright 1.66.
- Interfaccia compilata con Vite 8 e TypeScript 7; test con Vitest 5.
- Codice Rust ripulito da tutti gli avvisi di `clippy`.

**Archivio**
- Nessun cambiamento al database: l'aggiornamento dalla 0.4.0 non tocca i dati.

## 0.4.0

**Nuove funzioni**
- **Pagina iniziale**: dopo lo sblocco, e cliccando il logo, si vedono pazienti e documenti in
  archivio, visite e schede nuove degli ultimi 12 mesi, richiami da fare e spazio occupato
  dall'archivio rispetto allo spazio libero sul disco del backup. Solo conteggi: nessun nome.
- **Genitore, tutore legale o amministratore di sostegno** nella scheda, con codice fiscale e
  recapiti. Compare nei moduli stampati e nell'esportazione ZIP del paziente.
- **Panoramica a riquadri**: anamnesi, informativa privacy, recapiti e dati anagrafici, un dato
  per riga. Le Impostazioni hanno un indice laterale.
- Le allergie sono un'etichetta rossa sotto il nome; nell'elenco dei pazienti compare il
  numero di visite.

**Correzioni**
- La pagina iniziale non mostra più "Nessun richiamo" prima di aver letto i richiami.
- Lo script di rilascio scrive correttamente le lettere accentate con PowerShell 5.1.
- Le esportazioni in chiaro (ZIP del paziente, documenti, registro degli accessi) non si possono
  più salvare dentro la cartella del backup (`MedNagement-backup`), che deve contenere solo copie
  cifrate.
- Lo spazio libero sul disco del backup si legge anche quando il backup è su una cartella di
  rete (NAS).

**Archivio**
- L'aggiornamento porta il database alla versione 11 dello schema (solo colonne nuove per il
  genitore o tutore). Prima di farlo mette da parte una copia cifrata del database com'era.
- Provato su archivi veri creati dalle versioni 0.1.0, 0.2.0 e 0.3.0.
