/**
 * Errore da mostrare in un riquadro. Con `onRetry` (di solito: i dati non sono mai arrivati)
 * c'è "Riprova": un errore passeggero non deve costringere a cambiare schermata.
 */
export function ErrorCallout(props: { message: string; onRetry?: () => void }) {
  return (
    <div className="callout danger" role="alert">
      <span>{props.message}</span>
      {props.onRetry && (
        <button type="button" className="button small" onClick={props.onRetry}>
          Riprova
        </button>
      )}
    </div>
  );
}
