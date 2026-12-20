import { toCommandError } from "../api/client";
import { useState, type FormEvent } from "react";
import { allergyState, joinAllergies, NO_ALLERGIES } from "../allergies";
import { api } from "../api/commands";
import type { Anamnesis, AnamnesisInput } from "../api/types";
import { compareVersions, joinTexts } from "../conflict";
import { formatDateTime } from "../format";
import { ConflictPanel } from "./ConflictPanel";
import { PanelTitle } from "./PanelTitle";
import { confirmDiscardDraft, useUnsavedChanges } from "../unsaved";

const FIELD_MAX = 2000;
const NOTES_MAX = 10_000;

const FIELDS: { key: keyof AnamnesisInput; label: string; hint: string; max: number; rows: number }[] = [
  { key: "allergies", label: "Allergie", hint: "Farmaci, lattice, anestetici… Compaiono in rosso accanto al nome, nella scheda, nei documenti, in agenda e sul telefono.", max: FIELD_MAX, rows: 2 },
  { key: "conditions", label: "Patologie rilevanti", hint: "Diabete, cardiopatie, anticoagulanti, gravidanza…", max: FIELD_MAX, rows: 3 },
  { key: "medications", label: "Terapie / farmaci in corso", hint: "Nome del farmaco e dosaggio, se noti.", max: FIELD_MAX, rows: 3 },
  { key: "clinicalNotes", label: "Note cliniche", hint: "Tutto il resto: protesi, abitudini, preferenze del paziente.", max: NOTES_MAX, rows: 5 },
];

const KEYS = FIELDS.map((f) => f.key);
const labelOf = (k: string) => FIELDS.find((f) => f.key === k)!.label;
const inputOf = (a: Anamnesis): AnamnesisInput => ({
  allergies: a.allergies,
  conditions: a.conditions,
  medications: a.medications,
  clinicalNotes: a.clinicalNotes,
});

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
  /** Versione da cui è partita la bozza: `props.value` può cambiare intanto (dal telefono). */
  const [base, setBase] = useState(props.value);
  /** Dopo un salvataggio rifiutato: campi da scegliere e campi già aggiornati. */
  const [stale, setStale] = useState<{ open: (keyof AnamnesisInput)[]; updated: string[] } | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const a = props.value;
  const empty = FIELDS.every((f) => !a[f.key].trim());
  const dirty = draft !== null && FIELDS.some((f) => draft[f.key] !== base[f.key]);
  useUnsavedChanges(dirty);

  async function cancel() {
    if (!(await confirmDiscardDraft(dirty))) return;
    setDraft(null);
    setStale(null);
  }

  function edit() {
    setError(null);
    setStale(null);
    setBase(a);
    setDraft(inputOf(a));
  }

  /** Cambiata da un altro: si rilegge e si confronta, senza toccare quello che si è scritto. */
  async function compare(mine: AnamnesisInput) {
    const theirs = (await api.getPatient(props.patientId)).anamnesis;
    const m = compareVersions(KEYS, (v: AnamnesisInput, k) => v[k].trim(), inputOf(base), mine, inputOf(theirs));
    const next = { ...mine };
    for (const k of m.updated) next[k] = theirs[k];
    setDraft(next);
    setBase(theirs);
    setStale({ open: m.conflicts, updated: m.updated.map(labelOf) });
    props.onSaved(theirs); // la scheda mostra subito quella salvata (es. un'allergia nuova)
  }

  function choose(key: string, value?: (k: keyof AnamnesisInput) => string) {
    const k = key as keyof AnamnesisInput;
    if (value) setDraft((d) => d && { ...d, [k]: value(k) });
    setError(null);
    setStale((s) => s && { ...s, open: s.open.filter((x) => x !== k) });
  }

  async function save(e: FormEvent) {
    e.preventDefault();
    if (!draft || busy) return;
    if (stale && stale.open.length > 0) {
      setError(`Scegli prima quale versione tenere: ${stale.open.map(labelOf).join(", ")}.`);
      return;
    }
    setBusy(true);
    setError(null);
    try {
      props.onSaved(await api.saveAnamnesis(props.patientId, base.updatedAt, draft));
      setDraft(null);
      setStale(null);
    } catch (raw) {
      let err = toCommandError(raw);
      if (err.code === "STALE_DATA") {
        try {
          return await compare(draft);
        } catch (e2) {
          err = toCommandError(e2);
        }
      }
      setError(err.message);
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="panel anamnesis" aria-labelledby="anamnesis-title">
      <div className="section-head">
        <PanelTitle id="anamnesis-title" icon="health">
          Anamnesi
        </PanelTitle>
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
                readOnly={busy}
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
              {f.key === "allergies" && !draft.allergies.trim() && (
                <button type="button" className="button small" disabled={busy} onClick={() => setDraft({ ...draft, allergies: NO_ALLERGIES })}>
                  {NO_ALLERGIES}
                </button>
              )}
            </div>
          ))}
          {stale && (
            <ConflictPanel
              items={stale.open.map((k) => ({ key: k, label: labelOf(k), mine: draft[k].trim(), theirs: base[k].trim() }))}
              updated={stale.updated}
              onMine={(k) => choose(k)}
              onTheirs={(k) => choose(k, (x) => base[x])}
              onBoth={(k) => choose(k, (x) => (x === "allergies" ? joinAllergies(base[x], draft[x], joinTexts) : joinTexts(base[x], draft[x])))}
            />
          )}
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
              <div key={f.key} className={f.key === "allergies" && allergyState(a.allergies) === "known" ? "an-item an-alert" : "an-item"}>
                <dt>{f.label}</dt>
                <dd className={a[f.key].trim() ? undefined : "unset"}>{a[f.key].trim() || (f.key === "allergies" ? "non indicate" : "nessuna indicazione")}</dd>
              </div>
            ))}
          </dl>
          {a.updatedAt && <p className="record-dates">Aggiornata il {formatDateTime(Date.parse(a.updatedAt))}.</p>}
        </>
      )}
    </section>
  );
}
