import { useRef, useState, type FormEvent } from "react";
import { api } from "../api/commands";
import type { CommandError, Patient, PatientHit } from "../api/types";
import { DateField } from "../components/DateField";
import { FiscalCodeHelper } from "../components/FiscalCodeHelper";
import { formatDate } from "../format";

interface Values {
  lastName: string;
  firstName: string;
  /** ISO; `""` se vuota, `null` se il testo scritto non è una data valida. */
  birthDate: string | null;
  fiscalCode: string;
  phone: string;
  email: string;
  address: string;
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
  });
  const [error, setError] = useState<string | null>(null);
  const [conflict, setConflict] = useState<CfConflict | null>(null);
  const [busy, setBusy] = useState(false);
  const [showDateError, setShowDateError] = useState(false);
  const [cfHelper, setCfHelper] = useState(false);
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
    const contactError = phoneError(values.phone) ?? emailError(values.email);
    if (contactError) return setError(contactError);
    const phone = values.phone.trim() || null;
    const email = values.email.trim() || null;
    const address = values.address.replace(/\s+/g, " ").trim() || null;
    if (address && address.length < 3) return setError("L'indirizzo è troppo corto.");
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
          }),
        );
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
          <div className="cf-input">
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
            <button type="button" className="button" onClick={() => setCfHelper((x) => !x)} aria-expanded={cfHelper}>
              Calcola
            </button>
          </div>
        </div>
        {cfHelper && (
          <div className="wide">
            <FiscalCodeHelper
              lastName={v.lastName}
              firstName={v.firstName}
              birthDate={v.birthDate}
              onUse={(code) => {
                set("fiscalCode")(code);
                setCfHelper(false);
                document.getElementById("pf-cf")?.focus();
              }}
              onClose={() => setCfHelper(false)}
            />
          </div>
        )}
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
          />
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
          />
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
          />
        </div>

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
