/** Un campo cambiato da tutti e due, con i due testi da confrontare. */
export interface ConflictItem {
  key: string;
  label: string;
  mine: string;
  theirs: string;
}

/**
 * Salvataggio rifiutato perché i dati erano cambiati nel frattempo (dal telefono o da qui).
 * Niente di quello che si è scritto va perso: si vedono le due versioni e si sceglie, campo
 * per campo, prima di salvare di nuovo.
 */
export function ConflictPanel(props: {
  items: ConflictItem[];
  /** Campi cambiati solo dall'altro, già aggiornati nel modulo. */
  updated: string[];
  onMine: (key: string) => void;
  onTheirs: (key: string) => void;
  /** Solo per i testi lunghi: tiene entrambi. */
  onBoth?: (key: string) => void;
}) {
  return (
    <div className="callout warning conflict version-conflict" role="alert">
      <p>
        <strong>Non ancora salvato.</strong> Questi dati sono stati cambiati nel frattempo, dal telefono o dal computer.
      </p>
      {props.updated.length > 0 && (
        <p>
          Aggiornati nel modulo con la versione salvata: <strong>{props.updated.join(", ")}</strong>.
        </p>
      )}
      {props.items.map((c) => (
        <div key={c.key} className="conflict-item" role="group" aria-label={c.label}>
          <h4>{c.label}</h4>
          <dl>
            <dt>Versione salvata</dt>
            <dd>{c.theirs || "(vuoto)"}</dd>
            <dt>La tua</dt>
            <dd>{c.mine || "(vuoto)"}</dd>
          </dl>
          <div className="row">
            <button type="button" className="button small" onClick={() => props.onTheirs(c.key)}>
              Usa quella salvata
            </button>
            <button type="button" className="button small" onClick={() => props.onMine(c.key)}>
              Tieni la mia
            </button>
            {props.onBoth && c.mine && c.theirs && (
              <button type="button" className="button small" onClick={() => props.onBoth!(c.key)}>
                Tieni tutte e due
              </button>
            )}
          </div>
        </div>
      ))}
      <p>{props.items.length > 0 ? "Scegli per ogni campo, poi salva di nuovo." : "Controlla e salva di nuovo."}</p>
    </div>
  );
}
