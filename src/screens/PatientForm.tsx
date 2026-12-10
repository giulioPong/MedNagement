import { toCommandError } from "../api/client";
import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { api } from "../api/commands";
import type { Patient, PatientHit } from "../api/types";
import { DateField } from "../components/DateField";
import { BirthFields } from "../components/BirthFields";
import { missingForFiscalCode } from "../fiscalCode";
import { ageFrom, formatDate } from "../format";
import type { GuardianRole } from "../api/types";
import { computedFiscalCode, FIELD_IDS, guardianValues, hasGuardian, fiscalCodeInput, isPatientDirty, normalizeFiscalCode, toPatientInput, validatePatient } from "../patientValidation";
import type { FieldKey, PatientValues as Values } from "../patientValidation";
import { useUnsavedChanges } from "../unsaved";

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
    phone: props.patient?.phone ?? "",
    email: props.patient?.email ?? "",
    address: props.patient?.address ?? "",
    sex: props.patient?.sex ?? "",
    birthPlace: { name: props.patient?.birthPlace ?? "", code: props.patient?.birthPlaceCode ?? "" },
    guardian: guardianValues(props.patient?.guardian),
  });
  // genitore o tutore: sempre per i minori, per gli altri a richiesta (amministratore di sostegno)
  const [guardianOpen, setGuardianOpen] = useState(() => hasGuardian(guardianValues(props.patient?.guardian)));
  const [error, setError] = useState<string | null>(null);
  const [conflict, setConflict] = useState<CfConflict | null>(null);
  const [busy, setBusy] = useState(false);
  // dopo il primo invio gli errori si aggiornano mentre si corregge
  const [submitted, setSubmitted] = useState(false);
  const inFlight = useRef(false);

  // Codice fiscale automatico: si compila (e si aggiorna) da solo finché il campo è vuoto o
  // contiene l'ultimo codice calcolato; uno scritto a mano diverso non si tocca.
  const computed = useMemo(() => computedFiscalCode(v), [v]);
  const lastAuto = useRef<string | null>(computedFiscalCode(v) === (props.patient?.fiscalCode ?? null) ? computedFiscalCode(v) : null);
  useEffect(() => {
    if (!computed) return;
    const current = v.fiscalCode.trim();
    if (current === "" || current === lastAuto.current) {
      lastAuto.current = computed;
      if (current !== computed) setV((x) => ({ ...x, fiscalCode: computed }));
    }
    // solo quando cambia il calcolo: svuotare il campo a mano non lo riempie di nuovo
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [computed]);
  const cfTyped = normalizeFiscalCode(v.fiscalCode);
  const birthStarted = v.sex !== "" || v.birthPlace.code !== "" || v.birthPlace.name.trim() !== "";
  const missing = missingForFiscalCode(fiscalCodeInput(v));

  const [initial] = useState(v);
  const dirty = isPatientDirty(initial, v, computed);
  useUnsavedChanges(dirty && !busy);

  const set = (k: Exclude<keyof Values, "guardian">) => (value: string) => setV((x) => ({ ...x, [k]: value }));
  const setG = (k: "name" | "fiscalCode" | "phone" | "email") => (value: string) => setV((x) => ({ ...x, guardian: { ...x.guardian, [k]: value } }));
  const age = v.birthDate ? ageFrom(v.birthDate) : null;
  const minor = age !== null && age < 18;
  const showGuardian = minor || guardianOpen || hasGuardian(v.guardian);
  const errors = submitted ? validatePatient(v) : {};
  const errorCount = Object.keys(errors).length;
  /** Attributi di un campo con il suo errore; `hint` = id di un testo d'aiuto già presente. */
  const invalid = (k: FieldKey, id: string, hint?: string) => ({
    "aria-invalid": errors[k] ? true : undefined,
    "aria-describedby": [hint, errors[k] ? `${id}-error` : null].filter(Boolean).join(" ") || undefined,
  });
  const fieldError = (k: FieldKey, id: string) =>
    errors[k] ? (
      <p className="field-error" id={`${id}-error`}>
        {errors[k]}
      </p>
    ) : null;

  async function save(values: Values) {
    if (inFlight.current) return;
    setError(null);
    setConflict(null);
    setSubmitted(true);
    const found = validatePatient(values);
    if (Object.keys(found).length > 0) {
      const first = FIELD_IDS.find(([k]) => found[k]);
      if (first) document.getElementById(first[1])?.focus();
      return;
    }
    const input = toPatientInput(values);
    if (!input) return; // già escluso da validatePatient(): qui solo per il tipo
    inFlight.current = true;
    setBusy(true);
    try {
      if (editing) {
        await api.updatePatient({ id: props.patient!.id, ...input });
        props.onSaved(props.patient!.id);
      } else {
        props.onSaved(await api.createPatient(input));
      }
    } catch (raw) {
      const e = toCommandError(raw);
      if (e.code === "DUPLICATE_FISCAL_CODE" && e.detail) {
        // nome dell'altra scheda dalla ricerca (che indicizza anche il CF): niente VIEW_PATIENT
        const hits = await api.searchPatients(input.fiscalCode ?? "", 5).catch(() => [] as PatientHit[]);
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
          <input id="pf-last" type="text" value={v.lastName} onChange={(e) => set("lastName")(e.target.value)} autoFocus maxLength={100} {...invalid("lastName", "pf-last")} />
          {fieldError("lastName", "pf-last")}
        </div>
        <div className="field">
          <label htmlFor="pf-first">Nome</label>
          <input id="pf-first" type="text" value={v.firstName} onChange={(e) => set("firstName")(e.target.value)} maxLength={100} {...invalid("firstName", "pf-first")} />
          {fieldError("firstName", "pf-first")}
        </div>
        <DateField
          id="pf-birth"
          label="Data di nascita"
          value={props.patient?.birthDate ?? ""}
          onChange={(iso) => setV((x) => ({ ...x, birthDate: iso }))}
          showError={submitted}
          error={v.birthDate === "" ? errors.birthDate : null}
        />
        <BirthFields
          sex={v.sex}
          onSex={(sex) => setV((x) => ({ ...x, sex }))}
          place={v.birthPlace}
          onPlace={(birthPlace) => setV((x) => ({ ...x, birthPlace }))}
          codeError={errors.birthPlaceCode}
        />
        <div className="field wide cf-field">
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
            {...invalid("fiscalCode", "pf-cf", "pf-cf-hint")}
          />
          {fieldError("fiscalCode", "pf-cf")}
          <div id="pf-cf-hint" className="hint">
            {computed && cfTyped === computed && "Calcolato da nome, data, sesso e luogo di nascita: controllalo sulla tessera sanitaria."}
            {computed && cfTyped !== computed && (
              <>
                {cfTyped ? "Diverso da quello calcolato" : "Calcolato"}: <span className="mono-ish">{computed}</span>.{" "}
                {cfTyped && "Vale quello della tessera sanitaria (in rari casi l'Agenzia delle Entrate assegna un codice diverso). "}
                <button type="button" className="button quiet small" onClick={() => set("fiscalCode")(computed)}>
                  Usa quello calcolato
                </button>
              </>
            )}
            {!computed && birthStarted && (
              <>
                Per calcolarlo mancano: <strong>{missing.join(", ")}</strong>.
              </>
            )}
            {!computed && !birthStarted && "Si compila da solo indicando sesso e luogo di nascita, oppure scrivilo dalla tessera sanitaria."}
          </div>
        </div>
        <div className="field">
          <label htmlFor="pf-phone">
            Cellulare <span className="optional">(facoltativo)</span>
          </label>
          <input
            id="pf-phone"
            type="tel"
            inputMode="tel"
            value={v.phone}
            onChange={(e) => set("phone")(e.target.value)}
            maxLength={30}
            autoComplete="off"
            placeholder="333 123 4567"
            {...invalid("phone", "pf-phone")}
          />
          {fieldError("phone", "pf-phone")}
        </div>
        <div className="field">
          <label htmlFor="pf-email">
            Email <span className="optional">(facoltativa)</span>
          </label>
          <input
            id="pf-email"
            type="email"
            value={v.email}
            onChange={(e) => set("email")(e.target.value)}
            maxLength={254}
            autoComplete="off"
            spellCheck={false}
            placeholder="nome@esempio.it"
            {...invalid("email", "pf-email")}
          />
          {fieldError("email", "pf-email")}
        </div>
        <div className="field wide">
          <label htmlFor="pf-address">
            Indirizzo <span className="optional">(facoltativo)</span>
          </label>
          <input
            id="pf-address"
            type="text"
            value={v.address}
            onChange={(e) => set("address")(e.target.value)}
            maxLength={300}
            autoComplete="off"
            placeholder="Via Roma 12, 00100 Roma"
            {...invalid("address", "pf-address")}
          />
          {fieldError("address", "pf-address")}
        </div>

        {showGuardian ? (
          <fieldset className="wide guardian-fields">
            <legend>
              {minor ? "Genitore o tutore legale" : "Genitore, tutore o amministratore di sostegno"}{" "}
              <span className="optional">(facoltativo)</span>
            </legend>
            {minor && <p className="hint">Paziente minorenne: chi ne ha la responsabilità firma consenso e informativa.</p>}
            <div className="chips" role="radiogroup" aria-label="Ruolo">
              {(
                [
                  ["genitore", "Genitore"],
                  ["tutore", "Tutore legale"],
                  ["amministratore", "Amministratore di sostegno"],
                ] as [GuardianRole, string][]
              ).map(([role, label]) => (
                <label key={role} className={v.guardian.role === role ? "chip on" : "chip"}>
                  <input
                    type="radio"
                    name="pf-g-role"
                    checked={v.guardian.role === role}
                    onChange={() => setV((x) => ({ ...x, guardian: { ...x.guardian, role } }))}
                  />
                  {label}
                </label>
              ))}
            </div>
            <div className="guardian-grid">
              <div className="field">
                <label htmlFor="pf-g-name">Cognome e nome</label>
                <input id="pf-g-name" type="text" value={v.guardian.name} onChange={(e) => setG("name")(e.target.value)} maxLength={200} autoComplete="off" {...invalid("guardianName", "pf-g-name")} />
                {fieldError("guardianName", "pf-g-name")}
              </div>
              <div className="field">
                <label htmlFor="pf-g-cf">Codice fiscale</label>
                <input
                  id="pf-g-cf"
                  type="text"
                  className="mono-ish"
                  value={v.guardian.fiscalCode}
                  onChange={(e) => setG("fiscalCode")(e.target.value.toUpperCase())}
                  maxLength={20}
                  spellCheck={false}
                  autoComplete="off"
                  {...invalid("guardianFiscalCode", "pf-g-cf")}
                />
                {fieldError("guardianFiscalCode", "pf-g-cf")}
              </div>
              <div className="field">
                <label htmlFor="pf-g-phone">Cellulare</label>
                <input id="pf-g-phone" type="tel" inputMode="tel" value={v.guardian.phone} onChange={(e) => setG("phone")(e.target.value)} maxLength={30} autoComplete="off" placeholder="333 123 4567" {...invalid("guardianPhone", "pf-g-phone")} />
                {fieldError("guardianPhone", "pf-g-phone")}
              </div>
              <div className="field">
                <label htmlFor="pf-g-email">Email</label>
                <input id="pf-g-email" type="email" value={v.guardian.email} onChange={(e) => setG("email")(e.target.value)} maxLength={254} autoComplete="off" spellCheck={false} placeholder="nome@esempio.it" {...invalid("guardianEmail", "pf-g-email")} />
                {fieldError("guardianEmail", "pf-g-email")}
              </div>
            </div>
            {hasGuardian(v.guardian) && (
              <button
                type="button"
                className="button quiet small danger-text"
                onClick={() => {
                  setV((x) => ({ ...x, guardian: guardianValues(null) }));
                  setGuardianOpen(false);
                }}
              >
                Togli il referente
              </button>
            )}
          </fieldset>
        ) : (
          <div className="wide">
            <button type="button" className="button quiet" onClick={() => setGuardianOpen(true)}>
              + Aggiungi genitore, tutore o amministratore di sostegno
            </button>
          </div>
        )}

        <div className="wide" aria-live="assertive">
          {errorCount > 0 && (
            <p className="callout danger" role="alert">
              {errorCount === 1 ? "Controlla il campo segnalato." : `Controlla i ${errorCount} campi segnalati.`}
            </p>
          )}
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
