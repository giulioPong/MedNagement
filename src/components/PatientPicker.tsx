import { useEffect, useState } from "react";
import { api } from "../api/commands";
import type { PatientHit } from "../api/types";
import { formatDate } from "../format";

/** Campo che cerca un paziente mentre si scrive; scelto uno, mostra il nome e "Cambia". */
export function PatientPicker(props: {
  id: string;
  /** Nome del paziente scelto, o `null`. */
  chosen: string | null;
  onChoose: (p: PatientHit | null) => void;
}) {
  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<PatientHit[] | null>(null); // null: niente da mostrare
  const picking = props.chosen === null;

  useEffect(() => {
    setHits(null);
    if (!picking || query.trim().length < 2) return;
    let current = true;
    const t = setTimeout(() => {
      api.searchPatients(query, 8).then(
        (h) => current && setHits(h),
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
                    {h.lastName} {h.firstName}, nascita {formatDate(h.birthDate)}
                  </button>
                </li>
              ))}
            </ul>
          )}
        </>
      )}
    </div>
  );
}
