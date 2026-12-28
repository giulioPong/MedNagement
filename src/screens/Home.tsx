import { errorMessage } from "../api/client";
import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { api } from "../api/commands";
import type { PatientFilters, PatientHit, PatientListItem, PatientSort } from "../api/types";
import { ErrorCallout } from "../components/ErrorCallout";
import { PatientFilterPanel } from "../components/PatientFilterPanel";
import { Recalls } from "../components/Recalls";
import { ClinicalSummaryLine } from "../components/ClinicalSummaryLine";
import { NO_FILTERS, filterTags } from "../filters";
import { formatBirth, formatDate } from "../format";

const SEARCH_DELAY_MS = 150;
const PAGE = 50;
/** Risultati della ricerca mostrati; se ce ne sono altri si chiede di precisarla. */
const SEARCH_SHOWN = 20;
const SORT_KEY = "mednagement.patientSort";

const SORTS: { id: PatientSort; label: string }[] = [
  { id: "created", label: "Schede più recenti" },
  { id: "lastOpened", label: "Aperte di recente" },
  { id: "name", label: "Cognome (A-Z)" },
  { id: "youngest", label: "Più giovani" },
  { id: "oldest", label: "Più anziani" },
];

function loadSort(): PatientSort {
  try {
    const v = localStorage.getItem(SORT_KEY);
    if (SORTS.some((s) => s.id === v)) return v as PatientSort;
  } catch {
    // archiviazione del browser non disponibile: si usa l'ordine di serie
  }
  return "created";
}

function saveSort(s: PatientSort) {
  try {
    localStorage.setItem(SORT_KEY, s);
  } catch {
    // non essenziale
  }
}

type Row = PatientHit & Partial<Pick<PatientListItem, "createdAt" | "lastOpened" | "documents">>;

/** Dettaglio a destra di ogni riga: dipende dall'ordinamento scelto. */
function rowDetail(r: Row, sort: PatientSort, listing: boolean): string | null {
  if (!listing) return null;
  const docs =
    r.documents === undefined
      ? ""
      : r.documents === 0
        ? "nessun documento"
        : r.documents === 1
          ? "1 documento"
          : `${r.documents} documenti`;
  let when = "";
  if (sort === "lastOpened") when = r.lastOpened ? `aperta il ${formatDate(r.lastOpened)}` : "mai aperta";
  else if (sort === "created" && r.createdAt) when = `scheda del ${formatDate(r.createdAt)}`;
  return [docs, when].filter(Boolean).join(", ");
}

function countText(n: number, found: boolean): string {
  if (n === 1) return found ? "1 paziente trovato" : "1 paziente";
  return `${n.toLocaleString("it-IT")} pazienti${found ? " trovati" : ""}`;
}

/**
 * Pagina dei pazienti. Senza ricerca: elenco completo, ordinato come si sceglie (di serie le
 * schede più recenti). Scrivendo: risultati della ricerca. Con i filtri accesi: l'elenco di chi
 * corrisponde ai filtri e, se c'è, anche alla ricerca. Frecce, Invio ed Esc funzionano sempre.
 */
export function Home(props: {
  query: string;
  onQueryChange: (q: string) => void;
  filters: PatientFilters;
  onFiltersChange: (f: PatientFilters) => void;
  onOpen: (id: string) => void;
  onNew: () => void;
  /** Cambia quando si preme Ctrl+F: la ricerca prende il focus con il testo selezionato. */
  focusSignal?: number;
}) {
  const { query, filters, onOpen } = props;
  const setQuery = props.onQueryChange;
  const tags = filterTags(filters);
  const browsing = query.trim() === "" && tags.length === 0;
  /** Elenco a pagine (tutti, o filtrati); altrimenti i risultati della sola ricerca. */
  const listing = query.trim() === "" || tags.length > 0;
  const [results, setResults] = useState<PatientHit[]>([]);
  /** La ricerca ha trovato più di quelli mostrati. */
  const [moreHits, setMoreHits] = useState(false);
  const [list, setList] = useState<PatientListItem[]>([]);
  const [total, setTotal] = useState(0);
  /** Primo elenco arrivato: prima non si sa ancora se l'archivio è vuoto. */
  const [loaded, setLoaded] = useState(false);
  const [sort, setSort] = useState<PatientSort>(loadSort);
  const [loadingMore, setLoadingMore] = useState(false);
  const [active, setActive] = useState(0);
  const [error, setError] = useState<string | null>(null);
  /** Cresce a ogni "Riprova": rifà elenco e ricerca. */
  const [attempt, setAttempt] = useState(0);
  const [filtersOpen, setFiltersOpen] = useState(false);
  /** Cresce togliendo un filtro dalle etichette: il pannello riparte dai valori rimasti. */
  const [filtersReset, setFiltersReset] = useState(0);
  const filtersButtonRef = useRef<HTMLButtonElement>(null);
  /** Elenco in mostra: le pagine chieste per uno precedente si scartano. */
  const listRef = useRef(0);
  const [searched, setSearched] = useState("");
  /** A cosa corrisponde la pagina chiesta adesso, e a cosa quella in `list`. */
  const listKey = JSON.stringify([query.trim(), filters, sort]);
  const [listed, setListed] = useState("");
  /** Invio premuto prima che arrivassero i risultati di questo testo. */
  const [waitingFor, setWaitingFor] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const listId = useId();
  const filtersId = useId();

  useEffect(() => {
    if (!props.focusSignal) return;
    inputRef.current?.focus();
    inputRef.current?.select();
  }, [props.focusSignal]);

  // elenco, ricaricato quando cambiano ordinamento, filtri o (con i filtri) la ricerca
  useEffect(() => {
    if (!listing) return;
    let current = true;
    listRef.current++;
    const load = () =>
      api.listPatients(sort, PAGE, 0, query, filters).then(
        (r) => {
          if (!current) return;
          setList(r.items);
          setListed(listKey);
          setTotal(r.total);
          setLoaded(true);
          setActive(0);
          setError(null);
        },
        (e: unknown) => current && setError(errorMessage(e)),
      );
    const t = browsing ? undefined : setTimeout(load, SEARCH_DELAY_MS);
    if (browsing) void load();
    return () => {
      current = false;
      clearTimeout(t);
    };
    // senza filtri `query` qui è vuota o di soli spazi; `listKey` si ricava da queste stesse voci
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [listing, browsing, query, filters, sort, attempt]);

  useEffect(() => {
    const q = query.trim();
    if (q === "" || listing) {
      setResults([]);
      setMoreHits(false);
      setSearched("");
      return;
    }
    let current = true;
    const t = setTimeout(async () => {
      try {
        const hits = await api.searchPatients(q, SEARCH_SHOWN + 1); // uno in più: ce ne sono altri?
        if (!current) return;
        setResults(hits.slice(0, SEARCH_SHOWN));
        setMoreHits(hits.length > SEARCH_SHOWN);
        setActive(0);
        setSearched(q);
        setError(null);
      } catch (e) {
        if (current) setError(errorMessage(e));
      }
    }, SEARCH_DELAY_MS);
    return () => {
      current = false;
      clearTimeout(t);
    };
  }, [query, listing, attempt]);

  async function loadMore() {
    setLoadingMore(true);
    const asked = listRef.current;
    try {
      const r = await api.listPatients(sort, PAGE, list.length, query, filters);
      if (asked !== listRef.current) return;
      setList((l) => [...l, ...r.items]);
      setTotal(r.total);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setLoadingMore(false);
    }
  }

  function changeSort(s: PatientSort) {
    setSort(s);
    saveSort(s);
  }

  function removeFilters(off: Partial<PatientFilters>) {
    props.onFiltersChange({ ...filters, ...off });
    setFiltersReset((n) => n + 1);
    filtersButtonRef.current?.focus(); // l'etichetta premuta sparisce: il fuoco non si perde
  }

  function closeFilters() {
    setFiltersOpen(false);
    filtersButtonRef.current?.focus();
  }

  const rows: Row[] = listing ? list : results;
  // Mentre si scrive restano a schermo i risultati di prima: Invio non deve aprire uno di quelli.
  const fresh = listing ? listed === listKey : searched === query.trim();

  // Invio in anticipo: si apre da solo se il paziente trovato è uno. Con più di uno (omonimi)
  // l'elenco si vede prima di scegliere.
  useEffect(() => {
    if (waitingFor === null) return;
    if (waitingFor !== listKey || error !== null) return setWaitingFor(null);
    if (!fresh) return;
    setWaitingFor(null);
    if (rows.length === 1) onOpen(rows[0].id);
  }, [waitingFor, listKey, error, fresh, rows, onOpen]);

  function onKeyDown(e: KeyboardEvent<HTMLInputElement>) {
    if (e.key === "ArrowDown" && rows.length > 0) {
      e.preventDefault();
      setActive((i) => Math.min(i + 1, rows.length - 1));
    } else if (e.key === "ArrowUp" && rows.length > 0) {
      e.preventDefault();
      setActive((i) => Math.max(i - 1, 0));
    } else if (e.key === "Enter") {
      e.preventDefault();
      if (!fresh) setWaitingFor(listKey);
      else if (rows[active]) onOpen(rows[active].id);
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

  // archivio vuoto: niente da filtrare né da ordinare
  const headShown = !listing || (loaded && !(browsing && total === 0));
  const showEmpty = !listing && searched !== "" && results.length === 0 && error === null;
  // prima dei primi risultati di una ricerca non c'è ancora un numero da dire
  const heading = !listing
    ? searched === ""
      ? "Pazienti trovati"
      : moreHits
        ? `Più di ${SEARCH_SHOWN} pazienti trovati`
        : countText(results.length, true)
    : countText(total, !browsing);
  // Annuncio per chi usa un lettore di schermo: sempre nella pagina, cambia solo il testo
  // (una regione che compare insieme al testo spesso non viene letta).
  const announced = error !== null ? "" : showEmpty ? `Nessun paziente trovato per “${searched}”.` : !listing ? (searched !== "" ? heading : "") : loaded ? heading : "";
  return (
    <section className="home">
      <div className="home-head">
        {/* il titolo della schermata è l'etichetta della ricerca: un solo testo, visto e letto */}
        <h1 className="home-title">
          <label htmlFor="search" className="search-label">
            Cerca un paziente
          </label>
        </h1>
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
        aria-expanded={rows.length > 0}
        aria-autocomplete="list"
        aria-describedby="search-hint"
        aria-controls={listId}
        aria-activedescendant={rows.length > 0 ? `${listId}-${active}` : undefined}
      />
      <p className="hint" id="search-hint">
        Bastano le prime lettere, anche di cognome e nome insieme. Frecce per scegliere, Invio per aprire, Esc per
        ricominciare. Da qualsiasi schermata, Ctrl+F riporta qui.
      </p>

      {error && (
        <ErrorCallout
          message={error}
          onRetry={() => {
            setError(null);
            setAttempt((n) => n + 1);
          }}
        />
      )}
      {showEmpty && (
        <div className="empty">
          <p>Nessun paziente trovato per “{searched}”.</p>
          <button type="button" className="button" onClick={props.onNew}>
            Crea una nuova scheda
          </button>
        </div>
      )}

      <p className="visually-hidden" role="status">
        {announced}
      </p>

      {query.trim() === "" && <Recalls onOpen={onOpen} />}

      {listing && !loaded && error === null && (
        <p className="hint" role="status">
          <span className="spinner" aria-hidden="true" /> Caricamento dei pazienti…
        </p>
      )}

      {headShown && (
        <div className="list-head">
          <h2 id="all-patients">{heading}</h2>
          <div className="list-tools">
            {listing && (
              <label className="sort-select">
                <span>Ordina per</span>
                <select value={sort} onChange={(e) => changeSort(e.target.value as PatientSort)}>
                  {SORTS.map((s) => (
                    <option key={s.id} value={s.id}>
                      {s.label}
                    </option>
                  ))}
                </select>
              </label>
            )}
            {/* ultimo: anche andando a capo resta attaccato al pannello che apre */}
            <button
              ref={filtersButtonRef}
              type="button"
              className="button filter-button"
              aria-expanded={filtersOpen}
              aria-controls={filtersId}
              onClick={() => setFiltersOpen((o) => !o)}
            >
              Filtri
              {tags.length > 0 && <span className="filter-count">{tags.length}</span>}
              <svg className="filter-arrow" viewBox="0 0 14 14" aria-hidden="true">
                <path d="M2.5 5l4.5 4.5L11.5 5" />
              </svg>
            </button>
          </div>
        </div>
      )}
      {/* sempre presente: così si anima anche chiudendosi e ricorda il sottomenù */}
      <PatientFilterPanel
        id={filtersId}
        open={filtersOpen && headShown}
        resetKey={filtersReset}
        filters={filters}
        onChange={(change) => props.onFiltersChange({ ...filters, ...change })}
        onClose={closeFilters}
      />
      {tags.length > 0 && (
        <div className="filter-tags" role="group" aria-label="Filtri accesi">
          {tags.map((t) => (
            <button key={t.id} type="button" className="chip on" aria-label={`Togli il filtro: ${t.label}`} onClick={() => removeFilters(t.off)}>
              {t.label} <span aria-hidden="true">✕</span>
            </button>
          ))}
          {tags.length > 1 && (
            <button type="button" className="button quiet small" onClick={() => removeFilters(NO_FILTERS)}>
              Togli tutti
            </button>
          )}
        </div>
      )}
      {!browsing && listing && loaded && total === 0 && error === null && (
        <div className="empty">
          <p>Nessun paziente corrisponde {query.trim() ? `ai filtri e a “${query.trim()}”` : "ai filtri"}.</p>
        </div>
      )}
      {browsing && loaded && total === 0 && error === null && (
        <div className="empty">
          <p>Non ci sono ancora schede di pazienti.</p>
          <button type="button" className="button primary" onClick={props.onNew}>
            Crea la prima scheda
          </button>
        </div>
      )}

      <ul
        className="results"
        id={listId}
        role="listbox"
        aria-label={browsing ? "Tutti i pazienti" : "Pazienti trovati"}
      >
        {rows.map((p, i) => {
          const detail = rowDetail(p, sort, listing);
          return (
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
                {formatBirth(p.birthDate)}
              </span>
              {detail && <span className="result-extra">{detail}</span>}
              <ClinicalSummaryLine summary={p.summary} variant="list" />
            </li>
          );
        })}
      </ul>
      {!listing && moreHits && (
        <p className="hint more">
          Ci sono altri pazienti che corrispondono: aggiungi lettere del nome o del cognome, oppure cerca per codice fiscale.
        </p>
      )}
      {listing && list.length < total && (
        <div className="more">
          <button type="button" className="button" onClick={loadMore} disabled={loadingMore}>
            {loadingMore && <span className="spinner" aria-hidden="true" />}
            Mostra altri ({(total - list.length).toLocaleString("it-IT")})
          </button>
        </div>
      )}
    </section>
  );
}
