import { useEffect, useRef } from "react";
import { useSession } from "../session/SessionContext";
import { hasUnsavedChanges } from "../unsaved";

/**
 * Ultimo minuto prima del blocco per inattività. Basta muovere il mouse o premere un tasto: niente
 * pulsante, che con una finestra aperta non si potrebbe premere. Sta sopra a tutto, anche alle
 * finestre e ai documenti aperti (`popover`).
 */
export function IdleWarning() {
  const { idleSeconds } = useSession();
  const box = useRef<HTMLDivElement>(null);
  const shown = idleSeconds !== null;
  useEffect(() => {
    if (shown) box.current?.showPopover?.();
  }, [shown]);
  if (!shown) return null;
  return (
    <div ref={box} popover="manual" className="idle-warning">
      {/* i secondi non si leggono ad alta voce a ogni cambio */}
      <p role="alert">
        <strong>L'archivio sta per bloccarsi per inattività.</strong>
        {hasUnsavedChanges() && " Le modifiche non salvate andranno perse."} Muovi il mouse o premi un tasto per tenerlo aperto.
      </p>
      <span className="idle-seconds" aria-hidden="true">
        {idleSeconds} s
      </span>
    </div>
  );
}
