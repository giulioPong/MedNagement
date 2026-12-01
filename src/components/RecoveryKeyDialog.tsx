import { useEffect, useRef, useState } from "react";
import { printPage } from "../print";
import { formatDate } from "../format";
import { todayIso } from "../dates";

/**
 * Foglio di emergenza con la chiave di recupero, mostrato una volta sola (alla creazione o
 * a una rigenerazione). Non si chiude con Esc né senza conferma: perderlo vorrebbe dire non
 * avere più un modo per rientrare se si dimentica la password. Nessuna copia negli appunti:
 * resterebbe in giro sul PC.
 */
export function RecoveryKeyDialog({ recoveryKey, onConfirm }: { recoveryKey: string; onConfirm: () => void }) {
  const ref = useRef<HTMLDialogElement>(null);
  const [confirmed, setConfirmed] = useState(false);

  useEffect(() => {
    const d = ref.current;
    if (d && !d.open) d.showModal();
    return () => d?.close();
  }, []);

  const groups = recoveryKey.split("-");
  return (
    <dialog ref={ref} className="dialog recovery-dialog" aria-labelledby="recovery-title" onCancel={(e) => e.preventDefault()}>
      <div className="recovery-print">
        <h2 id="recovery-title">Chiave di recupero dell'archivio</h2>
        <p className="print-only">MedNagement, chiave generata il {formatDate(todayIso())}.</p>
        <p>
          Se dimentichi la password, questa chiave è l'unico modo per rientrare nell'archivio e sceglierne una nuova.
          Stampala o trascrivila e conservala in un luogo sicuro, per esempio in cassaforte.
        </p>
        <p className="recovery-key" aria-label={`Chiave: ${groups.join(" ")}`}>
          {groups.map((g, i) => (
            <span key={i}>{g}</span>
          ))}
        </p>
        <p className="callout warning">
          Chi ha questo foglio può aprire l'archivio: trattalo come la password. Per usarlo, nella schermata della password
          scegli “Password dimenticata? Usa la chiave di recupero”.
        </p>
      </div>
      <div className="no-print">
        <button type="button" className="button" onClick={() => printPage("recovery")}>
          Stampa il foglio
        </button>
        <label className="confirm-check">
          <input type="checkbox" checked={confirmed} onChange={(e) => setConfirmed(e.target.checked)} />
          Ho stampato o trascritto la chiave e l'ho messa al sicuro
        </label>
        <div className="dialog-actions">
          <button type="button" className="button primary" disabled={!confirmed} onClick={onConfirm}>
            Continua
          </button>
        </div>
      </div>
    </dialog>
  );
}
