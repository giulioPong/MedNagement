// Moduli da stampare: testi di serie e compilazione con i dati del paziente.
// I testi sono MODELLI DI ESEMPIO: vanno adattati allo studio e verificati con il proprio
// consulente o con l'Ordine (lo dice anche la pagina delle Impostazioni dove si modificano).

import type { Patient } from "./api/types";
import { formatDate } from "./format";

export const PLACEHOLDERS: [string, string][] = [
  ["{{studio}}", "nome dello studio (Impostazioni)"],
  ["{{paziente}}", "cognome e nome"],
  ["{{nascita}}", "data di nascita"],
  ["{{luogo_nascita}}", "luogo di nascita"],
  ["{{codice_fiscale}}", "codice fiscale"],
  ["{{indirizzo}}", "indirizzo del paziente"],
  ["{{genitore_tutore}}", "genitore, tutore o amministratore di sostegno (nome, ruolo e codice fiscale)"],
  ["{{data}}", "data di oggi"],
];

export const DEFAULT_CONSENT = `CONSENSO INFORMATO AL TRATTAMENTO ODONTOIATRICO

Paziente: {{paziente}}, nato/a a {{luogo_nascita}} il {{nascita}}, codice fiscale {{codice_fiscale}}
Per il paziente minorenne o assistito: {{genitore_tutore}}

Trattamento proposto: ____________________________________________________________

Denti interessati: ______________________

Il/la sottoscritto/a dichiara di essere stato/a informato/a dall'odontoiatra, in modo chiaro e comprensibile, su:
- la diagnosi e la natura del trattamento proposto;
- i benefici attesi e le possibilità di successo;
- i rischi, i possibili effetti indesiderati e le complicanze;
- le alternative terapeutiche, compresa la possibilità di non eseguire il trattamento, e le loro conseguenze;
- i tempi e i costi indicativi.

Ha potuto fare domande e ha ricevuto risposte che ritiene esaurienti. Sa di poter revocare il consenso in qualsiasi momento.

[ ] ACCONSENTE        [ ] NON ACCONSENTE        al trattamento sopra indicato.

Data: {{data}}

Firma del paziente (o di chi ne esercita la responsabilità): ______________________________

Firma dell'odontoiatra: ______________________________`;

export const DEFAULT_PRIVACY = `INFORMATIVA SUL TRATTAMENTO DEI DATI PERSONALI
(art. 13 del Regolamento UE 2016/679 - GDPR)

Titolare del trattamento: {{studio}} - [indirizzo, recapiti, codice fiscale o partita IVA: da completare]

Finalità e base giuridica. I dati personali e i dati relativi alla salute sono trattati per la diagnosi, la cura e le prestazioni odontoiatriche (art. 9, par. 2, lett. h del Regolamento) e per gli adempimenti amministrativi, contabili e fiscali previsti dalla legge (art. 6, par. 1, lett. c).

Modalità. Il trattamento avviene su carta e con strumenti informatici, con misure di sicurezza adeguate: archivio cifrato, accesso protetto da password, registro degli accessi.

Destinatari. I dati sono trattati dal personale autorizzato dello studio e possono essere comunicati, solo per quanto necessario, a laboratori odontotecnici, consulenti e soggetti a cui la comunicazione è prevista dalla legge (per esempio il Sistema Tessera Sanitaria). I dati non sono diffusi né trasferiti fuori dall'Unione europea.

Conservazione. La documentazione clinica è conservata per il periodo previsto dalla normativa e dalle indicazioni deontologiche [da completare]; i dati amministrativi per i termini di legge.

Diritti. L'interessato può chiedere l'accesso ai propri dati, la rettifica, la cancellazione nei limiti di legge, la limitazione, la portabilità e opporsi al trattamento (artt. 15-22), rivolgendosi al titolare. Può proporre reclamo al Garante per la protezione dei dati personali (www.garanteprivacy.it).

Il conferimento dei dati è necessario per eseguire le prestazioni.

Il/la sottoscritto/a {{paziente}}, nato/a a {{luogo_nascita}} il {{nascita}}, codice fiscale {{codice_fiscale}}, dichiara di aver ricevuto e compreso l'informativa.

Data: {{data}}

Firma: ______________________________`;

const ROLE: Record<NonNullable<Patient["guardian"]>["role"], string> = {
  genitore: "genitore",
  tutore: "tutore legale",
  amministratore: "amministratore di sostegno",
};

/** `Rossi Anna (genitore), codice fiscale RSSNNA…`, o `null` se non c'è un referente. */
export function guardianText(p: Patient): string | null {
  const g = p.guardian;
  if (!g) return null;
  return `${g.name} (${ROLE[g.role]})${g.fiscalCode ? `, codice fiscale ${g.fiscalCode}` : ""}`;
}

/** Inserisce i dati nel modello; i campi mancanti diventano una riga da compilare a mano. */
export function fillTemplate(template: string, p: Patient, studio: string, today = new Date()): string {
  const blank = "______________";
  const values: Record<string, string> = {
    "{{studio}}": studio.trim() || blank,
    "{{paziente}}": `${p.lastName} ${p.firstName}`,
    "{{nascita}}": formatDate(p.birthDate),
    "{{luogo_nascita}}": p.birthPlace ?? blank,
    "{{codice_fiscale}}": p.fiscalCode ?? blank,
    "{{indirizzo}}": p.address ?? blank,
    "{{genitore_tutore}}": guardianText(p) ?? blank,
    "{{data}}": today.toLocaleDateString("it-IT", { day: "numeric", month: "long", year: "numeric" }),
  };
  return template.replace(/\{\{[a-z_]+\}\}/g, (m) => values[m] ?? m);
}
