import { useRef, useState, type FormEvent } from "react";
import { api } from "../api/commands";
import type { CommandError, Patient, PatientHit } from "../api/types";
import { DateField } from "../components/DateField";
import { formatDate } from "../format";

interface Values {
  lastName: string;
  firstName: string;
  /** ISO; `""` se vuota, `null` se il testo scritto non è una data valida. */
  birthDate: string | null;
  fiscalCode: string;
  notes: string;
}

/** Codice fiscale già usato da un'altra scheda attiva. */
interface CfConflict {
  existingId: string;
  existing: PatientHit | null;
}

/**
 * Nuovo paziente o modifica. Con un codice fiscale già presente su un'altra scheda non si
 * salva un doppione: si può aprire quella scheda o salvare senza codice fiscale (anche i
 * minori hanno un codice proprio: quello di un genitore qui sarebbe un dato sbagliato).
 */
export function PatientForm(props: {
  patient?: Patient;
  onSaved: (id: string) => void;
  onCancel: () => void;
  onOpenExisting: (id: string) => void;
}) {
  const editing = props.patient !== undefined;
  const [v, setV] = useState<Values>({
    lastName: props.patient?.lastName ?? "",
    firstName: props.patient?.firstName ?? "",
    birthDate: props.patient?.birthDate ?? "",
    fiscalCode: props.patient?.fiscalCode ?? "",
    notes: props.patient?.notes ?? "",
  });
  const [error, setError] = useState<string | null>(null);
  const [conflict, setConflict] = useState<CfConflict | null>(null);
  const [busy, setBusy] = useState(false);
  const [showDateError, setShowDateError] = useState(false);
  const inFlight = useRef(false);

  const set = (k: keyof Values) => (value: string) => setV((x) => ({ ...x, [k]: value }));

  async function save(values: Values) {
    if (inFlight.current) return;
    setError(null);
    setConflict(null);
    const cf = values.fiscalCode.replace(/\s+/g, "").toUpperCase();
    if (!values.lastName.trim() || !values.firstName.trim()) return setError("Cognome e nome sono obbligatori.");
    if (values.birthDate === "") return setError("Indica la data di nascita.");
    if (values.birthDate === null) {
      setShowDateError(true);
      return setError("La data di nascita non è valida: scrivila come gg/mm/aaaa.");
    }
    const birthDate = values.birthDate;
    if (cf && !/^[A-Z0-9]{16}$/.test(cf)) return setError("Il codice fiscale deve avere 16 lettere e cifre.");
    inFlight.current = true;
    setBusy(true);
    try {
      const fiscalCode = cf || null;
      if (editing) {
        await api.updatePatient({
          id: props.patient!.id,
          firstName: values.firstName.trim(),
          lastName: values.lastName.trim(),
          birthDate,
          fiscalCode,
          notes: values.notes,
        });
        props.onSaved(props.patient!.id);
      } else {
        props.onSaved(await api.createPatient(values.firstName.trim(), values.lastName.trim(), birthDate, fiscalCode));
      }
    } catch (raw) {
      const e = raw as CommandError;
      if (e.code === "DUPLICATE_FISCAL_CODE" && e.detail) {
        // nome dell'altra scheda dalla ricerca (che indicizza anche il CF): niente VIEW_PATIENT
        const hits = await api.searchPatients(cf, 5).catch(() => [] as PatientHit[]);
        setConflict({ existingId: e.detail, existing: hits.find((h) => h.id === e.detail) ?? null });
      } else {
        setError(e.message);
      }
    } finally {
      inFlight.current = false;
      setBusy(false);
    }
  }

  function submit(e: FormEvent) {
    e.preventDefault();
    void save(v);
  }

  function saveWithoutCf() {
    const next = { ...v, fiscalCode: "" };
    setV(next);
    void save(next);
  }

  return (
    <section className="patient-form">
      <h1>{editing ? `Modifica ${props.patient!.lastName} ${props.patient!.firstName}` : "Nuovo paziente"}</h1>
      <form onSubmit={submit} className="form-grid" noValidate>
        <div className="field">
          <label htmlFor="pf-last">Cognome</label>
          <input id="pf-last" type="text" value={v.lastName} onChange={(e) => set("lastName")(e.target.value)} autoFocus maxLength={100} />
        </div>
        <div className="field">
          <label htmlFor="pf-first">Nome</label>
          <input id="pf-first" type="text" value={v.firstName} onChange={(e) => set("firstName")(e.target.value)} maxLength={100} />
        </div>
        <DateField
          id="pf-birth"
          label="Data di nascita"
          value={props.patient?.birthDate ?? ""}
          onChange={(iso) => setV((x) => ({ ...x, birthDate: iso }))}
          showError={showDateError}
        />
        <div className="field">
          <label htmlFor="pf-cf">
            Codice fiscale <span className="optional">(facoltativo)</span>
          </label>
          <input
            id="pf-cf"
            type="text"
            value={v.fiscalCode}
            onChange={(e) => set("fiscalCode")(e.target.value.toUpperCase())}
            maxLength={20}
            spellCheck={false}
            autoComplete="off"
            className="mono-ish"
          />
        </div>
        {editing && (
          <div className="field wide">
            <label htmlFor="pf-notes">Note</label>
            <textarea id="pf-notes" rows={5} value={v.notes} onChange={(e) => set("notes")(e.target.value)} maxLength={10000} />
          </div>
        )}

        <div className="wide" aria-live="assertive">
          {error && (
            <p className="callout danger" role="alert">
              {error}
            </p>
          )}
          {conflict && (
            <div className="callout warning conflict" role="alert">
              <p>
                Questo codice fiscale è già nella scheda di{" "}
                <strong>
                  {conflict.existing ? `${conflict.existing.lastName} ${conflict.existing.firstName}` : "un altro paziente"}
                </strong>
                {conflict.existing && ` (data di nascita ${formatDate(conflict.existing.birthDate)})`}. Ogni persona ha il proprio
                codice fiscale, anche i bambini.
              </p>
              <div className="row">
                <button type="button" className="button" onClick={() => props.onOpenExisting(conflict.existingId)}>
                  Apri quella scheda
                </button>
                <button type="button" className="button" onClick={saveWithoutCf} disabled={busy}>
                  Salva senza codice fiscale
                </button>
              </div>
            </div>
          )}
        </div>

        <div className="wide row">
          <button type="submit" className="button primary" disabled={busy} aria-busy={busy}>
            {busy && <span className="spinner" aria-hidden="true" />}
            {editing ? "Salva le modifiche" : "Crea la scheda"}
          </button>
          <button type="button" className="button" onClick={props.onCancel} disabled={busy}>
            Annulla
          </button>
        </div>
      </form>
    </section>
  );
}
