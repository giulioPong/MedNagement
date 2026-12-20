import { useEffect, useState } from "react";
import { api } from "../api/commands";
import type { PatientHit } from "../api/types";
import { patientIdentity } from "../format";

const SHOWN = 8;

/** Campo che cerca un paziente mentre si scrive; scelto uno, mostra il nome e "Cambia". */
export function PatientPicker(props: {
  id: string;
  /** Paziente scelto (nome e data di nascita), o `null`. */
  chosen: string | null;
  onChoose: (p: PatientHit | null) => void;
}) {
  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<PatientHit[] | null>(null); // null: niente da mostrare
  const [more, setMore] = useState(false);
  const picking = props.chosen === null;

  useEffect(() => {
    setHits(null);
    if (!picking || query.trim().length < 2) return;
    let current = true;
    const t = setTimeout(() => {
      api.searchPatients(query, SHOWN + 1).then(
        (h) => {
          if (!current) return;
          setHits(h.slice(0, SHOWN));
          setMore(h.length > SHOWN);
        },
        () => current && setHits([]),
      );
    }, 200);
    return () => {
      current = false;
      clearTimeout(t);
    };
  }, [query, picking]);

  return (
    <div className="field">
      <label htmlFor={props.id}>Paziente</label>
      {props.chosen !== null ? (
        <p className="assign-chosen" id={props.id}>
          <strong>{props.chosen}</strong>{" "}
          <button type="button" className="button quiet small" onClick={() => props.onChoose(null)}>
            Cambia
          </button>
        </p>
      ) : (
        <>
          <input
            id={props.id}
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Cognome, nome o codice fiscale"
            autoComplete="off"
            autoFocus
          />
          {hits?.length === 0 && <p className="hint">Nessun paziente trovato.</p>}
          {hits !== null && hits.length > 0 && (
            <ul className="assign-hits">
              {hits.map((h) => (
                <li key={h.id}>
                  <button type="button" className="button quiet" onClick={() => props.onChoose(h)}>
                    {patientIdentity(h)}
                  </button>
                </li>
              ))}
            </ul>
          )}
          {hits !== null && hits.length > 0 && more && (
            <p className="hint">Ci sono altri pazienti: scrivi anche il nome, o il codice fiscale.</p>
          )}
        </>
      )}
    </div>
  );
}
