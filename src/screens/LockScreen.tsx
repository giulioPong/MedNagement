import { toCommandError } from "../api/client";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { RestoreDialog } from "../components/RestoreDialog";
import { useSession } from "../session/SessionContext";
import { Notices } from "../components/Notices";
import { formatRecoveryInput, recoveryInputLength, RECOVERY_KEY_CHARS } from "../recovery";
import { PasswordStrength } from "../components/PasswordStrength";
import { useStudioName } from "../preferences";
import { DEMO_PASSWORD } from "../demo";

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

export function LockScreen({ mode: initialMode }: { mode: "setup" | "unlock" }) {
  const { setup, unlock, recover, hasRecovery } = useSession();
  const [mode, setMode] = useState<"setup" | "unlock" | "recover">(initialMode);
  const [recoveryKey, setRecoveryKey] = useState("");
  // nella demo la password è già scritta: per entrare basta premere il pulsante
  const [password, setPassword] = useState(__DEMO__ && initialMode === "unlock" ? DEMO_PASSWORD : "");
  const [repeat, setRepeat] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [waitUntil, setWaitUntil] = useState<number | null>(null);
  /** Secondi di attesa all'inizio del blocco: annunciati una volta sola. */
  const [waitFor, setWaitFor] = useState(0);
  const [restoring, setRestoring] = useState(false);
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
    if (mode === "recover" && recoveryInputLength(recoveryKey) !== RECOVERY_KEY_CHARS) {
      return setError(`La chiave di recupero ha ${RECOVERY_KEY_CHARS} lettere e cifre: controlla di averla scritta tutta.`);
    }
    if (mode === "setup" || mode === "recover") {
      if (!password) return setError("Scrivi una password.");
      if (password !== repeat) return setError("Le due password non coincidono.");
    } else if (password.length === 0) {
      return;
    }
    inFlight.current = true;
    setBusy(true);
    try {
      await (mode === "setup" ? setup(password) : mode === "recover" ? recover(recoveryKey, password) : unlock(password));
      // se riesce questa schermata viene smontata: niente da aggiornare qui
    } catch (raw) {
      const err = toCommandError(raw);
      if (err.code === "TOO_MANY_ATTEMPTS") {
        const secs = Number(err.detail) || 30;
        setWaitUntil(Date.now() + secs * 1000);
        setWaitFor(secs);
        setNow(Date.now());
        setError(null);
      } else {
        setError(
          err.code === "WRONG_PASSWORD" && mode === "unlock" ? "Password errata. Controlla le maiuscole e riprova." : err.message,
        );
      }
      setPassword("");
      setRepeat("");
    } finally {
      inFlight.current = false;
      setBusy(false);
    }
  }

  const studioName = useStudioName();
  const blocked = secondsLeft > 0;
  return (
    <div className="lock">
      <div className="lock-panel">
        <Notices />
        {mode === "unlock" ? (
          <>
            {studioName && <p className="lock-studio">{studioName}</p>}
            <h1>MedNagement</h1>
            <p className="lead">Inserisci la password per aprire le schede dei pazienti.</p>
            {__DEMO__ && (
              <p className="callout info demo-password" id="demo-password">
                Questa è una demo e la password è già scritta: premi «Apri l'archivio» per entrare.
              </p>
            )}
          </>
        ) : mode === "recover" ? (
          <>
            <h1>Recupera l'accesso</h1>
            <p className="lead">
              Scrivi la chiave di recupero del foglio stampato e scegli una nuova password. Schede e documenti restano come
              sono.
            </p>
          </>
        ) : (
          <>
            <h1>Crea l'archivio dello studio</h1>
            <p className="lead">
              Scegli la password che proteggerà schede, radiografie e documenti. Conviene una frase facile da
              ricordare e difficile da indovinare: la barra sotto il campo dice quanto è sicura.
            </p>
            <p className="callout warning" id="pw-warning">
              Subito dopo riceverai una chiave di recupero da stampare: è l'unico modo per rientrare se dimentichi la
              password. Senza password e senza chiave i dati non sono più leggibili da nessuno.
            </p>
          </>
        )}

        <form onSubmit={submit} className="stack" noValidate key={mode}>
          {mode === "recover" && (
            <div className="field">
              <label htmlFor="recovery-key">Chiave di recupero</label>
              <input
                id="recovery-key"
                type="text"
                className="recovery-input"
                value={recoveryKey}
                onChange={(e) => setRecoveryKey(formatRecoveryInput(e.target.value))}
                autoFocus
                autoComplete="off"
                spellCheck={false}
                placeholder="XXXX-XXXX-XXXX-XXXX-XXXX-XXXX-XXXX-XXXX"
                readOnly={busy}
              />
            </div>
          )}
          <PasswordField
            id="password"
            label={mode === "unlock" ? "Password" : "Nuova password"}
            value={password}
            onChange={setPassword}
            autoFocus={mode !== "recover"}
            autoComplete={mode === "unlock" ? "current-password" : "new-password"}
            describedBy={mode === "setup" ? "pw-warning" : __DEMO__ && mode === "unlock" ? "demo-password" : undefined}
            readOnly={busy}
          />
          {mode !== "unlock" && <PasswordStrength password={password} />}
          {mode !== "unlock" && (
            <PasswordField
              id="repeat"
              label="Ripeti la password"
              value={repeat}
              onChange={setRepeat}
              autoComplete="new-password"
              readOnly={busy}
            />
          )}

          {/* Il lettore di schermo legge il messaggio una volta; il conto alla rovescia che scorre
              si vede ma non si legge, altrimenti lo ripeterebbe a ogni secondo. */}
          <div role="alert" aria-live="assertive" className={blocked ? "visually-hidden" : "form-message"}>
            {blocked ? `Troppi tentativi. Puoi riprovare tra ${waitFor} secondi.` : error}
          </div>
          {blocked && (
            <div className="form-message" aria-hidden="true">
              Troppi tentativi. Puoi riprovare tra {secondsLeft} secondi.
            </div>
          )}

          <button type="submit" className="button primary large" disabled={busy || blocked} aria-busy={busy}>
            {busy ? (
              <>
                <span className="spinner" aria-hidden="true" />
                {mode === "setup" ? "Creazione in corso…" : "Apertura in corso…"}
              </>
            ) : mode === "setup" ? (
              "Crea l'archivio"
            ) : mode === "recover" ? (
              "Imposta la nuova password e apri"
            ) : (
              "Apri l'archivio"
            )}
          </button>
        </form>

        {mode === "unlock" && hasRecovery && (
          <button type="button" className="button quiet small recover-link" onClick={() => { setMode("recover"); setError(null); setPassword(""); }}>
            Password dimenticata? Usa la chiave di recupero
          </button>
        )}
        {mode === "recover" && (
          <button type="button" className="button quiet small recover-link" onClick={() => { setMode("unlock"); setError(null); setPassword(""); setRepeat(""); }} disabled={busy}>
            Torna alla password
          </button>
        )}
        {mode !== "recover" && (
          <button type="button" className="button quiet small recover-link" onClick={() => setRestoring(true)} disabled={busy}>
            {mode === "setup" ? "Hai un backup? Ripristina da una copia" : "Ripristina da una copia"}
          </button>
        )}
        {restoring && (
          <RestoreDialog hasArchive={mode === "unlock"} onRestored={(pw) => unlock(pw)} onClose={() => setRestoring(false)} />
        )}
      </div>
    </div>
  );
}
