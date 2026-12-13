// Pezzi di sola visualizzazione della scheda del paziente.

import type { GuardianRole, Patient } from "../../api/types";
import { CopyValue } from "../../components/CopyValue";
import { PanelTitle } from "../../components/PanelTitle";
import { ageFrom, formatAge, formatDate, formatDateTime } from "../../format";

export const GUARDIAN_ROLE_LABELS: Record<GuardianRole, string> = {
  genitore: "Genitore",
  tutore: "Tutore legale",
  amministratore: "Amministratore di sostegno",
};
import type { Feedback } from "./usePatientActions";

/** Esito dell'ultima azione (salvataggi, export, errori), con Annulla o un'azione in più. */
export function FeedbackCallout({ feedback, onClose }: { feedback: Feedback; onClose: () => void }) {
  return (
    <div className={`callout ${feedback.tone}`} role="status">
      <div>
        <span>{feedback.text}</span>
        {feedback.items && feedback.items.length > 0 && (
          <ul className="feedback-items">
            {feedback.items.map((it, i) => (
              <li key={i}>{it}</li>
            ))}
          </ul>
        )}
      </div>
      <span className="row">
        {feedback.undo && (
          <button type="button" className="button small" onClick={feedback.undo}>
            Annulla
          </button>
        )}
        {feedback.action && (
          <button type="button" className="button small primary" onClick={feedback.action.run}>
            {feedback.action.label}
          </button>
        )}
        <button type="button" className="button quiet small" onClick={onClose}>
          Chiudi
        </button>
      </span>
    </div>
  );
}

/** Una riga "etichetta → valore": copiabile se c'è, "non indicato" (in grigio) se manca. */
function Fact(props: { label: string; value: string | null; copy?: boolean; missing?: string; mono?: boolean }) {
  const { value } = props;
  return (
    <div>
      <dt>{props.label}</dt>
      <dd className={!value ? "unset" : props.mono ? "mono-ish" : undefined}>
        {!value ? (props.missing ?? "non indicato") : props.copy ? <CopyValue value={value} label={props.label} /> : value}
      </dd>
    </div>
  );
}

/**
 * Genitore, tutore o amministratore di sostegno, nei contatti: è chi si chiama per un minore.
 * Per un minore senza referente un promemoria discreto; per un adulto senza referente nulla.
 */
function GuardianData({ patient }: { patient: Patient }) {
  const g = patient.guardian;
  if (!g) {
    const age = ageFrom(patient.birthDate);
    return age !== null && age < 18 ? (
      <p className="hint guardian-missing">Paziente minorenne: genitore o tutore non indicato (si aggiunge con "Modifica dati").</p>
    ) : null;
  }
  return (
    <div className="guardian-data">
      <h3>{GUARDIAN_ROLE_LABELS[g.role]}</h3>
      <dl className="info-rows">
        <Fact label="Cognome e nome" value={g.name} copy />
        <Fact label="Cellulare" value={g.phone} copy />
        <Fact label="Email" value={g.email} copy missing="non indicata" />
        <Fact label="Codice fiscale" value={g.fiscalCode} copy mono />
      </dl>
    </div>
  );
}

/** Riquadro "Contatti" della Panoramica: come raggiungere il paziente (o chi lo segue). */
export function ContactData({ patient }: { patient: Patient }) {
  return (
    <section className="panel overview-contacts" aria-labelledby="contacts-title">
      <PanelTitle id="contacts-title" icon="contacts">
        Contatti
      </PanelTitle>
      <dl className="info-rows">
        <Fact label="Cellulare" value={patient.phone} copy />
        <Fact label="Email" value={patient.email} copy missing="non indicata" />
        <Fact label="Indirizzo" value={patient.address} copy />
      </dl>
      <GuardianData patient={patient} />
    </section>
  );
}

/** Riquadro "Dati anagrafici" della Panoramica, con le date della scheda in fondo. */
export function PersonalData({ patient }: { patient: Patient }) {
  const birthPlace = patient.birthPlace ?? (patient.birthPlaceCode ? `codice ${patient.birthPlaceCode}` : null);
  const sex = patient.sex === "M" ? "maschio" : patient.sex === "F" ? "femmina" : null;
  return (
    <section className="panel personal" aria-labelledby="personal-title">
      <PanelTitle id="personal-title" icon="person">
        Dati anagrafici
      </PanelTitle>
      <dl className="info-rows">
        <Fact label="Nascita" value={`${formatDate(patient.birthDate)}, ${formatAge(patient.birthDate)}`} />
        <Fact label="Luogo di nascita" value={birthPlace} />
        <Fact label="Sesso" value={sex} />
        <Fact label="Codice fiscale" value={patient.fiscalCode} copy mono />
      </dl>
      <p className="record-dates">
        Scheda creata il {formatDateTime(Date.parse(patient.createdAt))}
        {patient.updatedAt && patient.updatedAt !== patient.createdAt && (
          <>
            <br />
            Ultima modifica il {formatDateTime(Date.parse(patient.updatedAt))}
          </>
        )}
      </p>
    </section>
  );
}
