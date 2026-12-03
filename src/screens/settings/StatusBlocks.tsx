import { errorMessage } from "../../api/client";
import { useEffect, useState } from "react";
import { api } from "../../api/commands";
import type { AuditStatus, BackupStatus } from "../../api/types";
import { formatDateTime, formatRelative } from "../../format";
import { BackupSetup } from "./BackupSetup";
import { ErrorCallout } from "../../components/ErrorCallout";

/** Oltre questo tempo senza un backup notturno riuscito si mostra l'allarme. */
export const BACKUP_MAX_AGE_MS = 48 * 60 * 60 * 1000;

export type BackupVerdict = "ok" | "warning" | "failed" | "stale" | "never";

/** Dal più grave: fallito, troppo vecchio, riuscito ma da controllare, riuscito. */
export function backupVerdict(s: BackupStatus, now = Date.now()): BackupVerdict {
  if (!s.lastBackup) return "never";
  if (!s.lastBackup.ok) return "failed";
  if (now - s.lastBackup.atMs > BACKUP_MAX_AGE_MS) return "stale";
  return s.lastBackup.warning ? "warning" : "ok";
}

/** Stato del backup notturno e dello snapshot dell'app: la cosa più importante da controllare. */
export function BackupStatusBlock() {
  const [status, setStatus] = useState<BackupStatus | null>(null);
  const [error, setError] = useState<string | null>(null);

  const reload = () => api.backupStatus().then(setStatus, (e: unknown) => setError(errorMessage(e)));
  const retry = () => {
    setError(null);
    void reload();
  };
  useEffect(() => {
    void reload();
  }, []);

  let body = null;
  if (status) {
    const v = backupVerdict(status);
    const last = status.lastBackup;
    body = (
      <>
        {v === "ok" && last && (
          <p className="status-badge ok">
            <span aria-hidden="true">✓</span> Ultimo backup notturno riuscito: {formatDateTime(last.atMs)} (
            {formatRelative(last.atMs)}).
          </p>
        )}
        {v === "warning" && last && (
          <div className="callout warning" role="alert">
            <div>
              <strong>Backup notturno eseguito, ma c'è qualcosa da controllare</strong> ({formatDateTime(last.atMs)}).
              <p className="detail">{last.message}</p>
              Alcuni documenti dell'archivio risultano cambiati, cosa che non dovrebbe mai succedere: può essere un disco
              che si sta guastando o un programma che ha alterato i file. Le versioni precedenti sono al sicuro nel backup,
              nella cartella <code>sostituiti</code>. Chiedi assistenza prima di eliminare qualunque cosa.
            </div>
          </div>
        )}
        {v === "failed" && last && (
          <div className="callout danger" role="alert">
            <div>
              <strong>L'ultimo backup notturno non è riuscito</strong> ({formatDateTime(last.atMs)}).
              <p className="detail">{last.message}</p>
              Controlla che il disco del backup sia collegato. Se il problema resta, chiedi assistenza: senza backup un
              guasto al computer fa perdere l'archivio.
            </div>
          </div>
        )}
        {v === "stale" && last && (
          <div className="callout danger" role="alert">
            <div>
              <strong>Nessun backup notturno da più di 2 giorni.</strong> L'ultimo riuscito è del{" "}
              {formatDateTime(last.atMs)}. Controlla che il computer resti acceso la notte e che il disco del backup sia
              collegato.
            </div>
          </div>
        )}
        {v === "never" && <p className="hint">Nessun backup ancora eseguito su questo computer.</p>}
        <p className="hint">
          {status.lastSnapshotMs
            ? `Copia interna dell'archivio aggiornata ${formatRelative(status.lastSnapshotMs)} (si aggiorna a ogni blocco e ogni 30 minuti): è quella che il backup notturno porta sul disco esterno.`
            : "La copia interna dell'archivio non c'è ancora: si crea al primo blocco."}
        </p>
      </>
    );
  }

  return (
    <section className="settings-block" aria-labelledby="backup-title">
      <h2 id="backup-title">Backup</h2>
      {error && <ErrorCallout message={error} onRetry={!status ? retry : undefined} />}
      {body}
      <BackupSetup onBackupDone={() => void reload()} />
    </section>
  );
}

/** Esito della verifica della catena del registro (fatta a ogni sblocco) e verifica immediata. */
export function AuditStatusBlock() {
  const [status, setStatus] = useState<AuditStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // `null` è una risposta valida (nessuna verifica ancora): serve sapere se è arrivata
  const [loaded, setLoaded] = useState(false);
  const load = () =>
    api.auditStatus().then(
      (s) => {
        setStatus(s);
        setLoaded(true);
      },
      (e: unknown) => setError(errorMessage(e)),
    );
  const retry = () => {
    setError(null);
    void load();
  };
  useEffect(() => {
    void load();
  }, []);

  async function verify() {
    setBusy(true);
    setError(null);
    try {
      setStatus(await api.verifyAuditNow());
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="audit-status" aria-live="polite">
      {status &&
        (status.ok ? (
          <div className="audit-ok">
            <p className="status-badge ok">
              <span aria-hidden="true">✓</span> Registro integro
              {status.events !== null && `, ${status.events.toLocaleString("it-IT")} operazioni`} (
              {formatDateTime(status.checkedAtMs)}).
            </p>
            <p className="hint">
              {status.full
                ? "Controllate tutte le operazioni."
                : "All'apertura si controllano le operazioni nuove; il controllo completo si ripete ogni settimana."}
              {status.fullCheckAtMs !== null && ` Ultimo controllo completo: ${formatDateTime(status.fullCheckAtMs)}.`}
            </p>
          </div>
        ) : (
          <p className="callout danger" role="alert">
            Registro non integro: {status.message ?? "verifica non riuscita"} (verifica del{" "}
            {formatDateTime(status.checkedAtMs)}).
          </p>
        ))}
      {error && <ErrorCallout message={error} onRetry={!loaded ? retry : undefined} />}
      <button type="button" className="button" onClick={verify} disabled={busy}>
        {busy && <span className="spinner" aria-hidden="true" />}
        Verifica ora
      </button>
    </div>
  );
}
