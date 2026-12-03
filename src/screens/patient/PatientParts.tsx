// Pezzi di sola visualizzazione della scheda del paziente.

import type { Patient } from "../../api/types";
import { CopyValue } from "../../components/CopyValue";
import { formatAge, formatDate, formatDateTime } from "../../format";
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

/** Un dato anagrafico: copiabile se c'è, "non indicato" (in grigio) se manca. */
function Fact(props: { label: string; value: string | null; copy?: boolean; missing?: string; wide?: boolean; mono?: boolean }) {
  const { value } = props;
  return (
    <div className={props.wide ? "fact-wide" : undefined}>
      <dt>{props.label}</dt>
      <dd className={!value ? "unset" : props.mono ? "mono-ish" : undefined}>
        {!value ? (props.missing ?? "non indicato") : props.copy ? <CopyValue value={value} label={props.label} /> : value}
      </dd>
    </div>
  );
}

/** Sezione "Dati anagrafici" della Panoramica. */
export function PersonalData({ patient }: { patient: Patient }) {
  const birthPlace = patient.birthPlace ?? (patient.birthPlaceCode ? `codice ${patient.birthPlaceCode}` : null);
  const sex = patient.sex === "M" ? "maschio" : patient.sex === "F" ? "femmina" : null;
  return (
    <section className="personal" aria-labelledby="personal-title">
      <h2 id="personal-title">Dati anagrafici</h2>
      <dl className="facts">
        <Fact label="Nascita" value={`${formatDate(patient.birthDate)}, ${formatAge(patient.birthDate)}`} />
        <Fact label="Luogo di nascita" value={birthPlace} />
        <Fact label="Sesso" value={sex} />
        <Fact label="Codice fiscale" value={patient.fiscalCode} copy mono />
        <Fact label="Cellulare" value={patient.phone} copy />
        <Fact label="Email" value={patient.email} copy missing="non indicata" />
        <Fact label="Indirizzo" value={patient.address} copy wide />
      </dl>
      <p className="record-dates">
        Scheda creata il {formatDateTime(Date.parse(patient.createdAt))}
        {patient.updatedAt && patient.updatedAt !== patient.createdAt && (
          <> · ultima modifica il {formatDateTime(Date.parse(patient.updatedAt))}</>
        )}
      </p>
    </section>
  );
}
