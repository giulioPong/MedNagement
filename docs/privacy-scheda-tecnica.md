# MedNagement: scheda tecnica per il registro dei trattamenti

Questo documento descrive **come MedNagement tratta e protegge i dati dei pazienti**. Serve allo
studio, titolare del trattamento, per compilare il proprio registro delle attività di trattamento
(art. 30 GDPR) e per documentare le misure di sicurezza adottate (art. 32 GDPR), anche nella
valutazione d'impatto (DPIA, art. 35) se lo studio la svolge.

> **Non è una consulenza legale.** Descrive il programma, non lo studio: finalità, basi
> giuridiche, tempi di conservazione, nomine e misure organizzative le decide lo studio, con il
> proprio consulente privacy o DPO. Le parti tra parentesi quadre `[ … ]` vanno completate dallo
> studio.

Versione del programma a cui si riferisce: `[es. 1.0.0]`, verificabile in **Impostazioni →
Informazioni**.

---

## 1. Voce di registro: suggerimento di compilazione

| Campo del registro | Contenuto suggerito |
|---|---|
| **Titolare** | `[Studio dentistico, indirizzo, P. IVA, contatti]` |
| **Responsabile della protezione dei dati (DPO)** | `[se nominato]` |
| **Trattamento** | Gestione della documentazione clinica e amministrativa dei pazienti con il software MedNagement |
| **Finalità** | Prestazioni odontoiatriche (diagnosi, cura, follow-up e richiami); tenuta della documentazione clinica; gestione dei consensi; riscontro alle richieste degli interessati |
| **Base giuridica** | `[da indicare a cura dello studio, es. art. 6.1.b e art. 9.2.h GDPR]` |
| **Categorie di interessati** | Pazienti; genitori, tutori legali o amministratori di sostegno dei pazienti |
| **Categorie di dati** | Dati anagrafici e codice fiscale; sesso e luogo di nascita (se indicati); recapiti (telefono, email, indirizzo); dati relativi alla salute (art. 9): anamnesi (allergie, patologie, terapie, note cliniche), diario clinico, odontogramma, immagini radiologiche e altri documenti clinici; appuntamenti (giorno, ora, motivo, esito), anche di persone senza scheda di cui si scrive il nome a mano; consensi e informativa firmati; dati del genitore o tutore |
| **Destinatari** | Nessuno tramite il programma: MedNagement non trasmette dati a terzi né a servizi cloud. Le comunicazioni a terzi (es. laboratorio, altri professionisti) avvengono fuori dal programma, a cura dello studio. |
| **Trasferimenti extra UE** | Nessuno tramite il programma |
| **Luogo di conservazione** | Computer dello studio su cui è installato il programma, e la cartella o il disco del backup scelto dallo studio (`[indicare]`) |
| **Termini di conservazione** | `[da indicare a cura dello studio]`. Il programma non cancella nulla da solo; lo svuotamento automatico del cestino è disattivato di serie e si attiva solo dalle Impostazioni. |
| **Misure di sicurezza** | Vedi sezione 2 |

## 2. Misure tecniche del programma (art. 32 GDPR)

### Cifratura dei dati conservati

- **Database** (anagrafiche, anamnesi, diario clinico, agenda, registro degli accessi): cifrato con
  SQLCipher, AES-256.
- **Documenti** (radiografie, consensi, ecc.): ogni file è cifrato con AES-256-GCM, con una chiave
  derivata per ciascun file e autenticazione del contenuto. Integrità e dimensione si verificano a
  ogni apertura.
- **Backup**: le copie (backup notturno, ZIP dell'archivio) contengono gli stessi file, **già
  cifrati**. In chiaro ci sono solo le preferenze del programma e i testi dei moduli da stampare,
  senza dati dei pazienti. Il backup avviene senza password e senza decifrare nulla.
- I documenti si decifrano **solo in memoria** per mostrarli, mai su disco.

### Controllo dell'accesso

- L'archivio si apre con una **password** scelta dallo studio. Il
  programma ne indica la robustezza mentre la si scrive ma accetta anche una password semplice:
  sceglierne una adeguata spetta al titolare. Dalla password si deriva la
  chiave con Argon2id (64 MiB di memoria, 3 iterazioni): indovinarla per tentativi è molto
  costoso.
- Dopo 5 tentativi sbagliati, l'attesa tra un tentativo e l'altro cresce fino a 5 minuti, anche
  riavviando il programma.
- Una **chiave di recupero** casuale (160 bit), stampata una sola volta su carta, permette di
  rientrare se si dimentica la password. Non viene mai copiata negli appunti.
- Se la password o il foglio di recupero possono essere noti ad altri, lo studio può **cambiare la chiave
  principale**: database e documenti vengono cifrati di nuovo. Le copie fatte prima restano leggibili con
  la vecchia password, finché non si eliminano.
- **Blocco automatico** dopo un periodo di inattività (di serie 15 minuti, regolabile da 5 a 30) e
  subito con il blocco di Windows (Win+L) o la sospensione del computer. Dalle Impostazioni **si può
  disattivare**: con il tempo su "Mai" non c'è blocco per inattività, e in quel caso si può togliere
  anche quello con Win+L e sospensione. Con il cambio utente e la disconnessione l'archivio si blocca sempre. `[Indicare le impostazioni adottate.]`

### Registro degli accessi (accountability)

- Ogni apertura di scheda, modifica, esportazione ed eliminazione viene registrata con data e ora.
  Si registrano anche gli sblocchi, le password errate, i cambi di blocco automatico, cestino e
  backup, e i ripristini. Le password errate ad archivio bloccato si annotano al primo sblocco.
- Il registro è **a sola aggiunta e protetto da una catena HMAC**: le righe recenti si controllano a
  ogni apertura e tutte le altre subito dopo, in sottofondo, e le alterazioni vengono segnalate. Il
  registro si confronta anche con l'ultima copia di backup: così si scopre il ritorno a una versione
  precedente dell'archivio, salvo che chi lo fa modifichi anche le copie.
- Gli **elenchi** (pazienti, ricerca, richiami, agenda, cestino) lasciano una riga la prima volta che si
  aprono dopo uno sblocco, senza indicare quali pazienti mostravano.
- Il registro contiene **solo identificativi**, mai nomi o dati clinici, e si esporta in CSV
  (**Impostazioni → Registro degli accessi**).
- **Limite da conoscere**: il programma ha **una sola password per lo studio**, non utenti
  individuali. Il registro dice *cosa* è stato fatto e *quando*, non *quale persona* lo ha fatto.
  Se lo studio deve attribuire gli accessi alle singole persone, servono misure organizzative,
  per esempio un account Windows per ciascuno e regole su chi usa quale postazione.

### Disponibilità e resilienza

- **Backup notturno automatico** (attività pianificata di Windows), con un primo backup subito e
  uno storico di 7 giorni del database.
- Esito dell'ultimo backup visibile nelle Impostazioni, con **allarme** se è fallito o ha più di
  48 ore.
- **Verifica del backup**: "Verifica che si riapra" apre la copia in prova senza toccare
  l'archivio in uso e controlla che ogni documento si decifri e sia quello registrato.
- **Ripristino** guidato dalla schermata della password. L'archivio sostituito non viene
  cancellato, ma messo da parte, cifrato, finché lo studio non lo elimina.
- **Copia di sicurezza** cifrata prima di ogni aggiornamento della struttura dell'archivio.
- **Cestino**: schede e documenti eliminati restano ripristinabili. L'eliminazione definitiva
  chiede conferma esplicita e, di serie, la password (la richiesta della password si può disattivare
  nelle Impostazioni).

> Di serie il backup va nella cartella dell'utente, **sullo stesso disco** dei dati. Per
> proteggersi da guasti, furti o ransomware, lo studio dovrebbe scegliere un disco esterno o di
> rete e tenere, se possibile, una copia fuori sede. `[Indicare la soluzione adottata.]`

### Minimizzazione e riservatezza

- **Nessun cloud, nessun account online**: i dati restano sul computer dello studio e nei suoi
  backup.
- **Unico collegamento a internet**: il controllo degli aggiornamenti, dopo lo sblocco, che
  scarica da GitHub un piccolo file pubblico con il numero dell'ultima versione. **Non invia dati
  dei pazienti né dello studio.** Come ogni connessione, rende visibile a GitHub l'indirizzo IP del
  computer. Gli aggiornamenti si installano solo su conferma e sono firmati digitalmente: se la
  firma non corrisponde, vengono scartati.
- **Dal telefono** (facoltativo): solo dopo aver premuto "Collega telefono", il programma
  accetta da un telefono sulla **rete locale** dello studio, senza internet, foto, documenti
  fotografati e altri file, note di seduta per il diario clinico, correzioni a nome, recapiti e
  anamnesi e appuntamenti nuovi. Tutto viaggia cifrato, va solo nelle schede aperte sul computer durante il collegamento
  ed è annotato nel registro degli accessi come arrivato dal telefono. Il collegamento resta attivo
  finché non lo si chiude dal computer o dal telefono, o finché l'archivio non si blocca. Il telefono
  riceve nome, data di nascita e allergie del paziente della scheda aperta in quel momento (anche
  questo è annotato nel registro) e, solo se si apre la sezione per correggerli, i suoi recapiti e
  la sua anamnesi; per fissare un appuntamento, gli orari occupati del giorno
  scelto, senza nomi; non vede altri dati né elenchi. Le copie rimaste sul
  telefono (galleria, scansioni, file scaricati, cronologia del browser) vanno cancellate. La
  **dettatura vocale** delle tastiere spesso passa da servizi di Apple o Google: per i dati
  sanitari è meglio scrivere, o usare la dettatura solo dove avviene sul telefono.
- **Log diagnostici** (per l'assistenza): contengono nomi delle operazioni, codici d'errore e
  durate; degli errori dell'interfaccia il tipo, il punto del programma e, solo se scritto dal
  sistema e non dal programma, il testo ripulito. Niente dati dei pazienti, niente percorsi di file.
  Sono conservati 30 giorni.
- Interfaccia isolata: politica di sicurezza dei contenuti restrittiva, nessuna risorsa caricata da
  internet, permessi ridotti al minimo.

### Diritti degli interessati (artt. 15–22 GDPR)

| Diritto | Come lo si esercita con il programma |
|---|---|
| **Accesso** (art. 15) e **portabilità** (art. 20) | Esportazione **ZIP** dalla scheda: anagrafica, anamnesi, diario clinico e appuntamenti (in testo e in formato JSON leggibile da altri programmi) e tutti i documenti. Il programma avvisa se la cartella scelta è sincronizzata con un servizio cloud. |
| **Rettifica** (art. 16) | Modifica della scheda; ogni modifica è registrata nel registro degli accessi. |
| **Cancellazione** (art. 17) | Scheda nel cestino, poi eliminazione definitiva (di serie con password), appuntamenti compresi. **Restano le copie già fatte**, cifrate: vedi sotto. Gli appuntamenti senza scheda si eliminano dall'agenda, subito e senza cestino (nei backup già fatti restano finché quelle copie esistono). `[Valutare a cura dello studio gli obblighi di conservazione della documentazione clinica prima di cancellare.]` |
| **Limitazione** (art. 18) | `[Misura organizzativa a cura dello studio.]` |

> **Copie che possono contenere ancora un paziente eliminato.** L'eliminazione definitiva riguarda
> l'archivio in uso. Il programma non tocca queste copie, tutte cifrate, che servono a tornare indietro:
>
> - il **backup**: il database e i documenti eliminati restano nello storico per circa 7 giorni di
>   backup; gli ZIP dell'archivio finché esistono;
> - `gestionale.db.pre-v…`, nella cartella dei dati (`%APPDATA%\com.p0ng.mednagement`): il database
>   com'era prima di un aggiornamento del programma;
> - `archivio-sostituito-…`, nella stessa cartella: l'archivio intero messo da parte da un ripristino.
>
> Le ultime due **non scadono da sole**. Se la cancellazione deve valere anche lì, si eliminano a mano
> da Esplora file, con il programma chiuso, dopo aver controllato che l'archivio in uso sia completo e
> che ci sia un backup recente. `[Indicare chi lo fa e quando.]`

> Lo ZIP esportato contiene i dati **in chiaro**, perché è destinato al paziente. Va consegnato in
> modo sicuro e poi cancellato dal computer.

## 3. Violazione dei dati (data breach)

In caso di furto o smarrimento del computer o del disco del backup, i dati sono **cifrati** e non
leggibili senza la password o la chiave di recupero. È un elemento da considerare nella
valutazione del rischio per gli interessati e degli obblighi di notifica (artt. 33 e 34 GDPR), che
resta a carico dello studio. La protezione vale se la password è robusta e non è conservata
insieme al computer o al disco.

## 4. Misure organizzative consigliate allo studio

Il programma da solo non basta. Misure da valutare e indicare nel registro:

- `[ ]` Password dell'archivio robusta, comunicata solo alle persone autorizzate.
- `[ ]` Foglio della chiave di recupero custodito in luogo sicuro (es. cassaforte).
- `[ ]` Account Windows con password per ogni postazione, e blocco dello schermo quando ci si
  allontana.
- `[ ]` Cifratura del disco del computer (BitLocker), aggiornamenti di Windows e antivirus attivi.
- `[ ]` Backup su disco esterno o di rete, con verifica periodica del ripristino e, se possibile,
  una copia fuori sede.
- `[ ]` Persone autorizzate al trattamento istruite (art. 29 GDPR), per esempio con la guida
  `guida-studio.md`.
- `[ ]` Procedura per le richieste degli interessati e per le violazioni dei dati.

---

*Documento fornito con MedNagement (licenza Apache-2.0). Descrive il funzionamento del programma
e non sostituisce le valutazioni del titolare del trattamento.*
