// Casi di esempio della demo pubblica (`npm run build:demo`): servono a vedere schede, richiami e
// statistiche di uno studio avviato. Persone, recapiti e storie cliniche sono INVENTATI.
// Le date sono in giorni rispetto a oggi, così la demo non invecchia. I test e `npm run dev`
// restano sui pochi pazienti di mock.ts.

import { computeFiscalCode } from "../fiscalCode";
import type { CategoryTag, DocumentInfo, Guardian, Patient, PatientNote, ToothCondition } from "./types";

type DemoPatient = Omit<Patient, "summary">;

/** Giorni fa, motivo, testo, denti, richiamo (giorni da oggi, negativo = scaduto). */
type Visit = [ago: number, reason: string, body: string, teeth?: number[], recall?: number];
/** Giorni fa, nome del file, categoria, denti. */
type Doc = [ago: number, name: string, tag: CategoryTag, teeth?: number[]];

interface Case {
  /** Scheda già presente in mock.ts da arricchire. */
  id?: string;
  last: string;
  first: string;
  sex: "M" | "F";
  born: string;
  place: keyof typeof PLACES;
  allergies?: string;
  conditions?: string;
  medications?: string;
  clinicalNotes?: string;
  guardian?: Pick<Guardian, "role" | "name">;
  chart?: Record<number, ToothCondition[]>;
  /** Informativa privacy ancora da firmare. */
  privacyMissing?: true;
  /** Recapiti che mancano nella scheda. */
  noPhone?: true;
  noEmail?: true;
  /** Giorni fa in cui è stata aperta la scheda, se non c'è ancora nessuna visita. */
  opened?: number;
  visits: Visit[];
  docs?: Doc[];
}

const PLACES = {
  Roma: ["Roma (RM)", "H501"],
  Milano: ["Milano (MI)", "F205"],
  Napoli: ["Napoli (NA)", "F839"],
  Torino: ["Torino (TO)", "L219"],
  Bologna: ["Bologna (BO)", "A944"],
  Firenze: ["Firenze (FI)", "D612"],
  Bari: ["Bari (BA)", "A662"],
  Palermo: ["Palermo (PA)", "G273"],
  Genova: ["Genova (GE)", "D969"],
  Verona: ["Verona (VR)", "L781"],
  Catania: ["Catania (CT)", "C351"],
} as const;

const missing = (...teeth: number[]): Record<number, ToothCondition[]> =>
  Object.fromEntries(teeth.map((t) => [t, ["mancante"]]));

const CASES: Case[] = [
  {
    id: "p2", last: "De Luca", first: "Maria Grazia", sex: "F", born: "1972-11-02", place: "Napoli",
    chart: { 26: ["otturazione"], 37: ["otturazione"] },
    visits: [
      [540, "Prima visita", "Nessun dolore. Chiede un parere sull'affollamento degli incisivi inferiori."],
      [365, "Igiene", "Igiene professionale. Gengive sanguinanti in zona 33-43, rivista la tecnica di spazzolamento."],
    ],
  },
  {
    id: "p3", last: "Esposito", first: "Giovanni", sex: "M", born: "1990-06-21", place: "Napoli",
    chart: { 18: ["mancante"], 36: ["otturazione"], 46: ["devitalizzato"] },
    visits: [
      [30, "Dolore 46", "Dolore spontaneo notturno da tre giorni. Carie profonda 46, pulpite. Proposta devitalizzazione, accetta.", [46]],
      [23, "Devitalizzazione 46, prima seduta", "Anestesia tronculare, diga, sagomatura dei canali. Medicazione e otturazione provvisoria.", [46]],
      [16, "Devitalizzazione 46, chiusura", "Asintomatico. Canali chiusi, controllo radiografico nella norma.", [46]],
      [6, "Ricostruzione 46", "Ricostruzione con perno in fibra. Al prossimo appuntamento impronta per la corona.", [46], 9],
    ],
    docs: [
      [30, "Endorale 46 iniziale.png", "Endorale", [46]],
      [23, "Consenso cura canalare.pdf", "Consenso"],
      [16, "Endorale 46 fine cura.png", "Endorale", [46]],
    ],
  },
  {
    id: "p4", last: "Romano", first: "Francesca", sex: "F", born: "2011-01-30", place: "Roma",
    guardian: { role: "genitore", name: "Romano Paola" },
    visits: [
      [150, "Prima visita ortodontica", "Affollamento superiore e inferiore, morso profondo. Accompagnata dalla madre."],
      [136, "Studio del caso", "Panoramica, teleradiografia e impronte. Spiegato il piano di cura: apparecchio fisso, circa 20 mesi."],
      [112, "Montaggio apparecchio", "Attacchi superiori e inferiori. Date le istruzioni per la pulizia e la cera."],
      [80, "Controllo ortodonzia", "Cambio archi. Igiene discreta, insistere con lo scovolino."],
      [50, "Controllo ortodonzia", "Reincollato l'attacco del 14, si era staccato mangiando.", [14]],
      [20, "Controllo ortodonzia", "Allineamento superiore quasi completo. Cambio arco inferiore.", [], 10],
    ],
    docs: [
      [136, "Panoramica ortodonzia.jpg", "Panoramica"],
      [136, "Teleradiografia.jpg", "Altro"],
      [130, "Preventivo ortodonzia.pdf", "Preventivo"],
      [112, "Consenso ortodonzia firmato.pdf", "Consenso"],
    ],
  },
  {
    id: "p5", last: "Rossini", first: "Luca", sex: "M", born: "1985-09-09", place: "Milano",
    chart: { 25: ["otturazione"], 47: ["otturazione"] },
    visits: [
      [60, "Prima visita", "Arriva su consiglio di un amico. Carie interprossimale 25, tartaro diffuso.", [25]],
      [45, "Otturazione 25", "Otturazione in composito, controllato il punto di contatto.", [25]],
      [32, "Igiene", "Igiene professionale. Prossima fra sei mesi.", [], 148],
    ],
    docs: [[60, "Bite-wing sinistra.png", "Endorale", [25]]],
  },
  {
    last: "Ferrari", first: "Elena", sex: "F", born: "1979-04-17", place: "Milano",
    chart: { 17: ["otturazione"], 46: ["impianto", "corona"] },
    visits: [
      [330, "Dolore 46 alla masticazione", "Vecchia devitalizzazione, frattura verticale della radice. Dente non recuperabile.", [46]],
      [318, "Estrazione 46", "Estrazione senza complicazioni, due punti di sutura. Date le istruzioni scritte.", [46]],
      [230, "Impianto 46", "Guarigione ossea buona. Inserito l'impianto, buona stabilità primaria.", [46]],
      [219, "Rimozione suture", "Ferita pulita, nessun fastidio.", [46]],
      [125, "Scopertura impianto 46", "Impianto integrato. Messa la vite di guarigione.", [46]],
      [105, "Impronta 46", "Impronta digitale e scelta del colore (A2).", [46]],
      [88, "Consegna corona 46", "Corona avvitata, occlusione controllata. Soddisfatta del risultato.", [46], 92],
    ],
    docs: [
      [330, "Endorale 46 frattura.png", "Endorale", [46]],
      [318, "Consenso estrazione.pdf", "Consenso"],
      [240, "Preventivo impianto 46.pdf", "Preventivo"],
      [230, "Consenso implantologia.pdf", "Consenso"],
      [230, "Endorale 46 impianto.png", "Endorale", [46]],
      [88, "Endorale 46 corona.png", "Endorale", [46]],
    ],
  },
  {
    last: "Ricci", first: "Giuseppe", sex: "M", born: "1951-12-05", place: "Roma",
    noEmail: true,
    conditions: "Fibrillazione atriale", medications: "Apixaban 5 mg, bisoprololo 2,5 mg",
    clinicalNotes: "In terapia anticoagulante: sentire il cardiologo prima di interventi chirurgici.",
    chart: { ...missing(18, 28, 31, 41), 16: ["otturazione"], 36: ["corona"] },
    visits: [
      [700, "Prima visita parodontale", "Tasche diffuse, 31 e 41 già persi. Spiegata l'importanza dei controlli ravvicinati."],
      [410, "Mantenimento parodontale", "Situazione stabile rispetto al sondaggio precedente."],
      [302, "Mantenimento parodontale", "Sanguinamento ridotto. Usa lo scovolino ogni giorno."],
      [196, "Mantenimento parodontale", "Tasca di 5 mm distale al 16, levigatura localizzata.", [16]],
      [103, "Mantenimento parodontale", "Tasca del 16 ridotta a 4 mm.", [16]],
      [12, "Mantenimento parodontale", "Stabile. Conferma la terapia anticoagulante invariata.", [], 85],
    ],
    docs: [
      [700, "Panoramica.jpg", "Panoramica"],
      [700, "Lettera del cardiologo.pdf", "Referto"],
      [196, "Cartella parodontale.pdf", "Documenti cartacei"],
    ],
  },
  {
    last: "Marino", first: "Chiara", sex: "F", born: "1994-08-23", place: "Napoli", allergies: "Lattice",
    chart: { 14: ["otturazione"], 15: ["otturazione"] },
    visits: [
      [280, "Prima visita", "Sensibilità al freddo in alto a destra. Carie 14 e 15. Allergica al lattice: usare guanti e diga senza lattice.", [14, 15]],
      [272, "Otturazione 14", "Composito, diga senza lattice.", [14]],
      [265, "Otturazione 15", "Composito. Sensibilità al freddo già migliorata.", [15]],
      [258, "Igiene", "Igiene professionale e consigli per casa."],
      [75, "Igiene e controllo", "Nessuna nuova carie. Otturazioni in ordine.", [], 110],
    ],
    docs: [[280, "Bite-wing destra.png", "Endorale", [14, 15]]],
  },
  {
    last: "Greco", first: "Antonio", sex: "M", born: "1963-02-11", place: "Bari",
    conditions: "Diabete di tipo 2", medications: "Metformina 1000 mg",
    clinicalNotes: "Preferisce appuntamenti al mattino, dopo colazione.",
    chart: { 24: ["ponte"], 25: ["ponte"], 26: ["ponte"], 38: ["mancante"] },
    visits: [
      [358, "Prima visita", "Manca il 25 da anni, mastica solo a destra. Non vuole impianti: proposto ponte 24-26.", [24, 25, 26]],
      [350, "Igiene", "Igiene prima del lavoro protesico. Diabete ben controllato."],
      [336, "Preparazione ponte 24-26", "Preparati i pilastri 24 e 26, provvisorio in resina.", [24, 26]],
      [321, "Prova struttura", "Struttura precisa, colore A3.", [24, 25, 26]],
      [306, "Cementazione ponte", "Ponte cementato. Mostrato come usare il filo interdentale per ponti.", [24, 25, 26]],
      [118, "Igiene e controllo ponte", "Ponte in ordine, gengiva sana.", [24, 25, 26], 62],
    ],
    docs: [
      [358, "Panoramica.jpg", "Panoramica"],
      [352, "Preventivo ponte.pdf", "Preventivo"],
    ],
  },
  {
    last: "Bruno", first: "Sofia", sex: "F", born: "2017-05-19", place: "Torino",
    guardian: { role: "genitore", name: "Bruno Matteo" },
    chart: { 74: ["carie"], 85: ["otturazione"] },
    visits: [
      [212, "Prima visita", "Un po' spaventata, poi collabora. Carie 85, inizio di carie 74 da sorvegliare.", [74, 85]],
      [202, "Otturazione 85", "Seduta breve, bravissima.", [85]],
      [192, "Sigillatura primi molari", "Sigillati i quattro primi molari permanenti. Rivedere il 74 fra sei mesi.", [16, 26, 36, 46], -12],
    ],
    docs: [[212, "Consenso firmato dal padre.pdf", "Consenso"]],
  },
  {
    last: "Conti", first: "Alessandro", sex: "M", born: "1988-10-28", place: "Torino",
    chart: { 38: ["mancante"], 48: ["da_estrarre"] },
    visits: [
      [95, "Urgenza: gonfiore 38", "Pericoronite del 38 semincluso. Lavaggi e terapia medica, estrazione a infiammazione risolta.", [38]],
      [84, "Estrazione 38", "Estrazione chirurgica, tre punti. Consigliati ghiaccio e dieta morbida.", [38]],
      [77, "Rimozione suture 38", "Guarigione regolare. Vuole togliere anche il 48, ma più avanti.", [38, 48]],
      [33, "Programmazione estrazione 48", "Rivista la panoramica: radici lontane dal nervo. Fissato l'intervento.", [48], 6],
    ],
    docs: [
      [95, "Panoramica ottavi.jpg", "Panoramica"],
      [84, "Consenso estrazione 38.pdf", "Consenso"],
    ],
  },
  {
    last: "Costa", first: "Laura", sex: "F", born: "1968-07-14", place: "Genova",
    conditions: "Ipotiroidismo", medications: "Levotiroxina 75 mcg",
    clinicalNotes: "Serra i denti di notte: porta il bite.",
    chart: { 11: ["otturazione"], 37: ["devitalizzato", "corona"] },
    visits: [
      [240, "Prima visita", "Mal di testa al risveglio, denti consumati. Sospetto bruxismo."],
      [232, "Impronte per bite", "Impronte e registrazione del morso."],
      [218, "Consegna bite", "Bite notturno rigido, ritoccati i contatti."],
      [160, "Controllo bite", "Dorme meglio, mal di testa quasi scomparso."],
      [40, "Scheggiatura 11", "Bordo scheggiato, ricostruito in composito nella stessa seduta.", [11], 140],
    ],
  },
  {
    last: "Giordano", first: "Salvatore", sex: "M", born: "1946-01-09", place: "Palermo",
    noEmail: true,
    conditions: "Cardiopatia ischemica, portatore di pacemaker",
    medications: "Acido acetilsalicilico 100 mg, atorvastatina 20 mg",
    clinicalNotes: "Pacemaker: attenzione agli strumenti a ultrasuoni. Viene accompagnato dalla figlia.",
    chart: missing(18, 17, 16, 15, 14, 13, 12, 11, 21, 22, 23, 24, 25, 26, 27, 28, 36, 46),
    visits: [
      [270, "Prima visita", "Vecchia protesi superiore instabile, fa fatica a mangiare. Proposta protesi totale nuova."],
      [256, "Impronta protesi superiore", "Impronta con portaimpronte individuale."],
      [242, "Registrazione del morso", "Scelti forma e colore dei denti con la figlia."],
      [228, "Prova denti", "Estetica approvata, piccola correzione della linea mediana."],
      [214, "Consegna protesi superiore", "Buona tenuta. Istruzioni per la pulizia."],
      [207, "Ritocco protesi", "Punto di decubito a sinistra, ritoccato."],
      [90, "Controllo protesi", "Nessun fastidio, mangia bene.", [], 90],
    ],
    docs: [
      [270, "Elenco farmaci.pdf", "Documenti cartacei"],
      [268, "Preventivo protesi.pdf", "Preventivo"],
    ],
  },
  {
    last: "Rizzo", first: "Martina", sex: "F", born: "2001-03-27", place: "Catania",
    visits: [
      [170, "Prima visita", "Bocca sana. Vorrebbe denti più bianchi per la laurea."],
      [158, "Igiene", "Igiene professionale prima dello sbiancamento."],
      [149, "Sbiancamento domiciliare", "Consegnate mascherine e gel. Colore iniziale A3."],
      [129, "Controllo sbiancamento", "Colore finale A1, lieve sensibilità già passata.", [], 50],
    ],
  },
  {
    last: "Lombardi", first: "Marco", sex: "M", born: "1975-06-03", place: "Milano", allergies: "Ibuprofene",
    chart: { 26: ["devitalizzato", "corona"], 46: ["otturazione"] },
    visits: [
      [141, "Urgenza: ascesso 26", "Vecchia cura canalare incompleta, lesione apicale. Proposto il ritrattamento. No ibuprofene.", [26]],
      [133, "Ritrattamento 26, prima seduta", "Rimossa la vecchia otturazione canalare, trovato un quarto canale.", [26]],
      [124, "Ritrattamento 26, chiusura", "Asintomatico, canali chiusi.", [26]],
      [112, "Ricostruzione e impronta 26", "Perno in fibra, provvisorio.", [26]],
      [96, "Corona 26", "Corona in ceramica cementata. Controllo radiografico della lesione a sei mesi.", [26], 84],
    ],
    docs: [
      [141, "Endorale 26 ascesso.png", "Endorale", [26]],
      [138, "Preventivo 26.pdf", "Preventivo"],
      [124, "Endorale 26 fine cura.png", "Endorale", [26]],
    ],
  },
  {
    last: "Moretti", first: "Anna", sex: "F", born: "1956-09-30", place: "Bologna",
    conditions: "Osteoporosi", medications: "Acido alendronico 70 mg a settimana",
    clinicalNotes: "Assume bifosfonati: valutare con il medico prima di ogni estrazione.",
    chart: { 14: ["da_estrarre"], 35: ["corona"], 36: ["corona"] },
    visits: [
      [52, "Frattura 14", "Corona del 14 fratturata sotto gengiva, non recuperabile. Prima dell'estrazione serve il parere del medico.", [14]],
      [44, "Igiene", "Igiene professionale e motivazione. Consegnata la lettera per il medico curante."],
      [24, "Rivalutazione 14", "Asintomatico. Porterà la risposta del medico al prossimo appuntamento.", [14], -4],
    ],
    docs: [
      [52, "Endorale 14.png", "Endorale", [14]],
      [44, "Lettera al medico curante.pdf", "Documenti cartacei"],
    ],
  },
  {
    last: "Barbieri", first: "Davide", sex: "M", born: "1997-11-16", place: "Verona",
    chart: { 21: ["otturazione"] },
    visits: [
      [66, "Trauma 21", "Caduta in bicicletta, frattura dello smalto e della dentina del 21. Ricostruito subito in composito.", [21]],
      [59, "Controllo vitalità 21", "Risponde al freddo, nessuna mobilità.", [21]],
      [36, "Controllo vitalità 21", "Vitale, radiografia nella norma. Consigliato il paradenti.", [21], 54],
    ],
    docs: [
      [66, "Endorale 21 trauma.png", "Endorale", [21]],
      [66, "Certificato per assicurazione.pdf", "Certificato"],
      [36, "Endorale 21 controllo.png", "Endorale", [21]],
    ],
  },
  {
    last: "Fontana", first: "Giulia", sex: "F", born: "1983-01-22", place: "Firenze",
    conditions: "Asma lieve", medications: "Salbutamolo al bisogno",
    chart: { 27: ["otturazione"], 36: ["otturazione"] },
    visits: [
      [345, "Prima visita", "Si è trasferita da poco in città. Vecchia otturazione 36 infiltrata.", [36]],
      [338, "Otturazione 36", "Rimossa la vecchia otturazione, nuova in composito.", [36]],
      [329, "Igiene", "Igiene professionale."],
      [155, "Igiene e controllo", "Tutto in ordine."],
      [1, "Igiene e controllo", "Tutto in ordine, buona igiene. Ci vediamo fra sei mesi.", [], 180],
    ],
    docs: [[345, "Panoramica.jpg", "Panoramica"]],
  },
  {
    last: "Santoro", first: "Vincenzo", sex: "M", born: "1960-05-08", place: "Napoli",
    conditions: "Fumatore, circa 15 sigarette al giorno",
    chart: { 16: ["mancante"], 45: ["otturazione"] },
    visits: [
      [185, "Macchia bianca sulla guancia", "Lesione bianca non asportabile sulla mucosa sinistra, circa 1 cm. Rivalutare fra due settimane."],
      [171, "Controllo lesione", "Invariata. Inviato in ospedale per la biopsia."],
      [148, "Lettura referto", "Esame istologico: nessuna displasia. Consigliato di smettere di fumare, controlli periodici."],
      [57, "Controllo lesione", "Lesione ridotta. È sceso a 5 sigarette al giorno.", [], 40],
    ],
    docs: [[150, "Referto istologico.pdf", "Referto"]],
  },
  {
    last: "Mariani", first: "Paola", sex: "F", born: "1971-03-04", place: "Firenze",
    chart: { 35: ["impianto"], 46: ["otturazione"] },
    visits: [
      [75, "Prima visita", "Dente 35 perso due anni fa, vorrebbe un impianto. Osso apparentemente sufficiente.", [35]],
      [61, "Piano implantare 35", "Rivista la TC, consegnato il preventivo. Accetta.", [35]],
      [38, "Impianto 35", "Intervento regolare, buona stabilità primaria.", [35]],
      [29, "Rimozione suture", "Guarigione ottima. Attesa di circa tre mesi prima della corona.", [35], 52],
    ],
    docs: [
      [75, "Panoramica.jpg", "Panoramica"],
      [61, "Preventivo impianto 35.pdf", "Preventivo"],
      [38, "Consenso implantologia.pdf", "Consenso"],
      [38, "Endorale 35 impianto.png", "Endorale", [35]],
    ],
  },
  {
    last: "Rinaldi", first: "Tommaso", sex: "M", born: "2013-07-12", place: "Bologna", allergies: "Arachidi",
    guardian: { role: "genitore", name: "Rinaldi Federica" },
    chart: { 36: ["otturazione"] },
    visits: [
      [100, "Prima visita", "Carie 36. Beve molte bibite: parlato con la madre delle abitudini.", [36]],
      [92, "Otturazione 36", "Otturazione in composito, collaborativo.", [36]],
      [85, "Igiene e sigillature", "Sigillati 37 e 47. Gioca a rugby: consigliato il paradenti.", [37, 47], 95],
    ],
  },
  {
    last: "Caruso", first: "Rosa", sex: "F", born: "1938-10-02", place: "Catania",
    conditions: "Ipertensione, lieve demenza", medications: "Amlodipina 5 mg",
    clinicalNotes: "Spiegare le cure anche all'amministratore di sostegno.",
    guardian: { role: "amministratore", name: "Caruso Ignazio" },
    chart: missing(16, 17, 26, 27, 33, 36, 37, 46, 47),
    visits: [
      [226, "Dolore 33", "Radice residua 33 dolente. Parlato con l'amministratore di sostegno, autorizza l'estrazione.", [33]],
      [215, "Estrazione 33", "Pressione 135/80 prima dell'intervento. Nessuna complicazione.", [33]],
      [204, "Aggiunta dente alla protesi", "Aggiunto il 33 alla protesi parziale inferiore.", [33]],
      [45, "Controllo protesi", "Protesi stabile, ben pulita.", [], 135],
    ],
    docs: [
      [226, "Nomina amministratore di sostegno.pdf", "Documenti cartacei"],
      [215, "Consenso estrazione 33.pdf", "Consenso"],
    ],
  },
  {
    last: "Ferrara", first: "Stefano", sex: "M", born: "1992-12-20", place: "Palermo", allergies: "Penicillina",
    chart: { 36: ["devitalizzato"], 37: ["carie"] },
    visits: [
      [11, "Urgenza: dolore 36", "Dolore forte alla percussione. Aperta la camera pulpare, sollievo immediato. Allergico alla penicillina.", [36]],
      [4, "Devitalizzazione 36", "Sagomatura e chiusura dei canali. Poi ricostruzione, e carie 37 da curare.", [36, 37], 7],
    ],
    docs: [
      [11, "Endorale 36.png", "Endorale", [36]],
      [4, "Endorale 36 fine cura.png", "Endorale", [36]],
    ],
  },
  {
    last: "Galli", first: "Silvia", sex: "F", born: "1966-08-06", place: "Milano",
    chart: { 27: ["corona"], 45: ["carie"], 46: ["carie"] },
    visits: [
      [9, "Prima visita", "Non andava dal dentista da sei anni. Due carie a destra, gengive infiammate.", [45, 46]],
      [2, "Igiene", "Molto tartaro, gengive già meno arrossate. Al prossimo appuntamento otturazioni 45 e 46.", [], 14],
    ],
    docs: [
      [9, "Panoramica.jpg", "Panoramica"],
      [9, "Preventivo otturazioni.pdf", "Preventivo"],
    ],
  },
  {
    last: "Martini", first: "Roberto", sex: "M", born: "1980-02-25", place: "Genova",
    privacyMissing: true,
    conditions: "Reflusso gastroesofageo", medications: "Omeprazolo 20 mg",
    chart: { 15: ["carie"] },
    visits: [
      [5, "Prima visita", "Sensibilità diffusa, smalto eroso dal reflusso. Piccola carie 15. Consigliato dentifricio al fluoro.", [15], 12],
    ],
    docs: [[5, "Bite-wing destra.png", "Endorale", [15]]],
  },
  {
    last: "Leone", first: "Beatrice", sex: "F", born: "1999-09-15", place: "Roma",
    chart: missing(18, 28),
    visits: [
      [260, "Prima visita ortodontica", "Lieve affollamento, recidiva dopo l'apparecchio da ragazza. Chiede gli allineatori trasparenti."],
      [246, "Scansione per allineatori", "Scansione delle due arcate, 22 mascherine previste."],
      [225, "Consegna allineatori", "Incollati gli attacchi, consegnate le prime 4 mascherine."],
      [183, "Controllo allineatori", "Le porta circa 20 ore al giorno. Mascherine 5-8."],
      [141, "Controllo allineatori", "Movimento come previsto. Mascherine 9-12."],
      [98, "Controllo allineatori", "Riduzione interprossimale in zona 33-43. Mascherine 13-16."],
      [56, "Controllo allineatori", "Reincollato l'attacco del 23. Mascherine 17-19.", [23]],
      [14, "Controllo allineatori", "Consegnate le ultime mascherine, 20-22. Poi contenzione.", [], 28],
    ],
    docs: [
      [250, "Preventivo allineatori.pdf", "Preventivo"],
      [246, "Arcata superiore.stl", "Scan 3D"],
      [246, "Arcata inferiore.stl", "Scan 3D"],
      [225, "Consenso ortodonzia.pdf", "Consenso"],
    ],
  },
  {
    last: "Longo", first: "Enrico", sex: "M", born: "1954-04-01", place: "Bari",
    noEmail: true,
    conditions: "Ipertensione", medications: "Valsartan 80 mg",
    chart: { 16: ["corona"], 26: ["otturazione"], 47: ["mancante"] },
    visits: [
      [560, "Prima visita", "Controllo generale dopo molti anni. Corona 16 in buono stato.", [16]],
      [384, "Igiene", "Igiene professionale."],
      [207, "Igiene e controllo", "Leggera recessione 13, per ora solo da osservare.", [13], -25],
    ],
    docs: [[560, "Panoramica.jpg", "Panoramica"]],
  },
  {
    last: "Serra", first: "Valentina", sex: "F", born: "1990-12-11", place: "Genova", allergies: "Nichel",
    chart: { 16: ["otturazione"], 17: ["otturazione"], 47: ["otturazione"] },
    visits: [
      [118, "Prima visita", "Tre carie da curare in due sedute.", [16, 17, 47]],
      [110, "Otturazioni 16 e 17", "Due otturazioni in composito nella stessa seduta.", [16, 17]],
      [104, "Otturazione 47", "Otturazione in composito.", [47]],
      [97, "Igiene", "Igiene professionale. Prossimo controllo fra sei mesi.", [], 83],
    ],
    docs: [[118, "Bite-wing.png", "Endorale", [16, 17, 47]]],
  },
  {
    last: "Vitale", first: "Giorgio", sex: "M", born: "1970-07-29", place: "Verona", conditions: "Ex fumatore",
    chart: { 26: ["otturazione"], 48: ["mancante"] },
    visits: [
      [55, "Prima visita parodontale", "Gengive che sanguinano. Tasche di 5-6 mm nei settori posteriori."],
      [48, "Levigatura, lato destro", "Levigatura radicolare in anestesia, quadranti 1 e 4."],
      [41, "Levigatura, lato sinistro", "Quadranti 2 e 3. Lato destro già molto meno infiammato."],
      [18, "Controllo gengive", "Sanguinamento quasi scomparso. Rivalutazione completa a tre mesi.", [], 50],
    ],
    docs: [
      [55, "Panoramica.jpg", "Panoramica"],
      [55, "Cartella parodontale.pdf", "Documenti cartacei"],
    ],
  },
  // pazienti che non si vedono da tempo, o che devono ancora venire: servono ai filtri dell'elenco
  {
    last: "Pellegrini", first: "Marta", sex: "F", born: "1987-05-26", place: "Bologna",
    chart: { 24: ["otturazione"], 47: ["carie"] },
    visits: [
      [420, "Prima visita", "Carie 24 e 47. Preferisce iniziare dal 24, che dà fastidio.", [24, 47]],
      [411, "Otturazione 24", "Otturazione in composito. Resta da curare il 47.", [24]],
      [245, "Igiene", "Igiene professionale. Ricordata la carie 47, richiama lei per fissare.", [47]],
    ],
    docs: [[420, "Bite-wing.png", "Endorale", [24, 47]]],
  },
  {
    last: "Sanna", first: "Piero", sex: "M", born: "1959-12-18", place: "Genova",
    noEmail: true,
    privacyMissing: true,
    chart: { 36: ["da_estrarre"], 37: ["mancante"] },
    visits: [
      [620, "Dolore 36", "Dente molto mobile, proposta estrazione. Vuole pensarci.", [36]],
      [430, "Controllo 36", "Ancora indeciso, per ora non ha dolore.", [36]],
    ],
    docs: [[620, "Endorale 36.png", "Endorale", [36]]],
  },
  {
    last: "Testa", first: "Irene", sex: "F", born: "1978-10-07", place: "Roma",
    noPhone: true,
    noEmail: true,
    chart: { 15: ["otturazione"] },
    visits: [
      [950, "Prima visita", "Carie 15.", [15]],
      [942, "Otturazione 15", "Otturazione in composito.", [15]],
      [790, "Igiene", "Igiene professionale."],
    ],
  },
  {
    last: "Neri", first: "Simone", sex: "M", born: "2004-02-19", place: "Firenze",
    noPhone: true,
    privacyMissing: true,
    opened: 3,
    visits: [],
  },
];

/** Tipo e peso indicativo dei file per estensione. */
const FILES: Record<string, [mime: string, bytes: number]> = {
  jpg: ["image/jpeg", 2_300_000],
  png: ["image/png", 620_000],
  pdf: ["application/pdf", 140_000],
  stl: ["model/stl", 31_000_000],
};

/** Festività italiane a data fissa (mese-giorno). */
const HOLIDAYS = ["01-01", "01-06", "04-25", "05-01", "06-02", "08-15", "11-01", "12-08", "12-25", "12-26"];

/** Il giorno a `offset` giorni da oggi; se lo studio è chiuso, l'ultimo giorno di lavoro prima. */
function workday(today: Date, offset: number): string {
  const d = new Date(Date.UTC(today.getFullYear(), today.getMonth(), today.getDate() + offset));
  while ([0, 6].includes(d.getUTCDay()) || HOLIDAYS.includes(d.toISOString().slice(5, 10))) d.setUTCDate(d.getUTCDate() - 1);
  return d.toISOString().slice(0, 10);
}

export interface DemoCases {
  patients: DemoPatient[];
  notes: PatientNote[];
  documents: DocumentInfo[];
}

/** Schede, annotazioni e documenti. Le schede con un `id` di mock.ts vanno fuse con le esistenti. */
export function buildDemoCases(today: Date): DemoCases {
  const out: DemoCases = { patients: [], notes: [], documents: [] };
  const at = (ago: number, time: string) => `${workday(today, -ago)}T${time}:00.000Z`;

  CASES.forEach((c, i) => {
    const id = c.id ?? `demo-${i + 1}`;
    const days = c.visits.map((v) => v[0]);
    const opened = c.opened ?? Math.max(...days);
    const [birthPlace, birthPlaceCode] = PLACES[c.place];
    const phone = c.noPhone ? null : `+39 333 000 ${1000 + i * 37}`;
    const email = c.noEmail ? null : `${c.first}.${c.last}`.toLowerCase().replace(/\s+/g, "") + "@example.com";
    out.patients.push({
      id, firstName: c.first, lastName: c.last, birthDate: c.born, sex: c.sex, birthPlace, birthPlaceCode,
      fiscalCode: computeFiscalCode({ firstName: c.first, lastName: c.last, birthDate: c.born, sex: c.sex, placeCode: birthPlaceCode }),
      createdAt: at(opened, "08:00"), updatedAt: at(Math.min(opened, ...days), "10:00"), dataVersion: null, inTrash: false,
      // per i minori e chi ha un amministratore i recapiti sono quelli del referente
      phone: c.guardian ? null : phone, email: c.guardian ? null : email, address: null,
      guardian: c.guardian ? { ...c.guardian, fiscalCode: null, phone, email: null } : null,
      anamnesis: {
        allergies: c.allergies ?? "", conditions: c.conditions ?? "", medications: c.medications ?? "",
        clinicalNotes: c.clinicalNotes ?? "", updatedAt: at(opened, "08:15"),
      },
      chart: Object.entries(c.chart ?? {}).map(([tooth, conditions]) => ({ tooth: Number(tooth), conditions })),
      privacy: { signedOn: c.privacyMissing ? null : workday(today, -opened), documentId: null },
    });

    const docs = (c.docs ?? []).map(([ago, name, tag, teeth = []], k): DocumentInfo => {
      const [mimeType, bytes] = FILES[name.slice(name.lastIndexOf(".") + 1)];
      return {
        id: `${id}-d${k + 1}`, patientId: id, originalFilename: name, mimeType, categoryTag: tag, teeth,
        sizeBytes: Math.round(bytes * (1 + ((i * 7 + k * 13) % 10) / 25)), createdAt: at(ago, "09:30"), deletedAt: null, rotation: 0,
      };
    });
    out.documents.push(...docs);

    c.visits.forEach(([ago, reason, body, teeth = [], recall], k) => {
      const visitDate = workday(today, -ago);
      out.notes.push({
        id: `${id}-n${k + 1}`, patientId: id, visitDate, reason, body, teeth,
        nextVisitDate: recall === undefined ? null : workday(today, recall),
        documentIds: docs.filter((d) => d.createdAt.startsWith(visitDate)).map((d) => d.id),
        createdAt: at(ago, "10:00"), updatedAt: null,
      });
    });
  });
  return out;
}
