# Prova da primo visitatore: un dentista curioso ma titubante

26 dicembre 2026, ramo `feat/sito-apertura`, versione 0.9.0. Provati il sito e la demo nel browser
(1024, 1366 e 375 px) e la schermata di primo avvio con l'archivio simulato. **Non provati**:
installazione su Windows, telefono vero, backup vero, file di un sensore vero.

Il personaggio è inventato: 48 anni, studio con un'assistente e una segretaria, un gestionale
che paga e non ama. I pensieri tra virgolette sono un'interpretazione, non quelli di un utente reale.
I punti con **[verificato]** sono invece comportamenti riprodotti.

## Diario

### Il sito

- **Titolo.** "Resta nel tuo studio. Ok, niente cloud, ho capito subito." Colpisce più di "gratis".
- **Nome.** "MedNagement… è un errore di battitura? Come lo dico alla segretaria?"
- **"Gratis".** Primo sospetto: "Dov'è la fregatura?". La risposta c'è, ma molto più in basso.
- **Video in apertura.** Lo guarda volentieri. È tagliato ai lati ("edNagement", "Collega"):
  per un attimo pensa che la pagina sia caricata male.
- **"Un solo computer per studio".** Si ferma. "Io ne ho due, reception e studio. Allora non fa per me?"
  Apprezza che sia detto subito, ma per molti la visita può finire qui.
- **Linguette colorate.** Belle, sembrano uno schedario. Però la sezione nuova sale sopra quella che sta
  ancora leggendo: scorrendo in fretta salta Agenda e guarda solo i colori.
- **"Chi non viene da sei mesi e ha ancora una carie?"** La frase migliore del sito: "Questo il mio
  gestionale non lo fa, o non l'ho mai trovato."
- **Radiografie.** Guarda l'immagine, non il testo. Nota subito che è disegnata.
- **Odontogramma.** "E le superfici? Mesiale, occlusale, distale? E i preventivi?"
- **Privacy.** Legge solo i grassetti. "La copia resta sullo stesso computer" lo inquieta: perché non me lo
  fa scegliere all'inizio?
- **Dietro MedNagement.** Qui si decide se fidarsi. "A fianco di un dentista": quale? Senza nome né città
  vale poco. "Sta ancora maturando, tienilo accanto al gestionale" è onesto, ma pensa: "Quindi scrivo tutto due volte?"
- **Il resto della giornata.** Saltato: sei riquadri grigi uguali, dopo tante sezioni colorate. Peccato,
  perché consensi precompilati e ZIP per il paziente gli interesserebbero.
- **Cosa non fa.** Letto tutto. È la sezione che gli dà più fiducia.
- **Domande.** Apre costo, computer rotto e password. L'avviso di Windows lo spaventa: "Ulteriori
  informazioni, Esegui comunque" è proprio quello che gli hanno insegnato a non fare.
- **GitHub, Apache 2.0, DICOM.** Ignorati.

### La demo

- **Password.** "Una password, di già?" Poi legge che è già scritta e prosegue.
- **Pagina iniziale.** Buona impressione: giornata, prossimo paziente, richiami. Si perde a guardare il
  grafico "Visite al mese", che è bello ma non gli serve adesso.
- **"· 30/01/2011".** Il puntino solitario sotto il nome del prossimo paziente sembra un difetto.
- **"Un appuntamento passato è ancora Fissato".** "Quale?" Apre l'agenda, e lì nessuno è evidenziato.
- **Passo 1, chi richiamare.** Clicca Pazienti e non vede "Filtri": è sotto i Richiami, bisogna scorrere.
  Accende i due filtri e non vede l'elenco: è sotto il pannello. Lo trova: tre nomi, "bello!". Ma senza numero
  di telefono: per chiamare deve aprire ogni scheda.
- **Passo 2, una radiografia.** Scrive "rossi m" come gli è stato detto: **0 pazienti trovati**. "Ecco, non
  funziona." Sono rimasti accesi i filtri del passo 1. È il momento in cui chiuderebbe la pagina.
- **Scheda di Rossi.** L'allergia in rosso che non sparisce mai lo colpisce più di tutto il resto.
- **Visualizzatore.** Fondo nero, negativo, contrasto: si sente a casa. La panoramica finta, con i denti a
  forma di candela, lo fa ridere. Cerca il confronto affiancato e la misura, non li trova.
- **Diario.** Semplice, veloce. "Una telefonata…" suggerita nel campo note: ottimo, la segretaria lo userà.
- **Dopo l'otturazione.** Scrive la visita "Otturazione 46", poi segna "Otturazione" sul dente. La carie
  resta e il 46 è ancora "Da trattare". "Devo toglierla io?"
- **Passo 3, appuntamento.** Il più riuscito: clic, cognome, fatto. Ma preme Invio sul nome e riceve un errore.
- **"Completato".** Si aspetta che gli chieda cosa ha fatto. Invece deve riscrivere tutto nel diario.
- **Settimana.** Una sola colonna: "E l'igienista, che lavora sull'altra poltrona?"
- **Nuovo paziente.** Scrive "5/3/71": rifiutato. Scrive "mila", vede Milano, preme Invio e si ritrova la
  scheda già creata, senza comune né codice fiscale.
- **Telefono.** Prova a inquadrare il codice, che nella demo è finto. "Telefono connesso" compare da solo e
  nella scheda appena creata trova una visita e un documento che non ha scritto lui.
- **Impostazioni.** Quattordici voci. Le chiude. "Disinstalla" e "quarantena" accanto al nome dello studio lo mettono a disagio.
- **Chiave di recupero (primo avvio).** Spiegata bene, ma pesa: "Se perdo il foglio perdo tutto?"

### Come se ne va

"Più curato di quello che pago. Ma ho due computer, dovrei scrivere tutto due volte e se si rompe scrivo
un'email. Lo mando al collega e ci ripenso." **Non lo installa oggi.** Lo farebbe con un motivo preciso per
usarlo accanto al gestionale (per esempio solo radiografie e richiami) e con il nome di un dentista che lo usa.

## Da sistemare, in ordine

1. **Una telefonata annotata cancella il richiamo. [verificato]** Galli Silvia, richiamo l'8 gennaio: ho scritto
   nel diario "Telefonato, non risponde" ed è sparita dai richiami (da 5 a 4 in arrivo), con "Ultima visita" a oggi.
   Ogni nota conta come visita se cade da 30 giorni prima del richiamo in poi. È così anche nell'app:
   `RECALL_STILL_DUE` in `src-tauri/src/db/notes.rs`. La stessa nota azzera anche "Non viene da 6 mesi"
   (`filters.rs`). Il campo invita a scrivere telefonate, e Rossi nella demo ha già questo problema.
   Serve distinguere nota e visita.
2. **Invio nel comune di nascita crea la scheda. [verificato]** Il testo "mila" va perso senza avviso. Invio dovrebbe
   scegliere il primo suggerimento.
3. **I tre passi della demo si ostacolano. [verificato]** I filtri del passo 1 fanno fallire il passo 2, e la
   spiegazione è fuori schermo. I filtri restano accesi anche cambiando schermata, quindi può succedere anche in studio.
   Rimedio: con zero risultati, dire subito "ci sono 2 filtri accesi" con "Togli i filtri" sotto la ricerca.
4. **Carie e otturazione insieme. [verificato]** Il dente resta da trattare. Può essere voluto (carie secondaria), ma
   va almeno proposto di togliere la carie.
5. **Elenco di chi chiamare senza telefono. [verificato]** Il numero serve proprio lì, e nei richiami.
6. **Invio nella ricerca del paziente, nuovo appuntamento. [verificato]** Dà errore invece di scegliere, al
   contrario della ricerca principale. L'errore resta visibile anche dopo aver scelto il paziente.
7. **"Completato" non porta al diario. [verificato]** Un "Scrivi la visita" già compilato eviterebbe la doppia scrittura.
8. **Allergia assente mentre si fissa l'appuntamento. [verificato]** Compare in agenda solo dopo.
9. **Disco del backup.** L'avviso è solo in Impostazioni: andrebbe proposto al primo avvio o nella pagina iniziale.
10. **Dettagli. [verificato]** Puntino orfano in `TodayCard`; anno a due cifre rifiutato; appuntamento passato non
    evidenziato in agenda; "denti 46" al singolare; nella demo il backup delle 19:00 risulta fatto alle 04:24.

### Sul sito

- Dire in apertura **perché usarlo accanto** a un altro gestionale, con un uso concreto.
- Spostare vicino a "Gratis" il motivo per cui lo è.
- Dare un nome, o almeno città e tipo di studio, al dentista (con il suo consenso).
- Chiamare sempre allo stesso modo "foglio di recupero" e "chiave di recupero".
- Sostituire la panoramica disegnata nella demo: è l'immagine che un dentista guarda per prima.

### Domande da fare a un dentista vero

Superfici dei denti, preventivi, più poltrone e secondo computer: sono mancanze che gli fanno dire di no, o
solo curiosità? Il personaggio non può rispondere.

## Da non toccare

Allergia sempre visibile, filtri combinabili, "Cosa non fa", visualizzatore su fondo nero, appuntamento in
pochi clic, ricerca con le prime lettere, tono dei testi.
