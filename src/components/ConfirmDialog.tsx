import { useEffect, useRef, type ReactNode } from "react";

/**
 * Conferma per azioni importanti. Usa `<dialog>` nativo: focus intrappolato, Esc per
 * annullare, il resto della pagina non è raggiungibile. Il pulsante di conferma dice
 * esattamente cosa succede ("Sposta nel cestino", non "OK").
 */
export function ConfirmDialog(props: {
  title: string;
  children: ReactNode;
  confirmLabel: string;
  tone?: "danger" | "primary";
  busy?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const d = ref.current;
    if (d && !d.open) d.showModal();
    return () => d?.close();
  }, []);
  return (
    <dialog
      ref={ref}
      className="dialog"
      aria-labelledby="confirm-title"
      onCancel={(e) => {
        e.preventDefault();
        if (!props.busy) props.onCancel();
      }}
    >
      <h2 id="confirm-title">{props.title}</h2>
      <div className="dialog-body">{props.children}</div>
      <div className="dialog-actions">
        <button type="button" className="button" onClick={props.onCancel} disabled={props.busy} autoFocus>
          Annulla
        </button>
        <button
          type="button"
          className={`button ${props.tone === "danger" ? "danger" : "primary"}`}
          onClick={props.onConfirm}
          disabled={props.busy}
        >
          {props.busy && <span className="spinner" aria-hidden="true" />}
          {props.confirmLabel}
        </button>
      </div>
    </dialog>
  );
}
