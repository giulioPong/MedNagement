import { toCommandError } from "../api/client";
import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { api } from "../api/commands";
import type { Patient, PatientHit } from "../api/types";
import { DateField } from "../components/DateField";
import { BirthFields, type BirthPlace, type Sex } from "../components/BirthFields";
import { computeFiscalCode, missingForFiscalCode, PLACE_CODE } from "../fiscalCode";
import { formatDate } from "../format";
import { useUnsavedChanges } from "../unsaved";

interface Values {
  lastName: string;
  firstName: string;
  /** ISO; `""` se vuota, `null` se il testo scritto non è una data valida. */
  birthDate: string | null;
  fiscalCode: string;
  phone: string;
  email: string;
  address: string;
  sex: Sex;
  birthPlace: BirthPlace;
}

/** Codice fiscale calcolato dai dati del modulo, o `null` se ne manca qualcuno. */
function computedCf(v: Values): string | null {
  const input = {
    lastName: v.lastName,
    firstName: v.firstName,
    birthDate: v.birthDate ?? "",
    sex: v.sex || undefined,
    placeCode: v.birthPlace.code,
  };
  return missingForFiscalCode(input).length === 0 ? computeFiscalCode(input as Parameters<typeof computeFiscalCode>[0]) : null;
}

/** Stessi controlli di Rust (`normalize_contacts`), per dirlo subito. */
function phoneError(raw: string): string | null {
  const p = raw.trim();
  if (!p) return null;
  const digits = p.replace(/\D/g, "").length;
  if (!/^\+?[0-9 ()./-]+$/.test(p) || digits < 6 || digits > 15) return "Il numero di cellulare non è valido.";
  return null;
}

function emailError(raw: string): string | null {
  const e = raw.trim();
  if (!e) return null;
  if (!/^[^\s@]+@[^\s@.][^\s@]*\.[^\s@]*[^\s@.]$/.test(e)) return "L'indirizzo email non è valido.";
  return null;
}

type FieldKey = "lastName" | "firstName" | "birthDate" | "birthPlaceCode" | "fiscalCode" | "phone" | "email" | "address";
type FieldErrors = Partial<Record<FieldKey, string>>;

/** Campi nell'ordine in cui compaiono: il primo con un errore riceve il focus. */
const FIELD_IDS: [FieldKey, string][] = [
  ["lastName", "pf-last"],
  ["firstName", "pf-first"],
  ["birthDate", "pf-birth"],
  ["birthPlaceCode", "pf-place-code"],
  ["fiscalCode", "pf-cf"],
  ["phone", "pf-phone"],
  ["email", "pf-email"],
  ["address", "pf-address"],
];

/** Tutti gli errori del modulo insieme, campo per campo (stessi controlli di Rust). */
function validate(v: Values): FieldErrors {
  const e: FieldErrors = {};
  if (!v.lastName.trim()) e.lastName = "Scrivi il cognome.";
  if (!v.firstName.trim()) e.firstName = "Scrivi il nome.";
  if (v.birthDate === "") e.birthDate = "Indica la data di nascita.";
  // data scritta ma non valida: il messaggio preciso lo mostra il campo stesso
  else if (v.birthDate === null) e.birthDate = "La data di nascita non è valida: scrivila come gg/mm/aaaa.";
  const placeCode = v.birthPlace.code.trim().toUpperCase();
  if (placeCode && !PLACE_CODE.test(placeCode)) e.birthPlaceCode = "Una lettera e tre cifre (es. Z112).";
  const cf = v.fiscalCode.replace(/\s+/g, "").toUpperCase();
  if (cf && !/^[A-Z0-9]{16}$/.test(cf)) e.fiscalCode = "Il codice fiscale deve avere 16 lettere e cifre.";
  const phone = phoneError(v.phone);
  if (phone) e.phone = phone;
  const email = emailError(v.email);
  if (email) e.email = email;
  const address = v.address.replace(/\s+/g, " ").trim();
  if (address && address.length < 3) e.address = "L'indirizzo è troppo corto.";
  return e;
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
    phone: props.patient?.phone ?? "",
    email: props.patient?.email ?? "",
    address: props.patient?.address ?? "",
    sex: props.patient?.sex ?? "",
    birthPlace: { name: props.patient?.birthPlace ?? "", code: props.patient?.birthPlaceCode ?? "" },
  });
  const [error, setError] = useState<string | null>(null);
  const [conflict, setConflict] = useState<CfConflict | null>(null);
  const [busy, setBusy] = useState(false);
  // dopo il primo invio gli errori si aggiornano mentre si corregge
  const [submitted, setSubmitted] = useState(false);
  const inFlight = useRef(false);

  // Codice fiscale automatico: si compila (e si aggiorna) da solo finché il campo è vuoto o
  // contiene l'ultimo codice calcolato; uno scritto a mano diverso non si tocca.
  const computed = useMemo(() => computedCf(v), [v]);
  const lastAuto = useRef<string | null>(computedCf(v) === (props.patient?.fiscalCode ?? null) ? computedCf(v) : null);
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
  const cfTyped = v.fiscalCode.replace(/\s+/g, "").toUpperCase();
  const birthStarted = v.sex !== "" || v.birthPlace.code !== "" || v.birthPlace.name.trim() !== "";
  const missing = missingForFiscalCode({
    lastName: v.lastName,
    firstName: v.firstName,
    birthDate: v.birthDate ?? "",
    sex: v.sex || undefined,
    placeCode: v.birthPlace.code,
  });

  // Modificato rispetto all'apertura? Il codice fiscale compilato in automatico non conta:
  // non l'ha scritto l'utente e si ricalcola uguale.
  const [initial] = useState(v);
  const dirty =
    (Object.keys(initial) as (keyof Values)[]).some(
      (k) => k !== "fiscalCode" && k !== "birthPlace" && initial[k] !== v[k],
    ) ||
    initial.birthPlace.name !== v.birthPlace.name ||
    initial.birthPlace.code !== v.birthPlace.code ||
    (cfTyped !== initial.fiscalCode.replace(/\s+/g, "").toUpperCase() && cfTyped !== computed);
  useUnsavedChanges(dirty && !busy);

  const set = (k: keyof Values) => (value: string) => setV((x) => ({ ...x, [k]: value }));
  const errors = submitted ? validate(v) : {};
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
    const found = validate(values);
    if (Object.keys(found).length > 0) {
      const first = FIELD_IDS.find(([k]) => found[k]);
      if (first) document.getElementById(first[1])?.focus();
      return;
    }
    const cf = values.fiscalCode.replace(/\s+/g, "").toUpperCase();
    const birthDate = values.birthDate;
    if (!birthDate) return; // già escluso da validate(): qui solo per il tipo
    const phone = values.phone.trim() || null;
    const email = values.email.trim() || null;
    const address = values.address.replace(/\s+/g, " ").trim() || null;
    const birthPlaceCode = values.birthPlace.code.trim().toUpperCase() || null;
    const birth = { sex: values.sex || null, birthPlace: values.birthPlace.name.replace(/\s+/g, " ").trim() || null, birthPlaceCode };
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
          phone,
          email,
          address,
          ...birth,
        });
        props.onSaved(props.patient!.id);
      } else {
        props.onSaved(
          await api.createPatient({
            firstName: values.firstName.trim(),
            lastName: values.lastName.trim(),
            birthDate,
            fiscalCode,
            phone,
            email,
            address,
            ...birth,
          }),
        );
      }
    } catch (raw) {
      const e = toCommandError(raw);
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
