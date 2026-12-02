import { errorMessage, toCommandError } from "../api/client";
import { useCallback, useEffect, useState } from "react";
import { api } from "../api/commands";
import type { PatientHit, PurgeResult, Trash, TrashedDocument, TrashedPatient, TrashSettings } from "../api/types";
import { PurgeDialog } from "../components/PurgeDialog";
import { formatBytes, formatDate } from "../format";

/** Cosa sta per essere eliminato definitivamente. */
interface PurgeTarget {
  title: string;
  documents: TrashedDocument[];
  patients: TrashedPatient[];
}

/** Come `MAX_TRASH_ITEMS` in Rust: oltre, prima si svuota. */
const MAX_TRASH_ITEMS = 5000;

function plural(n: number, one: string, many: string) {
  return n === 1 ? `1 ${one}` : `${n} ${many}`;
}

function purgeSummary(r: PurgeResult): string {
  const parts = [];
  if (r.patients > 0) parts.push(plural(r.patients, "scheda", "schede"));
  if (r.documents > 0) parts.push(plural(r.documents, "documento", "documenti"));
  let text = parts.length > 0 ? `Eliminati definitivamente: ${parts.join(" e ")}.` : "Nulla da eliminare.";
  if (r.skipped > 0) text += ` ${plural(r.skipped, "elemento era", "elementi erano")} già stati ripristinati e non sono stati toccati.`;
  if (r.failedFiles > 0) text += ` ${plural(r.failedFiles, "file non si è potuto", "file non si sono potuti")} eliminare: restano nel cestino, riprova più tardi.`;
  return text;
}

interface Conflict {
  patient: TrashedPatient;
  existingId: string;
  existing: PatientHit | null;
}

/**
 * Cestino: schede di pazienti e documenti eliminati singolarmente. Ripristinare è immediato
 * (non distrugge nulla). Nulla si elimina da solo: la documentazione clinica va conservata
 * per anni. L'eliminazione definitiva è a mano, con conferma e password.
 */
export function TrashScreen({ onOpenPatient }: { onOpenPatient: (id: string) => void }) {
  const [trash, setTrash] = useState<Trash | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<{ text: string; patientId?: string } | null>(null);
  const [conflict, setConflict] = useState<Conflict | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [purge, setPurge] = useState<PurgeTarget | null>(null);
  const [purgeBusy, setPurgeBusy] = useState(false);
  const [purgeError, setPurgeError] = useState<string | null>(null);
  const [settings, setSettings] = useState<TrashSettings | null>(null);

  const load = useCallback(async () => {
    try {
      setTrash(await api.listTrash());
      setSettings(await api.getTrashSettings().catch(() => null));
      setError(null);
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  async function restorePatient(p: TrashedPatient, clearFiscalCode = false) {
    setBusy(p.id);
    setMessage(null);
    setError(null);
    try {
      await api.restorePatient(p.id, clearFiscalCode);
      setConflict(null);
      const n = p.documents;
      setMessage({
        text: `Scheda di ${p.lastName} ${p.firstName} ripristinata${n > 0 ? ` con ${n === 1 ? "il suo documento" : `i suoi ${n} documenti`}` : ""}${clearFiscalCode ? ", senza codice fiscale" : ""}.`,
        patientId: p.id,
      });
      await load();
    } catch (raw) {
      const e = toCommandError(raw);
      if (e.code === "DUPLICATE_FISCAL_CODE" && e.detail) {
        // nome dell'altra scheda dalla ricerca per codice fiscale: niente VIEW_PATIENT
        const hits = p.fiscalCode ? await api.searchPatients(p.fiscalCode, 5).catch(() => [] as PatientHit[]) : [];
        setConflict({ patient: p, existingId: e.detail, existing: hits.find((h) => h.id === e.detail) ?? null });
      } else {
        setError(e.message);
      }
    } finally {
      setBusy(null);
    }
  }

  async function restoreDocument(id: string, name: string) {
    setBusy(id);
    setMessage(null);
    setError(null);
    try {
      await api.restoreDocument(id);
      setMessage({ text: `“${name}” ripristinato nella sua scheda.` });
      await load();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(null);
    }
  }

  function askPurge(target: PurgeTarget) {
    // stesso limite del cestino (5.000 elementi): un archivio che lo ha già superato si svuota a parti
    if (target.documents.length + target.patients.length > MAX_TRASH_ITEMS) {
      setMessage(null);
      setError(
        `Il cestino contiene più di ${MAX_TRASH_ITEMS.toLocaleString("it-IT")} elementi: eliminali definitivamente un po' alla volta (per esempio le schede dei pazienti) prima di svuotarlo tutto.`,
      );
      return;
    }
    setPurgeError(null);
    setPurge(target);
  }

  async function confirmPurge(password: string | null) {
    if (!purge) return;
    setPurgeBusy(true);
    setPurgeError(null);
    try {
      const r = await api.purgeTrash(
        password,
        purge.documents.map((d) => d.id),
        purge.patients.map((p) => p.id),
      );
      setPurge(null);
      setMessage({ text: purgeSummary(r) });
      await load();
    } catch (raw) {
      const e = toCommandError(raw);
      if (e.code === "WRONG_PASSWORD" || e.code === "TOO_MANY_ATTEMPTS") {
        setPurgeError(e.message);
      } else {
        setPurge(null);
        setError(e.message);
        await load();
      }
    } finally {
      setPurgeBusy(false);
    }
  }

  if (!trash) {
    return (
      <section className="trash" aria-busy={error === null}>
        <h1>Cestino</h1>
        {error && <p className="callout danger" role="alert">{error}</p>}
      </section>
    );
  }

  const empty = trash.patients.length === 0 && trash.documents.length === 0;
  return (
    <section className="trash">
      <h1>Cestino</h1>
      <p className="lead">
        {settings?.retentionDays
          ? `Quello che sposti nel cestino si può ripristinare in qualsiasi momento, ma dopo ${settings.retentionDays === 365 ? "1 anno" : `${settings.retentionDays} giorni`} viene eliminato da solo (Impostazioni → Cestino).`
          : "Quello che sposti nel cestino resta qui finché non decidi tu, e si può ripristinare in qualsiasi momento. Nulla viene eliminato da solo: la documentazione clinica va conservata per anni."}
      </p>
      {!empty && (
        <p>
          <button
            type="button"
            className="button quiet danger-text"
            onClick={() =>
              askPurge({ title: "Svuotare il cestino?", documents: trash.documents, patients: trash.patients })
            }
            disabled={busy !== null}
          >
            Svuota il cestino…
          </button>
        </p>
      )}

      <div aria-live="polite">
        {error && (
          <p className="callout danger" role="alert">
            {error}
          </p>
        )}
        {message && (
          <div className="callout info">
            <span>{message.text}</span>
            <span className="row">
              {message.patientId && (
                <button type="button" className="button small" onClick={() => onOpenPatient(message.patientId!)}>
                  Apri la scheda
                </button>
              )}
              <button type="button" className="button quiet small" onClick={() => setMessage(null)}>
                Chiudi
              </button>
            </span>
          </div>
        )}
        {conflict && (
          <div className="callout warning conflict" role="alert">
            <p>
              Il codice fiscale di {conflict.patient.lastName} {conflict.patient.firstName} ora è nella scheda attiva di{" "}
              <strong>
                {conflict.existing ? `${conflict.existing.lastName} ${conflict.existing.firstName}` : "un altro paziente"}
              </strong>
              {conflict.existing && ` (data di nascita ${formatDate(conflict.existing.birthDate)})`}. Se è la stessa
              persona conviene usare quella scheda; altrimenti puoi ripristinare questa senza codice fiscale.
            </p>
            <div className="row">
              <button type="button" className="button" onClick={() => onOpenPatient(conflict.existingId)}>
                Apri la scheda attiva
              </button>
              <button type="button" className="button" onClick={() => restorePatient(conflict.patient, true)} disabled={busy !== null}>
                Ripristina senza codice fiscale
              </button>
              <button type="button" className="button quiet" onClick={() => setConflict(null)}>
                Annulla
              </button>
            </div>
          </div>
        )}
      </div>

      {empty && <p className="empty">Il cestino è vuoto.</p>}

      {trash.patients.length > 0 && (
        <section aria-labelledby="trash-patients">
          <h2 id="trash-patients">Schede di pazienti</h2>
          <ul className="trash-list">
            {trash.patients.map((p) => (
              <li key={p.id} className="trash-item">
                <div>
                  <span className="trash-name">
                    {p.lastName} {p.firstName}
                  </span>
                  <span className="trash-meta">
                    Nascita {formatDate(p.birthDate)}
                    {p.documents > 0 && `, ${p.documents === 1 ? "1 documento" : `${p.documents} documenti`}`}. Nel cestino dal{" "}
                    {formatDate(p.deletedAt)}.
                  </span>
                </div>
                <span className="row">
                  <button type="button" className="button" onClick={() => restorePatient(p)} disabled={busy !== null}>
                    {busy === p.id && <span className="spinner" aria-hidden="true" />}
                    Ripristina
                  </button>
                  <button
                    type="button"
                    className="button quiet danger-text"
                    onClick={() => askPurge({ title: "Eliminare definitivamente la scheda?", documents: [], patients: [p] })}
                    disabled={busy !== null}
                    aria-label={`Elimina definitivamente la scheda di ${p.lastName} ${p.firstName}`}
                  >
                    Elimina definitivamente…
                  </button>
                </span>
              </li>
            ))}
          </ul>
        </section>
      )}

      {trash.documents.length > 0 && (
        <section aria-labelledby="trash-docs">
          <h2 id="trash-docs">Documenti</h2>
          <ul className="trash-list">
            {trash.documents.map((d) => (
              <li key={d.id} className="trash-item">
                <div>
                  <span className="trash-name">{d.originalFilename}</span>
                  <span className="trash-meta">
                    Di {d.patientLastName} {d.patientFirstName}, {d.categoryTag}, {formatBytes(d.sizeBytes)}. Nel cestino dal{" "}
                    {formatDate(d.deletedAt ?? d.createdAt)}.
                  </span>
                </div>
                <span className="row">
                  <button type="button" className="button" onClick={() => restoreDocument(d.id, d.originalFilename)} disabled={busy !== null}>
                    {busy === d.id && <span className="spinner" aria-hidden="true" />}
                    Ripristina
                  </button>
                  <button
                    type="button"
                    className="button quiet danger-text"
                    onClick={() => askPurge({ title: "Eliminare definitivamente il documento?", documents: [d], patients: [] })}
                    disabled={busy !== null}
                    aria-label={`Elimina definitivamente ${d.originalFilename}`}
                  >
                    Elimina definitivamente…
                  </button>
                </span>
              </li>
            ))}
          </ul>
        </section>
      )}

      {purge && (
        <PurgeDialog
          title={purge.title}
          busy={purgeBusy}
          error={purgeError}
          onConfirm={confirmPurge}
          requirePassword={settings?.requirePassword ?? true}
          onCancel={() => setPurge(null)}
        >
          <PurgeList target={purge} />
        </PurgeDialog>
      )}
    </section>
  );
}

function PurgeList({ target }: { target: PurgeTarget }) {
  const docsWithPatients = target.patients.reduce((n, p) => n + p.documents, 0);
  const total = target.documents.length + target.patients.length;
  return (
    <>
      <p>
        {target.patients.length > 0 && (
          <>
            {plural(target.patients.length, "scheda", "schede")}
            {docsWithPatients > 0 && ` con ${plural(docsWithPatients, "documento", "documenti")}`}
            {target.documents.length > 0 && " e "}
          </>
        )}
        {target.documents.length > 0 && plural(target.documents.length, "documento", "documenti")}.
      </p>
      {total <= 8 && (
        <ul className="purge-list">
          {target.patients.map((p) => (
            <li key={p.id}>
              Scheda di {p.lastName} {p.firstName}, nascita {formatDate(p.birthDate)}
            </li>
          ))}
          {target.documents.map((d) => (
            <li key={d.id}>
              {d.originalFilename} ({d.patientLastName} {d.patientFirstName})
            </li>
          ))}
        </ul>
      )}
    </>
  );
}
