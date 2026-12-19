import { formatDuration, formatRange, isBusy, overlapsOf, overlapText, STATUS_LABELS } from "../agenda";
import type { Appointment, AppointmentStatus } from "../api/types";
import { formatAge } from "../format";
import { CopyValue } from "./CopyValue";

const STATUSES = Object.keys(STATUS_LABELS) as AppointmentStatus[];
const SHIFTS = [15, 30];

/** Tutto su un appuntamento e cosa farne: accanto al giorno, o nella finestra della settimana. */
export function AppointmentDetails(props: {
  a: Appointment;
  /** Gli altri del giorno, per dire se si sovrappone. */
  list: Appointment[];
  future: boolean;
  busy: boolean;
  onStatus: (s: AppointmentStatus) => void;
  onShift: (min: number) => void;
  onEdit: () => void;
  onDelete: () => void;
  onOpenPatient: (id: string) => void;
}) {
  const { a } = props;
  const clashes = isBusy(a) ? overlapsOf(props.list, a) : [];
  return (
    <div className="appt">
      <p className="appt-time">
        {formatRange(a)} <span className="appt-soft">· {formatDuration(a.durationMin)}</span>
      </p>
      <h2 className="appt-name">{a.name}</h2>
      {a.reason && <p className="appt-reason">{a.reason}</p>}
      {a.allergies && (
        <p className="callout danger">
          <span>
            <strong>Allergie:</strong> {a.allergies}
          </span>
        </p>
      )}
      {clashes.length > 0 && <p className="callout warning">Si sovrappone a {overlapText(clashes)}</p>}
      <p className="appt-soft">
        {a.patientId ? (
          <>
            {a.birthDate && `${formatAge(a.birthDate)} · `}
            {a.phone ? <CopyValue value={a.phone} label="Telefono" /> : "nessun telefono nella scheda"}
            {!a.allergies && " · nessuna allergia indicata"}
          </>
        ) : (
          "Appuntamento senza scheda."
        )}
      </p>
      {a.patientId && (
        <button type="button" className="button primary" onClick={() => props.onOpenPatient(a.patientId!)}>
          Apri scheda
        </button>
      )}

      <div className="appt-group" role="group" aria-label="Stato">
        <span className="appt-label" aria-hidden="true">
          Stato
        </span>
        <div className="appt-options">
          {STATUSES.map((s) => (
            <button
              key={s}
              type="button"
              className={`button small appt-status ${s}`}
              aria-pressed={a.status === s}
              // domani non può essere già completato o assente
              disabled={props.busy || (props.future && (s === "completato" || s === "assente"))}
              onClick={() => a.status !== s && props.onStatus(s)}
            >
              {STATUS_LABELS[s]}
            </button>
          ))}
        </div>
      </div>

      {a.status === "fissato" &&
        [-1, 1].map((sign) => {
          const label = sign < 0 ? "Anticipa di" : "Posticipa di";
          return (
            <div key={sign} className="appt-group" role="group" aria-label={label}>
              <span className="appt-label" aria-hidden="true">
                {label}
              </span>
              <div className="appt-options">
                {SHIFTS.map((m) => {
                  const start = a.startMin + sign * m;
                  return (
                    <button
                      key={m}
                      type="button"
                      className="button small"
                      disabled={props.busy || start < 0 || start + a.durationMin > 24 * 60}
                      onClick={() => props.onShift(sign * m)}
                    >
                      {m} min
                    </button>
                  );
                })}
              </div>
            </div>
          );
        })}

      <div className="appt-foot">
        <button type="button" className="button small" onClick={props.onEdit} disabled={props.busy}>
          Modifica
        </button>
        <button type="button" className="button quiet small danger-text" onClick={props.onDelete} disabled={props.busy}>
          Elimina
        </button>
      </div>
    </div>
  );
}
