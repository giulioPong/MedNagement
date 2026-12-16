import { useEffect, useRef, useState } from "react";
import { errorMessage, on } from "../api/client";
import { api, EVENTS } from "../api/commands";
import type { PhoneEnd, PhoneLink, PhoneStatus } from "../api/types";

const END_TEXT: Record<PhoneEnd, string> = {
  disconnected: "Collegamento chiuso.",
  phoneDisconnected: "Il telefono si è disconnesso.",
  phoneLocked: "Il telefono si è disconnesso e ha bloccato l'archivio.",
  pairingExpired: "Il codice è scaduto: nessun telefono si è collegato entro 2 minuti.",
  idle: "Collegamento chiuso: troppo tempo senza invii dal telefono.",
  locked: "Collegamento chiuso: l'archivio è stato bloccato.",
  tooManyFailures:
    "Collegamento chiuso per sicurezza: dalla rete sono arrivate troppe richieste non valide. Se non eri tu a provare, avvisa chi gestisce la rete dello studio.",
  failed: "Il collegamento si è interrotto per un errore di rete.",
};

/** Quando si chiude da solo, secondo l'impostazione. */
function closesText(idleMinutes: number): string {
  const when = idleMinutes === 60 ? "dopo 1 ora senza invii, " : idleMinutes > 0 ? `dopo ${idleMinutes} minuti senza invii, ` : "";
  return `Il collegamento si chiude da solo ${when}quando l'archivio si blocca o con "Disconnetti" sul telefono.`;
}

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

/**
 * "Dal telefono": mostra il QR del collegamento per questa scheda e il suo stato. Il
 * collegamento vive quanto la finestra: chiuderla (o lasciare la scheda) lo chiude. Ogni file
 * ricevuto (foto, documento fotografato, qualsiasi file) chiama `onReceived`, così l'elenco si
 * aggiorna; ogni nota di seduta o modifica a dati e anamnesi chiama `onUpdated`.
 */
export function PhoneDialog(props: {
  patientId: string;
  patientName: string;
  onReceived: () => void;
  onUpdated: () => void;
  onClose: () => void;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const [link, setLink] = useState<PhoneLink | null>(null);
  const [status, setStatus] = useState<PhoneStatus | null>(null);
  const [error, setError] = useState<string | null>(null);
  /** Cambia per chiedere un nuovo codice. */
  const [attempt, setAttempt] = useState(0);
  const received = useRef(0);
  const updates = useRef(0);
  const onReceived = useRef(props.onReceived);
  onReceived.current = props.onReceived;
  const onUpdated = useRef(props.onUpdated);
  onUpdated.current = props.onUpdated;

  useEffect(() => {
    const d = ref.current;
    if (d && !d.open) d.showModal();
    return () => d?.close();
  }, []);

  useEffect(() => {
    let cancelled = false;
    /** Numero del collegamento aperto da questo effetto: gli avvisi di altri si ignorano. */
    let session: number | null = null;
    let unlisten: (() => void) | null = null;
    setLink(null);
    setStatus(null);
    setError(null);
    received.current = 0;
    updates.current = 0;
    void (async () => {
      const off = await on<PhoneStatus>(EVENTS.phoneStatus, (s) => {
        if (session === null || s.session !== session) return;
        setStatus(s);
        if (s.received > received.current) {
          received.current = s.received;
          onReceived.current();
        }
        if (s.updates > updates.current) {
          updates.current = s.updates;
          onUpdated.current();
        }
      });
      if (cancelled) {
        off();
        return;
      }
      unlisten = off;
      try {
        const l = await api.phoneStart(props.patientId);
        session = l.session;
        if (cancelled) {
          // finestra già chiusa mentre si apriva: il collegamento non deve restare acceso
          void api.phoneStop(l.session).catch(() => {});
          return;
        }
        setLink(l);
        setStatus((s) => s ?? { session: l.session, patientId: props.patientId, active: true, paired: false, received: 0, updates: 0, ended: null });
      } catch (e) {
        if (!cancelled) setError(errorMessage(e));
      }
    })();
    return () => {
      cancelled = true;
      unlisten?.();
      if (session !== null) void api.phoneStop(session).catch(() => {});
    };
  }, [props.patientId, attempt]);

  const ended = status?.ended ?? null;
  const active = link !== null && status !== null && ended === null;
  const count = status?.received ?? 0;
  const changes = status?.updates ?? 0;
  const summary = summaryText(count, changes);

  return (
    <dialog
      ref={ref}
      className="dialog phone-dialog"
      aria-labelledby="phone-title"
      onCancel={(e) => {
        e.preventDefault();
        props.onClose();
      }}
    >
      <h2 id="phone-title">Dal telefono per {props.patientName}</h2>

      {error && (
        <p className="callout danger" role="alert">
          {error}
        </p>
      )}

      {!error && !link && !ended && (
        <p className="phone-wait">
          <span className="spinner" aria-hidden="true" /> Preparazione del codice…
        </p>
      )}

      {link && active && !status.paired && (
        <div className="phone-pair">
          <QrCode size={link.qrSize} modules={link.qrModules} label="Codice da inquadrare con la fotocamera del telefono" />
          <div>
            <ol className="phone-steps">
              <li>Collega il telefono alla rete Wi-Fi dello studio.</li>
              <li>Apri la fotocamera e inquadra il codice, poi tocca il collegamento che compare.</li>
              <li>
                Scatta foto, fotografa documenti, carica file, scrivi una nota di seduta o correggi dati e anamnesi: tutto
                arriva qui, nella scheda.
              </li>
            </ol>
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

      {active && status.paired && (
        <div className="phone-live" role="status" aria-live="polite">
          <p className="phone-connected">Telefono collegato</p>
          <p>
            {summary === ""
              ? "Dal telefono: foto e file compaiono tra i documenti, le note nel diario, dati e anamnesi nella scheda."
              : `Salvati nella scheda: ${summary}.`}
          </p>
          <p className="hint">{closesText(link.idleMinutes)}</p>
        </div>
      )}

      {ended && (
        <div className="phone-ended" role="status">
          <p className={ended === "tooManyFailures" || ended === "failed" ? "callout danger" : "callout"}>{END_TEXT[ended]}</p>
          {summary !== "" && <p>Salvati durante il collegamento: {summary}.</p>}
        </div>
      )}

      <div className="dialog-actions">
        {(ended || error) && (
          <button type="button" className="button" onClick={() => setAttempt((n) => n + 1)}>
            Nuovo codice
          </button>
        )}
        <button type="button" className={active ? "button" : "button primary"} onClick={props.onClose} autoFocus>
          {active && status.paired ? "Disconnetti" : "Chiudi"}
        </button>
      </div>
    </dialog>
  );
}
