import { useCallback, useEffect, useState } from "react";
import { api } from "../api/commands";
import { TRASH_RETENTION_DAYS, type CommandError, type PatientHit, type Trash, type TrashedPatient } from "../api/types";
import { formatBytes, formatDate } from "../format";

const DAY_MS = 24 * 60 * 60 * 1000;

/** "tra 12 giorni" / "domani" / "alla prossima apertura dell'archivio". */
function expiryText(deletedAt: string): string {
  const left = Math.ceil((new Date(deletedAt).getTime() + TRASH_RETENTION_DAYS * DAY_MS - Date.now()) / DAY_MS);
  if (left <= 0) return "alla prossima apertura dell'archivio";
  if (left === 1) return "domani";
  return `tra ${left} giorni`;
}

interface Conflict {
  patient: TrashedPatient;
  existingId: string;
  existing: PatientHit | null;
}

/**
 * Cestino: schede di pazienti e documenti eliminati singolarmente. Ripristinare è immediato
 * (non distrugge nulla); l'eliminazione definitiva la fa l'archivio da solo dopo 30 giorni.
 */
export function TrashScreen({ onOpenPatient }: { onOpenPatient: (id: string) => void }) {
  const [trash, setTrash] = useState<Trash | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<{ text: string; patientId?: string } | null>(null);
  const [conflict, setConflict] = useState<Conflict | null>(null);
  const [busy, setBusy] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      setTrash(await api.listTrash());
      setError(null);
    } catch (e) {
      setError((e as CommandError).message);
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
      const e = raw as CommandError;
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
      setError((e as CommandError).message);
    } finally {
      setBusy(null);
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
        Quello che sposti nel cestino resta qui {TRASH_RETENTION_DAYS} giorni e si può ripristinare. Dopo viene eliminato
        definitivamente, alla prima apertura dell'archivio.
      </p>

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
                    {formatDate(p.deletedAt)}, eliminata definitivamente {expiryText(p.deletedAt)}.
                  </span>
                </div>
                <button type="button" className="button" onClick={() => restorePatient(p)} disabled={busy !== null}>
                  {busy === p.id && <span className="spinner" aria-hidden="true" />}
                  Ripristina
                </button>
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
                    {formatDate(d.deletedAt ?? d.createdAt)}, eliminato definitivamente {expiryText(d.deletedAt ?? d.createdAt)}.
                  </span>
                </div>
                <button type="button" className="button" onClick={() => restoreDocument(d.id, d.originalFilename)} disabled={busy !== null}>
                  {busy === d.id && <span className="spinner" aria-hidden="true" />}
                  Ripristina
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}
    </section>
  );
}
