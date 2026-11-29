import { useSession } from "../session/SessionContext";

/** Avvisi arrivati da Rust (backup, manutenzione): restano finché non vengono chiusi. */
export function Notices() {
  const { notices, dismissNotice } = useSession();
  if (notices.length === 0) return null;
  return (
    <ul className="notices" aria-live="polite">
      {notices.map((n) => (
        <li key={n.id} className={`callout ${n.tone}`}>
          <span>{n.text}</span>
          <button type="button" className="button quiet small" onClick={() => dismissNotice(n.id)}>
            Chiudi
          </button>
        </li>
      ))}
    </ul>
  );
}

/**
 * Registro degli accessi non coerente allo sblocco. Resta in alto per tutta la sessione:
 * segnala un possibile problema senza impedire l'accesso alle schede.
 */
export function AuditBanner() {
  const { audit } = useSession();
  if (!audit || audit.auditOk) return null;
  // il messaggio di Rust indica già la riga (`auditRowId`) quando c'è
  const detail = (audit.auditMessage ?? "La verifica del registro non è riuscita").replace(/\.?\s*$/, ".");
  return (
    <div className="audit-banner" role="alert">
      <strong>Il registro degli accessi non risulta integro.</strong>
      <span>
        {detail} Può dipendere da un ripristino da backup incompleto o da una modifica dei file dell'archivio. Puoi
        continuare a lavorare; fai controllare l'archivio appena possibile.
      </span>
    </div>
  );
}
