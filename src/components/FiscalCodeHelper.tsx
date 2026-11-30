import { useEffect, useState } from "react";
import { computeFiscalCode, loadComuni, missingForFiscalCode, PLACE_CODE, searchComuni, type Comune } from "../fiscalCode";

/**
 * Calcolo del codice fiscale dentro il modulo del paziente. Cognome, nome e data di nascita
 * arrivano dal modulo; qui si chiedono quelli che mancano: sesso e comune (o stato estero)
 * di nascita. Il risultato va nel campo e va controllato sulla tessera sanitaria.
 */
export function FiscalCodeHelper(props: {
  lastName: string;
  firstName: string;
  /** ISO, `""` o `null` (data non valida) come nel modulo. */
  birthDate: string | null;
  onUse: (code: string) => void;
  onClose: () => void;
}) {
  const [sex, setSex] = useState<"M" | "F" | null>(null);
  const [abroad, setAbroad] = useState(false);
  const [comuni, setComuni] = useState<Comune[] | null>(null);
  const [query, setQuery] = useState("");
  const [place, setPlace] = useState<Comune | null>(null);
  const [manualCode, setManualCode] = useState("");
  const [loadError, setLoadError] = useState(false);

  useEffect(() => {
    loadComuni().then(setComuni, () => setLoadError(true));
  }, []);

  const placeCode = abroad ? manualCode.trim().toUpperCase() : (place?.code ?? "");
  const missing = missingForFiscalCode({
    lastName: props.lastName,
    firstName: props.firstName,
    birthDate: props.birthDate ?? "",
    sex: sex ?? undefined,
    placeCode,
  });
  const suggestions = comuni && !place ? searchComuni(comuni, query) : [];

  function use() {
    if (missing.length > 0 || !sex) return;
    props.onUse(
      computeFiscalCode({ lastName: props.lastName, firstName: props.firstName, birthDate: props.birthDate!, sex, placeCode }),
    );
  }

  return (
    <div className="cf-helper" role="group" aria-labelledby="cf-helper-title">
      <h3 id="cf-helper-title">Calcola il codice fiscale</h3>
      <p className="hint">Usa cognome, nome e data di nascita scritti sopra. Servono anche:</p>

      <fieldset className="cf-sex">
        <legend>Sesso</legend>
        {(
          [
            ["M", "Maschio"],
            ["F", "Femmina"],
          ] as const
        ).map(([v, label]) => (
          <label key={v} className={sex === v ? "chip on" : "chip"}>
            <input type="radio" name="cf-sex" checked={sex === v} onChange={() => setSex(v)} />
            {label}
          </label>
        ))}
      </fieldset>

      <fieldset className="cf-place">
        <legend>Luogo di nascita</legend>
        <div className="cf-where">
          <label className={!abroad ? "chip on" : "chip"}>
            <input type="radio" name="cf-where" checked={!abroad} onChange={() => setAbroad(false)} />
            In Italia
          </label>
          <label className={abroad ? "chip on" : "chip"}>
            <input type="radio" name="cf-where" checked={abroad} onChange={() => setAbroad(true)} />
            All'estero o comune soppresso
          </label>
        </div>

        {!abroad &&
          (place ? (
            <p className="cf-chosen">
              <strong>
                {place.name} ({place.province})
              </strong>{" "}
              <span className="mono-ish">{place.code}</span>{" "}
              <button type="button" className="button quiet small" onClick={() => setPlace(null)}>
                Cambia
              </button>
            </p>
          ) : (
            <div className="field">
              <label htmlFor="cf-comune">Comune di nascita</label>
              <input
                id="cf-comune"
                type="text"
                autoComplete="off"
                spellCheck={false}
                value={query}
                placeholder={comuni ? "Scrivi le prime lettere del comune" : "Caricamento dell'elenco dei comuni…"}
                disabled={!comuni}
                onChange={(e) => setQuery(e.target.value)}
              />
              {loadError && <p className="field-error">Elenco dei comuni non disponibile: scegli "All'estero o comune soppresso" e scrivi il codice.</p>}
              {suggestions.length > 0 && (
                <ul className="cf-suggestions" aria-label="Comuni trovati">
                  {suggestions.map((c) => (
                    <li key={c.code}>
                      <button
                        type="button"
                        onClick={() => {
                          setPlace(c);
                          setQuery("");
                        }}
                      >
                        {c.name} <span className="cf-prov">({c.province})</span>
                      </button>
                    </li>
                  ))}
                </ul>
              )}
              {comuni && query.trim().length >= 2 && suggestions.length === 0 && (
                <p className="hint">Nessun comune trovato. Se il comune non esiste più, usa "All'estero o comune soppresso".</p>
              )}
            </div>
          ))}

        {abroad && (
          <div className="field">
            <label htmlFor="cf-code">Codice catastale dello stato estero o del comune</label>
            <input
              id="cf-code"
              type="text"
              className="mono-ish cf-code"
              autoComplete="off"
              spellCheck={false}
              maxLength={4}
              value={manualCode}
              placeholder="Z000"
              onChange={(e) => setManualCode(e.target.value.toUpperCase())}
              aria-invalid={manualCode.length === 4 && !PLACE_CODE.test(manualCode) ? true : undefined}
            />
            <p className="hint">Una lettera e tre cifre: per gli stati esteri inizia con Z. Si trova nei caratteri 12–15 del codice di chi è nato nello stesso posto.</p>
          </div>
        )}
      </fieldset>

      {missing.length > 0 && (
        <p className="hint cf-missing">
          Mancano: <strong>{missing.join(", ")}</strong>.
        </p>
      )}
      <p className="hint">Controlla sempre il risultato sulla tessera sanitaria: in rari casi l'Agenzia delle Entrate assegna un codice diverso.</p>
      <div className="row">
        <button type="button" className="button primary" onClick={use} disabled={missing.length > 0}>
          Inserisci il codice
        </button>
        <button type="button" className="button quiet" onClick={props.onClose}>
          Chiudi
        </button>
      </div>
    </div>
  );
}
