import { useEffect, useRef, useState, type FormEvent, type ReactNode } from "react";

/**
 * Eliminazione definitiva dal cestino: l'unica azione dell'app che distrugge documenti clinici.
 * Doppia conferma: la casella "non si può annullare" e la password dell'archivio. Esc e
 * "Annulla" chiudono senza fare nulla (tranne durante l'eliminazione).
 */
export function PurgeDialog(props: {
  title: string;
  children: ReactNode;
  busy: boolean;
  error: string | null;
  onConfirm: (password: string) => void;
  onCancel: () => void;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const [understood, setUnderstood] = useState(false);
  const [password, setPassword] = useState("");

  useEffect(() => {
    const d = ref.current;
    if (d && !d.open) d.showModal();
    return () => d?.close();
  }, []);

  // dopo un errore (password sbagliata) il campo si svuota, la casella resta
  useEffect(() => {
    if (props.error) setPassword("");
  }, [props.error]);

  const ready = understood && password.length > 0 && !props.busy;
  function submit(e: FormEvent) {
    e.preventDefault();
    if (ready) props.onConfirm(password);
  }

  return (
    <dialog
      ref={ref}
      className="dialog"
      aria-labelledby="purge-title"
      onCancel={(e) => {
        e.preventDefault();
        if (!props.busy) props.onCancel();
      }}
    >
      <form onSubmit={submit}>
        <h2 id="purge-title">{props.title}</h2>
        <div className="dialog-body">
          {props.children}
          <p className="callout warning">
            Non si può annullare: i file vengono cancellati dall'archivio e non si recuperano. La documentazione clinica va
            conservata per almeno 10 anni: elimina solo ciò che è stato caricato per errore o è un doppione.
          </p>
          <label className="confirm-check">
            <input type="checkbox" checked={understood} onChange={(e) => setUnderstood(e.target.checked)} disabled={props.busy} />
            Ho capito che l'eliminazione è definitiva
          </label>
          <div className="field">
            <label htmlFor="purge-password">Password dell'archivio</label>
            <input
              id="purge-password"
              type="password"
              autoComplete="current-password"
              value={password}
              onChange={(e) => setPassword(e.target.value)}
              disabled={props.busy}
              aria-invalid={props.error ? true : undefined}
              aria-describedby={props.error ? "purge-error" : undefined}
            />
          </div>
          {props.error && (
            <p id="purge-error" className="callout danger" role="alert">
              {props.error}
            </p>
          )}
        </div>
        <div className="dialog-actions">
          <button type="button" className="button" onClick={props.onCancel} disabled={props.busy} autoFocus>
            Annulla
          </button>
          <button type="submit" className="button danger" disabled={!ready}>
            {props.busy && <span className="spinner" aria-hidden="true" />}
            Elimina definitivamente
          </button>
        </div>
      </form>
    </dialog>
  );
}
