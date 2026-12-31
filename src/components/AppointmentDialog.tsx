import { type FormEvent, useEffect, useRef, useState } from "react";
import { DEFAULT_DURATION, formatDuration, MAX_DURATION, MIN_DURATION, overlapsOf, overlapText } from "../agenda";
import { errorMessage } from "../api/client";
import { api } from "../api/commands";
import type { Appointment, AppointmentInput } from "../api/types";
import { confirmDiscardDraft, useUnsavedChanges } from "../unsaved";
import { DateField } from "./DateField";
import { PatientPicker } from "./PatientPicker";
import { TimeField } from "./TimeField";
import { patientIdentity } from "../format";

const DURATIONS = [15, 30, 45, 60, 90, 120, 180];

/** Minuti scritti a mano; `null` se non è una durata accettata. */
function parseDuration(text: string): number | null {
  const n = /^\d{1,3}$/.test(text.trim()) ? Number(text) : 0;
  return n >= MIN_DURATION && n <= MAX_DURATION ? n : null;
}

/** Da dove parte il modulo: un appuntamento esistente (`id`), uno spazio libero o una scheda. */
export interface AppointmentDraft {
  id?: string;
  patient: { id: string; name: string } | null;
  label: string;
  day: string;
  startMin: number;
  durationMin: number;
  reason: string;
}

export function newDraft(day: string, startMin: number, over: Partial<AppointmentDraft> = {}): AppointmentDraft {
  return { patient: null, label: "", day, startMin, durationMin: DEFAULT_DURATION, reason: "", ...over };
}

/**
 * Nuovo appuntamento o modifica. Chi: un paziente con scheda, oppure un testo libero ("Mario,
 * tel…", "Fornitore"). Se si sovrappone a un altro lo dice, ma si salva lo stesso.
 */
export function AppointmentDialog(props: { initial: AppointmentDraft; onSaved: (a: Appointment) => void; onClose: () => void }) {
  const { initial } = props;
  const ref = useRef<HTMLDialogElement>(null);
  const [withRecord, setWithRecord] = useState(initial.label === "");
  const [patient, setPatient] = useState(initial.patient);
  const [label, setLabel] = useState(initial.label);
  const [day, setDay] = useState<string | null>(initial.day);
  const [startMin, setStart] = useState<number | null>(initial.startMin);
  const [durationMin, setDuration] = useState<number | null>(initial.durationMin);
  const [custom, setCustom] = useState(!DURATIONS.includes(initial.durationMin));
  const [customText, setCustomText] = useState(String(initial.durationMin));
  const [reason, setReason] = useState(initial.reason);
  const [others, setOthers] = useState<Appointment[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const dirty =
    patient?.id !== initial.patient?.id || label !== initial.label || day !== initial.day || startMin !== initial.startMin ||
    durationMin !== initial.durationMin || reason !== initial.reason;
  useUnsavedChanges(dirty && !busy);

  useEffect(() => {
    const d = ref.current;
    if (d && !d.open) d.showModal();
    // si scrive subito chi (o, se c'è già, la data): `showModal` partirebbe dalla prima scelta
    d?.querySelector<HTMLInputElement>('input[type="text"]')?.focus();
    return () => d?.close();
  }, []);

  // gli altri appuntamenti del giorno scelto, per dire se si sovrappone
  useEffect(() => {
    setOthers([]);
    if (!day) return;
    let current = true;
    api.listAppointments(day).then(
      (l) => current && setOthers(l),
      () => {}, // è solo un avviso: il salvataggio dirà cosa non va
    );
    return () => {
      current = false;
    };
  }, [day]);

  const clashes = startMin === null || durationMin === null ? [] : overlapsOf(others, { id: initial.id, startMin, durationMin });

  async function close() {
    if (!busy && (await confirmDiscardDraft(dirty))) props.onClose();
  }

  async function submit(e: FormEvent) {
    e.preventDefault();
    if (busy) return;
    if (withRecord && !patient) return setError("Scegli il paziente, oppure passa a “Senza scheda”.");
    if (!withRecord && !label.trim()) return setError("Scrivi un nome o di cosa si tratta.");
    if (!day) return setError("Controlla la data: scrivila come gg/mm/aaaa.");
    if (startMin === null) return setError("Controlla l'ora: scrivila come 09:30.");
    if (durationMin === null) return setError(`Controlla la durata: scrivi i minuti, da ${MIN_DURATION} a ${MAX_DURATION}.`);
    const input: AppointmentInput = {
      patientId: withRecord ? patient!.id : null, label: withRecord ? "" : label, day, startMin, durationMin, reason,
    };
    setBusy(true);
    setError(null);
    try {
      props.onSaved(initial.id ? await api.updateAppointment(initial.id, input) : await api.addAppointment(input));
    } catch (err) {
      setError(errorMessage(err));
      setBusy(false);
    }
  }

  return (
    <dialog
      ref={ref}
      className="dialog appointment-dialog"
      aria-labelledby="appointment-title"
      onCancel={(e) => {
        e.preventDefault();
        void close();
      }}
    >
      <h2 id="appointment-title">{initial.id ? "Modifica appuntamento" : "Nuovo appuntamento"}</h2>
      <form className="stack" onSubmit={submit} noValidate>
        <fieldset className="choice-group">
          <legend className="visually-hidden">Per chi</legend>
          <div className="choices">
            {([true, false] as const).map((v) => (
              <label key={String(v)} className={`choice${withRecord === v ? " selected" : ""}`}>
                <input type="radio" name="appointment-who" checked={withRecord === v} onChange={() => setWithRecord(v)} />
                {v ? "Paziente con scheda" : "Senza scheda"}
              </label>
            ))}
          </div>
        </fieldset>
        {withRecord ? (
          <PatientPicker
            id="appointment-patient"
            chosen={patient?.name ?? null}
            onChoose={(p) => setPatient(p && { id: p.id, name: patientIdentity(p) })}
          />
        ) : (
          <div className="field">
            <label htmlFor="appointment-label">Nome o impegno</label>
            <input
              id="appointment-label"
              type="text"
              value={label}
              maxLength={200}
              placeholder="Mario, tel. 333… · Fornitore"
              autoComplete="off"
              autoFocus
              onChange={(e) => setLabel(e.target.value)}
            />
          </div>
        )}
        <div className="appointment-when">
          <DateField id="appointment-day" label="Data" value={initial.day} allowFuture onChange={(iso) => setDay(iso || null)} />
          <TimeField id="appointment-time" label="Ora" value={initial.startMin} onChange={setStart} />
          <div className="field">
            <label htmlFor="appointment-duration">Durata</label>
            <select
              id="appointment-duration"
              value={custom ? "custom" : (durationMin ?? "")}
              onChange={(e) => {
                const own = e.target.value === "custom";
                setCustom(own);
                if (!own) setDuration(Number(e.target.value));
                else setCustomText(String(durationMin ?? ""));
              }}
            >
              {DURATIONS.map((m) => (
                <option key={m} value={m}>
                  {formatDuration(m)}
                </option>
              ))}
              <option value="custom">Personalizzata…</option>
            </select>
            {custom && (
              <div className="duration-custom">
                <input
                  type="text"
                  inputMode="numeric"
                  autoComplete="off"
                  maxLength={3}
                  autoFocus
                  aria-label="Durata in minuti"
                  aria-invalid={durationMin === null || undefined}
                  value={customText}
                  onFocus={(e) => e.target.select()}
                  onChange={(e) => {
                    setCustomText(e.target.value);
                    setDuration(parseDuration(e.target.value));
                  }}
                />
                <span>minuti</span>
              </div>
            )}
          </div>
        </div>
        <div className="field">
          <label htmlFor="appointment-reason">
            Motivo <span className="optional">(facoltativo)</span>
          </label>
          <input
            id="appointment-reason"
            type="text"
            autoComplete="off"
            value={reason}
            maxLength={200}
            placeholder="Igiene, controllo, urgenza…"
            onChange={(e) => setReason(e.target.value)}
          />
        </div>
        <div aria-live="polite">
          {clashes.length > 0 && <p className="callout warning">Si sovrappone a: {overlapText(clashes)}. Puoi salvarlo lo stesso.</p>}
        </div>
        {error && (
          <p className="callout danger" role="alert">
            {error}
          </p>
        )}
        <div className="dialog-actions">
          <button type="button" className="button" onClick={() => void close()} disabled={busy}>
            Annulla
          </button>
          <button type="submit" className="button primary" disabled={busy}>
            {busy && <span className="spinner" aria-hidden="true" />}
            {initial.id ? "Salva" : "Fissa appuntamento"}
          </button>
        </div>
      </form>
    </dialog>
  );
}
