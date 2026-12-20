import { useEffect, useRef } from "react";
import type { PhoneEnd } from "../api/types";
import { useAgendaOn } from "../preferences";
import { usePhone } from "../session/PhoneContext";
import { identityText } from "../format";

const END_TEXT: Record<PhoneEnd, string> = {
  disconnected: "Collegamento chiuso.",
  phoneDisconnected: "Il telefono si è disconnesso.",
  phoneLocked: "Il telefono si è disconnesso e ha bloccato l'archivio.",
  pairingExpired: "Il codice è scaduto: nessun telefono si è collegato entro 2 minuti.",
  locked: "Collegamento chiuso: l'archivio è stato bloccato.",
  tooManyFailures:
    "Collegamento chiuso per sicurezza: dalla rete sono arrivate troppe richieste non valide. Se non eri tu a provare, avvisa chi gestisce la rete dello studio.",
  failed: "Il collegamento si è interrotto per un errore di rete.",
};

/** QR come un solo tracciato SVG, con il margine bianco che serve ai lettori. */
export function QrCode(props: { size: number; modules: boolean[]; label: string }) {
  const quiet = 4;
  let d = "";
  props.modules.forEach((dark, i) => {
    if (dark) d += `M${(i % props.size) + quiet} ${Math.floor(i / props.size) + quiet}h1v1h-1z`;
  });
  const side = props.size + quiet * 2;
  return (
    <svg className="qr" viewBox={`0 0 ${side} ${side}`} role="img" aria-label={props.label} shapeRendering="crispEdges">
      <rect width={side} height={side} fill="#fff" />
      <path d={d} fill="#000" />
    </svg>
  );
}

/** "3 file e 2 modifiche", "1 nota o modifica"... per lo stato del collegamento. */
function summaryText(files: number, updates: number): string {
  const parts: string[] = [];
  if (files > 0) parts.push(files === 1 ? "1 file" : `${files} file`);
  if (updates > 0) parts.push(updates === 1 ? "1 nota o modifica alla scheda" : `${updates} note o modifiche alla scheda`);
  return parts.join(" e ");
}

/** Stato del collegamento, per il pulsante e per la finestra. */
type PhoneState = "off" | "live" | "paused";

function usePhoneState(): PhoneState {
  const { status } = usePhone();
  if (!status?.active || !status.paired) return "off";
  return status.online ? "live" : "paused";
}

const BUTTON_TEXT: Record<PhoneState, string> = {
  off: "Collega telefono",
  live: "Telefono connesso",
  paused: "Telefono in pausa",
};

/** Pulsante in alto, accanto a "Blocca archivio": verde quando il telefono è collegato. */
export function PhoneButton() {
  const { openDialog } = usePhone();
  const state = usePhoneState();
  return (
    <button type="button" className={`button phone-button ${state}`} aria-haspopup="dialog" onClick={openDialog}>
      <svg className="bar-icon" viewBox="0 0 16 16" aria-hidden="true">
        <rect x="4" y="1.5" width="8" height="13" rx="1.75" />
        {state === "live" ? <path d="M6.2 8.1l1.3 1.4 2.4-2.9" /> : state === "paused" ? <path d="M7 6.4v3.2M9 6.4v3.2" /> : <path d="M7.2 12.4h1.6" />}
      </svg>
      <span aria-live="polite">{BUTTON_TEXT[state]}</span>
    </button>
  );
}

/**
 * Finestra del collegamento: il QR da inquadrare, poi lo stato. Chiuderla non scollega il
 * telefono; "Disconnetti" sì.
 */
export function PhoneDialog() {
  const { link, status, error, patient, closeDialog, start, disconnect } = usePhone();
  const agendaOn = useAgendaOn();
  const ref = useRef<HTMLDialogElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  const state = usePhoneState();

  useEffect(() => {
    const d = ref.current;
    if (d && !d.open) d.showModal();
    closeRef.current?.focus(); // non "Disconnetti", che verrebbe prima
    return () => d?.close();
  }, []);

  const ended = link !== null ? (status?.ended ?? null) : null;
  const pairing = link !== null && !!status?.active && !status.paired;
  const summary = summaryText(status?.received ?? 0, status?.updates ?? 0);

  return (
    <dialog
      ref={ref}
      className="dialog phone-dialog"
      aria-labelledby="phone-title"
      onCancel={(e) => {
        e.preventDefault();
        closeDialog();
      }}
    >
      <h2 id="phone-title">{BUTTON_TEXT[state]}</h2>

      {error && (
        <p className="callout danger" role="alert">
          {error}
        </p>
      )}

      {!error && !link && (
        <p className="phone-wait">
          <span className="spinner" aria-hidden="true" /> Preparazione del codice…
        </p>
      )}

      {pairing && (
        <div className="phone-pair">
          <QrCode size={link.qrSize} modules={link.qrModules} label="Codice da inquadrare con la fotocamera del telefono" />
          <div>
            <p className="phone-intro">Inquadra il codice una volta sola: il telefono seguirà il paziente aperto sul computer.</p>
            <ol className="phone-steps">
              <li>Collega il telefono al Wi-Fi dello studio.</li>
              <li>Inquadra il codice con la fotocamera e tocca il link.</li>
              <li>Invia foto e documenti, scrivi note, aggiorna recapiti e anamnesi{agendaOn && ", fissa appuntamenti"}.</li>
            </ol>
            {__DEMO__ && (
              <p className="callout info demo-note">Nella demo il codice è finto: fra pochi secondi il telefono si collega da solo, per mostrarti come funziona.</p>
            )}
            <p className="hint">Il codice vale 2 minuti e per un solo telefono. Tutto viaggia cifrato.</p>
            <details className="phone-help">
              <summary>Il telefono non si collega?</summary>
              <p>
                Telefono e computer devono essere sulla stessa rete. In Windows la rete dello studio deve risultare
                <strong> privata</strong>: Impostazioni → Rete e Internet → Wi-Fi (o Ethernet) → Tipo di profilo di rete.
                La prima volta Windows può chiedere se consentire MedNagement: consenti solo le reti private.
              </p>
              <p>
                Indirizzo del computer: <code>{link.address}</code>
              </p>
            </details>
          </div>
        </div>
      )}

      {state !== "off" && (
        <div className="phone-live" role="status" aria-live="polite">
          {state === "paused" && (
            <p>
              Lo schermo del telefono è spento, la pagina è chiusa o il telefono è fuori dal Wi-Fi. Riaprendo la pagina si
              ricollega da solo.
            </p>
          )}
          <p>
            {patient ? (
              <>
                Scheda aperta: <strong>{identityText(patient.name, patient.birthDate)}</strong>. Se ne apri un'altra, il telefono la segue.
              </>
            ) : (
              "Apri la scheda di un paziente: comparirà sul telefono."
            )}
          </p>
          {summary !== "" && <p>Arrivati dal telefono: {summary}.</p>}
          <p className="hint">Resta collegato finché non premi "Disconnetti", qui o sul telefono, o l'archivio si blocca.</p>
        </div>
      )}

      {ended && (
        <div className="phone-ended" role="status">
          <p className={ended === "tooManyFailures" || ended === "failed" ? "callout danger" : "callout"}>{END_TEXT[ended]}</p>
          {summary !== "" && <p>Arrivati durante il collegamento: {summary}.</p>}
        </div>
      )}

      <div className="dialog-actions">
        {(ended || error) && (
          <button type="button" className="button" onClick={start}>
            Nuovo codice
          </button>
        )}
        {state !== "off" && (
          <button type="button" className="button" onClick={disconnect}>
            Disconnetti
          </button>
        )}
        <button ref={closeRef} type="button" className={pairing ? "button" : "button primary"} onClick={closeDialog}>
          {pairing ? "Annulla" : "Chiudi"}
        </button>
      </div>
    </dialog>
  );
}
