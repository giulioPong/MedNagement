import { errorMessage } from "../api/client";
import { useState, type FormEvent } from "react";
import { api } from "../api/commands";
import type { Anamnesis, AnamnesisInput } from "../api/types";
import { formatDateTime } from "../format";
import { confirmDiscardDraft, useUnsavedChanges } from "../unsaved";

const FIELD_MAX = 2000;
const NOTES_MAX = 10_000;

const FIELDS: { key: keyof AnamnesisInput; label: string; hint: string; max: number; rows: number }[] = [
  { key: "allergies", label: "Allergie", hint: "Farmaci, lattice, anestetici… Compaiono in rosso in cima alla scheda.", max: FIELD_MAX, rows: 2 },
  { key: "conditions", label: "Patologie rilevanti", hint: "Diabete, cardiopatie, anticoagulanti, gravidanza…", max: FIELD_MAX, rows: 3 },
  { key: "medications", label: "Terapie / farmaci in corso", hint: "Nome del farmaco e dosaggio, se noti.", max: FIELD_MAX, rows: 3 },
  { key: "clinicalNotes", label: "Note cliniche", hint: "Tutto il resto: protesi, abitudini, preferenze del paziente.", max: NOTES_MAX, rows: 5 },
];

function WarningIcon() {
  return (
    <svg viewBox="0 0 24 24" width="24" height="24" aria-hidden="true" focusable="false">
      <path
        d="M12 3.5 2.5 20h19L12 3.5zM12 10v4.5M12 17.2v.3"
        fill="none"
        stroke="currentColor"
        strokeWidth="2.2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

/** Allergie in evidenza nell'intestazione della scheda, visibili da ogni tab. */
export function AllergyBanner({ allergies }: { allergies: string }) {
  if (!allergies.trim()) return null;
  return (
    <div className="allergy-banner" role="note" aria-label="Allergie del paziente">
      <WarningIcon />
      <p>
        <strong>Allergie:</strong> {allergies.trim()}
      </p>
    </div>
  );
}

/**
 * Anamnesi: allergie, patologie, terapie, note cliniche. Si legge e, con "Modifica", si
 * cambia tutta insieme (un solo salvataggio, un solo evento nel registro).
 */
export function AnamnesisPanel(props: {
  patientId: string;
  value: Anamnesis;
  readOnly: boolean;
  onSaved: (a: Anamnesis) => void;
}) {
  const [draft, setDraft] = useState<AnamnesisInput | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const a = props.value;
  const empty = FIELDS.every((f) => !a[f.key].trim());
  const dirty = draft !== null && FIELDS.some((f) => draft[f.key] !== a[f.key]);
  useUnsavedChanges(dirty);

  async function cancel() {
    if (await confirmDiscardDraft(dirty)) setDraft(null);
  }

  function edit() {
    setError(null);
    setDraft({ allergies: a.allergies, conditions: a.conditions, medications: a.medications, clinicalNotes: a.clinicalNotes });
  }

  async function save(e: FormEvent) {
    e.preventDefault();
    if (!draft || busy) return;
    setBusy(true);
    setError(null);
    try {
      props.onSaved(await api.saveAnamnesis(props.patientId, draft));
      setDraft(null);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="anamnesis" aria-labelledby="anamnesis-title">
      <div className="section-head">
        <h2 id="anamnesis-title">Anamnesi</h2>
        {!props.readOnly && !draft && (
          <button type="button" className="button" onClick={edit}>
            {empty ? "Compila l'anamnesi" : "Modifica"}
          </button>
        )}
      </div>

      {draft ? (
        <form className="anamnesis-form" onSubmit={save}>
          {FIELDS.map((f) => (
            <div className="field" key={f.key}>
              <label htmlFor={`an-${f.key}`}>{f.label}</label>
              <textarea
                id={`an-${f.key}`}
                rows={f.rows}
                maxLength={f.max}
                value={draft[f.key]}
                autoFocus={f.key === "allergies"}
                aria-describedby={`an-${f.key}-hint`}
                onChange={(e) => setDraft({ ...draft, [f.key]: e.target.value })}
                onKeyDown={(e) => {
                  if (e.key === "Escape") {
                    e.preventDefault();
                    void cancel();
                  }
                }}
              />
              <p className="hint" id={`an-${f.key}-hint`}>
                {f.hint}
              </p>
            </div>
          ))}
          {error && (
            <p className="callout danger" role="alert">
              {error}
            </p>
          )}
          <div className="row">
            <button type="submit" className="button primary" disabled={busy}>
              {busy && <span className="spinner" aria-hidden="true" />}
              Salva l'anamnesi
            </button>
            <button type="button" className="button quiet" onClick={() => void cancel()} disabled={busy}>
              Annulla
            </button>
          </div>
        </form>
      ) : empty ? (
        <p className="empty">{props.readOnly ? "Anamnesi non compilata." : "Anamnesi non ancora compilata."}</p>
      ) : (
        <>
          <dl className="anamnesis-view">
            {FIELDS.map((f) => (
              <div key={f.key} className={f.key === "allergies" && a.allergies.trim() ? "an-item an-alert" : "an-item"}>
                <dt>{f.label}</dt>
                <dd className={a[f.key].trim() ? undefined : "unset"}>{a[f.key].trim() || "nessuna indicazione"}</dd>
              </div>
            ))}
          </dl>
          {a.updatedAt && <p className="hint">Aggiornata il {formatDateTime(Date.parse(a.updatedAt))}.</p>}
        </>
      )}
    </section>
  );
}
