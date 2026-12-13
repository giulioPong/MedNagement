import { useEffect, useRef, useState } from "react";
import { errorMessage, isCommandError } from "../api/client";
import { api } from "../api/commands";
import { todayIso } from "../dates";
import { useSafeSavePath } from "./useSafeSavePath";

/** Come `MAX_PROBLEM_CHARS` in Rust (`commands/support.rs`). */
const MAX_PROBLEM_CHARS = 1500;

type Outcome =
  | { kind: "opened"; complete: boolean; logs: string | null }
  | {
      kind: "copied";
      to: string | null;
      logs: string | null;
      noMailApp: boolean;
    };

/** Cartella e nome di un percorso, per dire dove si trova il file dei log da allegare. */
function split(path: string): { folder: string; name: string } {
  const i = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
  return i < 0
    ? { folder: "", name: path }
    : { folder: path.slice(0, i), name: path.slice(i + 1) };
}

async function copy(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}

/**
 * "Segnala un problema": chi usa l'app scrive cosa è successo, salva i log (senza dati dei
 * pazienti) e si apre il programma di posta con l'email già scritta all'assistenza. Il testo
 * finisce anche negli appunti, per chi usa la posta nel browser. Nulla parte da solo: l'email
 * la manda la persona, dopo averla letta.
 */
export function ReportProblemDialog({
  onClose,
  initialText = "",
}: {
  onClose: () => void;
  initialText?: string;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const savePath = useSafeSavePath();
  const [text, setText] = useState(initialText.slice(0, MAX_PROBLEM_CHARS));
  const [attach, setAttach] = useState(true);
  const [to, setTo] = useState<string | null | undefined>(undefined);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [outcome, setOutcome] = useState<Outcome | null>(null);

  useEffect(() => {
    const d = ref.current;
    if (d && !d.open) d.showModal();
    return () => d?.close();
  }, []);
  useEffect(() => {
    api.problemReport("", null).then(
      (r) => setTo(r.to),
      () => setTo(null),
    );
  }, []);

  /** Salva i log, se richiesto. `undefined` = annullato dall'utente. */
  async function saveLogs(): Promise<string | null | undefined> {
    if (!attach) return null;
    const dest = await savePath.pick(
      `log-mednagement_${todayIso()}.zip`,
      "zip",
      "log per l'assistenza",
    );
    if (!dest) return undefined;
    await api.exportLogs(dest);
    return dest;
  }

  async function prepare(e: React.FormEvent) {
    e.preventDefault();
    setError(null);
    setOutcome(null);
    setBusy(true);
    try {
      const logs = await saveLogs();
      if (logs === undefined) return;
      const report = await api.problemReport(text, logs);
      // negli appunti in ogni caso: serve se l'email non si apre o il testo era troppo lungo
      await copy(report.body);
      try {
        const r = await api.openProblemEmail(text, logs);
        setOutcome({ kind: "opened", complete: r.complete, logs });
      } catch (err) {
        if (isCommandError(err) && err.code === "NOT_FOUND") {
          setOutcome({ kind: "copied", to: report.to, logs, noMailApp: true });
        } else {
          throw err;
        }
      }
    } catch (err) {
      setError(
        isCommandError(err) && err.code === "LOCKED"
          ? "I log si salvano solo con l'archivio aperto: aprilo, oppure togli la spunta sui log e riprova."
          : errorMessage(err),
      );
    } finally {
      setBusy(false);
    }
  }

  async function copyOnly() {
    setError(null);
    setOutcome(null);
    try {
      const report = await api.problemReport(text, null);
      const text2 = `${report.subject}\n\n${report.body}`;
      if (!(await copy(text2)))
        throw new Error("Non è stato possibile copiare il testo.");
      setOutcome({
        kind: "copied",
        to: report.to,
        logs: null,
        noMailApp: false,
      });
    } catch (err) {
      setError(errorMessage(err));
    }
  }

  const logsNote = (logs: string | null) => {
    if (!logs) return null;
    const { folder, name } = split(logs);
    return (
      <>
        {" "}
        Allega il file <strong>{name}</strong>
        {folder && (
          <>
            , che trovi in <span className="path">{folder}</span>
          </>
        )}
        .
      </>
    );
  };

  return (
    <dialog
      ref={ref}
      className="dialog report-dialog"
      aria-labelledby="report-title"
      onCancel={(e) => {
        e.preventDefault();
        if (!busy) onClose();
      }}
    >
      <h2 id="report-title">Segnala un problema</h2>
      <form onSubmit={prepare} noValidate>
        <div className="dialog-body stack">
          <p>
            Scrivi cosa stavi facendo e cosa è successo: si prepara un'email
            {to ? (
              <>
                {" "}
                a <strong>{to}</strong>
              </>
            ) : (
              " per chi vi fa assistenza"
            )}{" "}
            con i dati tecnici dell'app. La mandi tu, dopo averla letta.
          </p>
          {to === null && (
            <p className="callout info">
              <span>
                Non è indicata l'email dell'assistenza: puoi scriverla in
                Impostazioni → Assistenza, oppure aggiungere il destinatario
                nell'email.
              </span>
            </p>
          )}
          <div className="field">
            <label htmlFor="report-text">
              Cosa stavi facendo e cosa è successo
            </label>
            <textarea
              id="report-text"
              rows={5}
              value={text}
              maxLength={MAX_PROBLEM_CHARS}
              aria-describedby="report-hint"
              placeholder="Es.: aprendo una radiografia dalla scheda, la finestra resta bianca."
              onChange={(e) => setText(e.target.value)}
              autoFocus
            />
            <p id="report-hint" className="hint">
              Non scrivere nomi né dati dei pazienti. Se mandi uno screenshot,
              fallo con l'archivio bloccato.
            </p>
          </div>
          <label className="check-inline">
            <input
              type="checkbox"
              checked={attach}
              onChange={(e) => setAttach(e.target.checked)}
            />
            <span>
              Salva i log dell'app da allegare (consigliato)
              <span className="hint">
                {" "}
                Errori e durate degli ultimi 30 giorni, senza nomi, dati dei
                pazienti né percorsi.
              </span>
            </span>
          </label>
          <div aria-live="polite">
            {error && (
              <p className="callout danger" role="alert">
                {error}
              </p>
            )}
            {outcome?.kind === "opened" && (
              <p className="callout info">
                <span>
                  Si è aperta l'email nel programma di posta: rileggila e
                  inviala.
                  {!outcome.complete &&
                    " Il testo era lungo: la descrizione è negli appunti, incollala con Ctrl+V."}
                  {logsNote(outcome.logs)}
                </span>
              </p>
            )}
            {outcome?.kind === "copied" && (
              <p className="callout info">
                <span>
                  {outcome.noMailApp &&
                    "Su questo computer non c'è un programma di posta. "}
                  Il testo è negli appunti: incollalo con Ctrl+V in una nuova
                  email
                  {outcome.to ? (
                    <>
                      {" "}
                      a <strong>{outcome.to}</strong>
                    </>
                  ) : (
                    " per chi vi fa assistenza"
                  )}
                  .{logsNote(outcome.logs)}
                </span>
              </p>
            )}
          </div>
        </div>
        <div className="dialog-actions">
          <button
            type="button"
            className="button"
            onClick={onClose}
            disabled={busy}
          >
            Chiudi
          </button>
          <button
            type="button"
            className="button"
            onClick={() => void copyOnly()}
            disabled={busy}
          >
            Copia il testo
          </button>
          <button type="submit" className="button primary" disabled={busy}>
            {busy && <span className="spinner" aria-hidden="true" />}
            Prepara l'email
          </button>
        </div>
      </form>
      {savePath.dialog}
    </dialog>
  );
}
