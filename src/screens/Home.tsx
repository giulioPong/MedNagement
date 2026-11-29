import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { api } from "../api/commands";
import type { CommandError, PatientHit } from "../api/types";
import { formatAge, formatDate } from "../format";

const SEARCH_DELAY_MS = 150;

/** Ricerca pazienti: il primo gesto di ogni giornata. Frecce, Invio ed Esc funzionano sempre. */
export function Home(props: {
  query: string;
  onQueryChange: (q: string) => void;
  onOpen: (id: string) => void;
  onNew: () => void;
  /** Cambia quando si preme Ctrl+F: la ricerca prende il focus con il testo selezionato. */
  focusSignal?: number;
}) {
  const { query, onOpen } = props;
  const setQuery = props.onQueryChange;
  const [results, setResults] = useState<PatientHit[]>([]);
  const [active, setActive] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const [searched, setSearched] = useState("");
  const inputRef = useRef<HTMLInputElement>(null);
  const listId = useId();

  useEffect(() => {
    if (!props.focusSignal) return;
    inputRef.current?.focus();
    inputRef.current?.select();
  }, [props.focusSignal]);

  useEffect(() => {
    const q = query.trim();
    if (q === "") {
      setResults([]);
      setSearched("");
      setError(null);
      return;
    }
    let current = true;
    const t = setTimeout(async () => {
      try {
        const hits = await api.searchPatients(q, 20);
        if (!current) return;
        setResults(hits);
        setActive(0);
        setSearched(q);
        setError(null);
      } catch (e) {
        if (current) setError((e as CommandError).message);
      }
    }, SEARCH_DELAY_MS);
    return () => {
      current = false;
      clearTimeout(t);
    };
  }, [query]);

  function onKeyDown(e: KeyboardEvent<HTMLInputElement>) {
    if (e.key === "ArrowDown" && results.length > 0) {
      e.preventDefault();
      setActive((i) => Math.min(i + 1, results.length - 1));
    } else if (e.key === "ArrowUp" && results.length > 0) {
      e.preventDefault();
      setActive((i) => Math.max(i - 1, 0));
    } else if (e.key === "Enter" && results[active]) {
      e.preventDefault();
      onOpen(results[active].id);
    } else if (e.key === "Escape") {
      e.preventDefault();
      setQuery("");
      inputRef.current?.focus();
    }
  }

  // la riga attiva resta visibile scorrendo con le frecce
  useEffect(() => {
    document.getElementById(`${listId}-${active}`)?.scrollIntoView({ block: "nearest" });
  }, [active, listId]);

  const showEmpty = searched !== "" && results.length === 0 && error === null;
  return (
    <section className="home">
      <div className="home-head">
        <label htmlFor="search" className="search-label">
          Cerca un paziente
        </label>
        <button type="button" className="button" onClick={props.onNew}>
          Nuovo paziente
        </button>
      </div>
      <input
        id="search"
        ref={inputRef}
        className="search"
        type="search"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        onKeyDown={onKeyDown}
        autoFocus
        autoComplete="off"
        spellCheck={false}
        placeholder="Cognome, nome o codice fiscale"
        role="combobox"
        aria-expanded={results.length > 0}
        aria-autocomplete="list"
        aria-describedby="search-hint"
        aria-controls={listId}
        aria-activedescendant={results.length > 0 ? `${listId}-${active}` : undefined}
      />
      <p className="hint" id="search-hint">
        Bastano le prime lettere, anche di cognome e nome insieme. Frecce per scegliere, Invio per aprire, Esc per
        ricominciare. Da qualsiasi schermata, Ctrl+F riporta qui.
      </p>

      {error && (
        <p className="callout danger" role="alert">
          {error}
        </p>
      )}
      {showEmpty && (
        <div className="empty">
          <p>Nessun paziente trovato per “{searched}”.</p>
          <button type="button" className="button" onClick={props.onNew}>
            Crea una nuova scheda
          </button>
        </div>
      )}

      <ul className="results" id={listId} role="listbox" aria-label="Pazienti trovati">
        {results.map((p, i) => (
          <li
            key={p.id}
            id={`${listId}-${i}`}
            role="option"
            aria-selected={i === active}
            className={i === active ? "result active" : "result"}
            onMouseEnter={() => setActive(i)}
            onClick={() => onOpen(p.id)}
          >
            <span className="result-name">
              {p.lastName} {p.firstName}
            </span>
            <span className="result-meta">
              {formatDate(p.birthDate)}, {formatAge(p.birthDate)}
            </span>
          </li>
        ))}
      </ul>
    </section>
  );
}
