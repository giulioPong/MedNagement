import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import { api } from "../../api/commands";
import { errorMessage, toCommandError } from "../../api/client";
import type { KeyRotationEstimate, KeyRotationStatus } from "../../api/types";
import { PasswordStrength } from "../../components/PasswordStrength";
import { formatBytes, formatDuration, plural } from "../../format";
import { useSession } from "../../session/SessionContext";

const POLL_MS = 1000;

/** Barra, tempo che manca e pausa. Lo stato si rilegge ogni secondo finché lavora. */
function Progress({ status, onChange }: { status: KeyRotationStatus; onChange: () => Promise<void> }) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const paused = status.state === "paused";

  async function toggle() {
    if (busy) return;
    setBusy(true);
    setError(null);
    try {
      await (paused ? api.resumeKeyRotation() : api.pauseKeyRotation());
      await onChange();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  // sui byte: un documento grande pesa più di uno piccolo. Senza byte si contano i documenti
  const [done, total] = status.totalBytes > 0 ? [status.doneBytes, status.totalBytes] : [status.doneFiles, status.totalFiles];
  const pct = total > 0 ? Math.min(100, Math.floor((done / total) * 100)) : 0;
  return (
    <>
      <p>
        La password e la chiave principale sono già cambiate. Ora i documenti vengono ricifrati uno alla volta: intanto
        puoi lavorare normalmente.
      </p>
      <div className="verify-progress">
        <progress max={total || 1} value={done} aria-label="Avanzamento della ricifratura" />
        <strong>{pct}%</strong>
      </div>
      <p>
        {status.doneFiles.toLocaleString("it-IT")} di {plural(status.totalFiles, "documento", "documenti")},{" "}
        {formatBytes(status.doneBytes)} di {formatBytes(status.totalBytes)}.{" "}
        <strong>
          {paused ? "In pausa." : status.secondsLeft === null ? "Calcolo quanto manca…" : `Mancano circa ${formatDuration(status.secondsLeft)}.`}
        </strong>
      </p>
      {(error ?? status.error) && (
        <p className="callout danger" role="alert">
          {error ?? `La ricifratura si è fermata: ${status.error} Risolvi il problema e premi “Riprendi”.`}
        </p>
      )}
      <div>
        <button type="button" className="button primary" onClick={() => void toggle()} disabled={busy} aria-busy={busy}>
          {paused ? "Riprendi" : "Metti in pausa"}
        </button>
      </div>
      <p className="hint">
        Puoi anche bloccare l'archivio o chiudere il programma: il lavoro si ferma senza danni e{" "}
        {paused ? "resta in pausa finché non premi “Riprendi”." : "riparte da solo dallo stesso punto al prossimo accesso."}
      </p>
    </>
  );
}

function Estimate({ estimate }: { estimate: KeyRotationEstimate }) {
  const { files, bytes, seconds, neededBytes, freeBytes } = estimate;
  const short = freeBytes !== null && freeBytes < neededBytes;
  return (
    <div className={`callout ${short ? "danger" : "info"}`} role={short ? "alert" : "status"}>
      <ul className="estimate">
        <li>
          Da ricifrare: <strong>{plural(files, "documento", "documenti")}</strong>, {formatBytes(bytes)}
        </li>
        <li>
          Tempo stimato su questo computer: <strong>{files === 0 ? "pochi secondi" : `circa ${formatDuration(seconds)}`}</strong>
        </li>
        <li>
          Spazio libero che serve: {formatBytes(neededBytes)}
          {freeBytes !== null && ` (liberi ${formatBytes(freeBytes)})`}
        </li>
      </ul>
      {short && <p>Non c'è abbastanza spazio sul disco dell'archivio: liberane un po' prima di cominciare.</p>}
    </div>
  );
}

function Start({ onStarted }: { onStarted: () => Promise<void> }) {
  const { showRecoveryKey } = useSession();
  const [estimate, setEstimate] = useState<KeyRotationEstimate | null>(null);
  const [oldPw, setOldPw] = useState("");
  const [newPw, setNewPw] = useState("");
  const [repeat, setRepeat] = useState("");
  const [busy, setBusy] = useState<"estimate" | "prepare" | null>(null);
  const [error, setError] = useState<string | null>(null);

  async function calculate() {
    if (busy) return;
    setBusy("estimate");
    setError(null);
    try {
      setEstimate(await api.estimateKeyRotation());
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(null);
    }
  }

  async function submit(e: FormEvent) {
    e.preventDefault();
    if (busy) return;
    setError(null);
    if (!oldPw) return setError("Inserisci la password attuale.");
    if (!newPw) return setError("Scrivi la nuova password.");
    if (newPw !== repeat) return setError("Le due nuove password non coincidono.");
    if (newPw === oldPw) return setError("Scegli una password diversa da quella attuale, che qualcuno potrebbe conoscere.");
    setBusy("prepare");
    try {
      const key = await api.prepareKeyRotation(oldPw, newPw);
      setNewPw("");
      setRepeat("");
      // nulla è cambiato finché il foglio nuovo non è al sicuro
      showRecoveryKey(key, async () => {
        await api.confirmKeyRotation();
        await onStarted();
      });
    } catch (raw) {
      const err = toCommandError(raw);
      setError(err.code === "WRONG_PASSWORD" ? "La password attuale non è corretta." : err.message);
    } finally {
      setOldPw("");
      setBusy(null);
    }
  }

  return (
    <>
      <div>
        <button type="button" className="button" onClick={() => void calculate()} disabled={busy !== null} aria-busy={busy === "estimate"}>
          {busy === "estimate" && <span className="spinner" aria-hidden="true" />}
          {busy === "estimate" ? "Provo la velocità di questo computer…" : estimate ? "Ricalcola" : "Calcola quanto ci vuole"}
        </button>
        <p className="hint">Il calcolo non cambia nulla.</p>
      </div>
      {estimate && <Estimate estimate={estimate} />}
      {estimate && (
        <form onSubmit={submit} className="stack narrow" noValidate>
          <div className="field">
            <label htmlFor="kr-old">Password attuale</label>
            <input id="kr-old" type="password" value={oldPw} onChange={(e) => setOldPw(e.target.value)} autoComplete="current-password" readOnly={busy !== null} />
          </div>
          <div className="field">
            <label htmlFor="kr-new">Nuova password</label>
            <input id="kr-new" type="password" value={newPw} onChange={(e) => setNewPw(e.target.value)} autoComplete="new-password" readOnly={busy !== null} />
            <PasswordStrength password={newPw} />
          </div>
          <div className="field">
            <label htmlFor="kr-repeat">Ripeti la nuova password</label>
            <input id="kr-repeat" type="password" value={repeat} onChange={(e) => setRepeat(e.target.value)} autoComplete="new-password" readOnly={busy !== null} />
          </div>
          <p className="hint">
            Il prossimo passo mostra una nuova chiave di recupero da stampare. La password cambia solo quando la confermi.
          </p>
          <div>
            <button type="submit" className="button primary" disabled={busy !== null} aria-busy={busy === "prepare"}>
              {busy === "prepare" && <span className="spinner" aria-hidden="true" />}
              Prosegui
            </button>
          </div>
        </form>
      )}
      {error && (
        <p className="callout danger" role="alert">
          {error}
        </p>
      )}
    </>
  );
}

/**
 * Nuova chiave principale, per quando qualcuno può avere la vecchia password o il vecchio foglio:
 * calcolatore, nuova password e foglio di recupero, poi la ricifratura dei documenti con pausa.
 */
export function KeyRotationBlock() {
  const [status, setStatus] = useState<KeyRotationStatus | null>(null);
  const [error, setError] = useState<string | null>(null);
  const alive = useRef(true);

  const load = useCallback(async () => {
    try {
      const s = await api.keyRotationStatus();
      if (alive.current) {
        setStatus(s);
        setError(null);
      }
    } catch (e) {
      if (alive.current) setError(errorMessage(e));
    }
  }, []);

  useEffect(() => {
    alive.current = true;
    void load();
    return () => {
      alive.current = false;
    };
  }, [load]);

  const running = status?.state === "running";
  useEffect(() => {
    if (!running) return;
    const t = setInterval(() => void load(), POLL_MS);
    return () => clearInterval(t);
  }, [running, load]);

  return (
    <section className="settings-block" aria-labelledby="kr-title">
      <h2 id="kr-title">Password scoperta da altri</h2>
      {error && (
        <p className="callout danger" role="alert">
          {error}
        </p>
      )}
      {status && (status.state === "running" || status.state === "paused") ? (
        <Progress status={status} onChange={load} />
      ) : (
        <>
          <p>
            Se qualcuno può conoscere la password o aver visto il foglio di recupero, cambiare la password non basta: con
            una vecchia copia dell'archivio aprirebbe anche quelle future. Qui cambi la chiave che protegge tutto, e
            database e documenti vengono cifrati di nuovo.
          </p>
          <p>
            Le copie già fatte non cambiano: chi ne ha una può ancora aprirla con la vecchia password. Il backup si
            aggiorna da solo la volta dopo, ricopiando tutti i documenti.
          </p>
          {status?.state === "finished" && (
            <p className={`callout ${status.problems > 0 ? "warning" : "info"}`} role="status">
              {status.problems > 0
                ? `Ricifratura finita. ${plural(status.problems, "documento è rimasto", "documenti sono rimasti")} con la chiave di prima perché mancanti o danneggiati: per vedere quali, usa Avanzate → Verifica completa dell'archivio.`
                : `Ricifratura finita: ${plural(status.totalFiles, "documento", "documenti")} con la chiave nuova.`}
            </p>
          )}
          {status && <Start onStarted={load} />}
        </>
      )}
    </section>
  );
}
