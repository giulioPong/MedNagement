import { useEffect, useRef, useState, type FormEvent } from "react";
import type { CommandError } from "../api/types";
import { useSession } from "../session/SessionContext";
import { Notices } from "../components/Notices";

const MIN_CHARS = 10;

function PasswordField(props: {
  id: string;
  label: string;
  value: string;
  onChange: (v: string) => void;
  autoFocus?: boolean;
  autoComplete: string;
  describedBy?: string;
  readOnly?: boolean;
}) {
  const [visible, setVisible] = useState(false);
  return (
    <div className="field">
      <label htmlFor={props.id}>{props.label}</label>
      <div className="password-row">
        <input
          id={props.id}
          type={visible ? "text" : "password"}
          value={props.value}
          onChange={(e) => props.onChange(e.target.value)}
          autoFocus={props.autoFocus}
          autoComplete={props.autoComplete}
          aria-describedby={props.describedBy}
          // in sola lettura (non disabilitato) durante l'attesa: il cursore resta nel campo
          readOnly={props.readOnly}
          spellCheck={false}
        />
        <button type="button" className="button quiet" onClick={() => setVisible((v) => !v)} aria-pressed={visible}>
          {visible ? "Nascondi" : "Mostra"}
        </button>
      </div>
    </div>
  );
}

export function LockScreen({ mode }: { mode: "setup" | "unlock" }) {
  const { setup, unlock } = useSession();
  const [password, setPassword] = useState("");
  const [repeat, setRepeat] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [waitUntil, setWaitUntil] = useState<number | null>(null);
  const [now, setNow] = useState(Date.now());
  const inFlight = useRef(false);

  // conto alla rovescia dopo troppi tentativi
  useEffect(() => {
    if (waitUntil === null) return;
    const t = setInterval(() => {
      setNow(Date.now());
      if (Date.now() >= waitUntil) setWaitUntil(null);
    }, 250);
    return () => clearInterval(t);
  }, [waitUntil]);
  const secondsLeft = waitUntil === null ? 0 : Math.max(0, Math.ceil((waitUntil - now) / 1000));

  async function submit(e: FormEvent) {
    e.preventDefault();
    if (inFlight.current || secondsLeft > 0) return; // niente doppi invii
    setError(null);
    if (mode === "setup") {
      if ([...password].length < MIN_CHARS) return setError(`La password deve avere almeno ${MIN_CHARS} caratteri.`);
      if (password !== repeat) return setError("Le due password non coincidono.");
    } else if (password.length === 0) {
      return;
    }
    inFlight.current = true;
    setBusy(true);
    try {
      await (mode === "setup" ? setup(password) : unlock(password));
      // se riesce questa schermata viene smontata: niente da aggiornare qui
    } catch (raw) {
      const err = raw as CommandError;
      if (err.code === "TOO_MANY_ATTEMPTS") {
        const secs = Number(err.detail) || 30;
        setWaitUntil(Date.now() + secs * 1000);
        setNow(Date.now());
        setError(null);
      } else {
        setError(err.code === "WRONG_PASSWORD" ? "Password errata. Controlla le maiuscole e riprova." : err.message);
      }
      setPassword("");
      setRepeat("");
    } finally {
      inFlight.current = false;
      setBusy(false);
    }
  }

  const blocked = secondsLeft > 0;
  return (
    <div className="lock">
      <div className="lock-panel">
        <Notices />
        {mode === "unlock" ? (
          <>
            <h1>Archivio dello studio</h1>
            <p className="lead">Inserisci la password per aprire le schede dei pazienti.</p>
          </>
        ) : (
          <>
            <h1>Crea l'archivio dello studio</h1>
            <p className="lead">
              Scegli la password che proteggerà schede, radiografie e documenti. Conviene una frase facile da
              ricordare, di almeno {MIN_CHARS} caratteri.
            </p>
            <p className="callout warning" id="pw-warning">
              La password non si può recuperare. Se la perdi, i dati non sono più leggibili da nessuno: scrivila e
              conservala in un posto sicuro.
            </p>
          </>
        )}

        <form onSubmit={submit} className="stack" noValidate>
          <PasswordField
            id="password"
            label={mode === "setup" ? "Nuova password" : "Password"}
            value={password}
            onChange={setPassword}
            autoFocus
            autoComplete={mode === "setup" ? "new-password" : "current-password"}
            describedBy={mode === "setup" ? "pw-warning" : undefined}
            readOnly={busy}
          />
          {mode === "setup" && (
            <PasswordField
              id="repeat"
              label="Ripeti la password"
              value={repeat}
              onChange={setRepeat}
              autoComplete="new-password"
              readOnly={busy}
            />
          )}

          <div role="alert" aria-live="assertive" className="form-message">
            {blocked ? `Troppi tentativi. Puoi riprovare tra ${secondsLeft} secondi.` : error}
          </div>

          <button type="submit" className="button primary large" disabled={busy || blocked} aria-busy={busy}>
            {busy ? (
              <>
                <span className="spinner" aria-hidden="true" />
                {mode === "setup" ? "Creazione in corso…" : "Apertura in corso…"}
              </>
            ) : mode === "setup" ? (
              "Crea l'archivio"
            ) : (
              "Apri l'archivio"
            )}
          </button>
        </form>
      </div>
    </div>
  );
}
