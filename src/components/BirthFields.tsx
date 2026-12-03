import { useEffect, useState } from "react";
import { loadComuni, PLACE_CODE, searchComuni, type Comune } from "../fiscalCode";

export type Sex = "" | "M" | "F";

/** Luogo di nascita: nome da leggere ("Roma (RM)") e codice catastale (`H501`). */
export interface BirthPlace {
  name: string;
  code: string;
}

/**
 * Sesso e luogo di nascita nel modulo del paziente: facoltativi, restano nella scheda e
 * servono a calcolare il codice fiscale. Il comune si sceglie dall'elenco ISTAT; per gli stati
 * esteri (e i comuni soppressi) si scrivono nome e codice catastale.
 */
export function BirthFields(props: {
  sex: Sex;
  onSex: (s: Sex) => void;
  place: BirthPlace;
  onPlace: (p: BirthPlace) => void;
  /** Errore sul codice catastale (scritto a mano, per l'estero), dal modulo. */
  codeError?: string | null;
}) {
  const { place } = props;
  const [abroad, setAbroad] = useState(() => place.code.toUpperCase().startsWith("Z"));
  const [comuni, setComuni] = useState<Comune[] | null>(null);
  const [loadError, setLoadError] = useState(false);
  const [query, setQuery] = useState("");

  useEffect(() => {
    loadComuni().then(setComuni, () => setLoadError(true));
  }, []);

  const chosen = !abroad && place.code !== "";
  const suggestions = comuni && !chosen ? searchComuni(comuni, query) : [];

  function switchTo(a: boolean) {
    if (a === abroad) return;
    setAbroad(a);
    setQuery("");
    props.onPlace({ name: "", code: "" });
  }

  return (
    <>
      <fieldset className="field birth-sex">
        <legend>
          Sesso <span className="optional">(facoltativo)</span>
        </legend>
        <div className="chips">
          {(
            [
              ["M", "Maschio"],
              ["F", "Femmina"],
            ] as const
          ).map(([v, label]) => (
            <label key={v} className={props.sex === v ? "chip on" : "chip"}>
              <input
                type="radio"
                name="pf-sex"
                checked={props.sex === v}
                onChange={() => props.onSex(v)}
                // di nuovo sulla scelta fatta: la toglie (il campo è facoltativo)
                onClick={() => props.sex === v && props.onSex("")}
              />
              {label}
            </label>
          ))}
        </div>
      </fieldset>

      <fieldset className="field wide birth-place">
        <legend>
          Luogo di nascita <span className="optional">(facoltativo)</span>
        </legend>
        <div className="chips">
          <label className={!abroad ? "chip on" : "chip"}>
            <input type="radio" name="pf-where" checked={!abroad} onChange={() => switchTo(false)} />
            In Italia
          </label>
          <label className={abroad ? "chip on" : "chip"}>
            <input type="radio" name="pf-where" checked={abroad} onChange={() => switchTo(true)} />
            All'estero o comune soppresso
          </label>
        </div>

        {chosen && (
          <p className="cf-chosen">
            <strong>{place.name || "Comune"}</strong> <span className="mono-ish">{place.code}</span>{" "}
            <button type="button" className="button quiet small" onClick={() => props.onPlace({ name: "", code: "" })}>
              Cambia
            </button>
          </p>
        )}

        {!abroad && !chosen && (
          <div className="birth-search">
            <label htmlFor="pf-comune" className="visually-hidden">
              Comune di nascita
            </label>
            <input
              id="pf-comune"
              type="text"
              autoComplete="off"
              spellCheck={false}
              value={query}
              placeholder={comuni ? "Comune di nascita: scrivi le prime lettere" : "Caricamento dell'elenco dei comuni…"}
              disabled={!comuni}
              onChange={(e) => setQuery(e.target.value)}
            />
            {loadError && (
              <p className="field-error">Elenco dei comuni non disponibile: scegli "All'estero o comune soppresso" e scrivi il codice.</p>
            )}
            {suggestions.length > 0 && (
              <ul className="cf-suggestions" aria-label="Comuni trovati">
                {suggestions.map((c) => (
                  <li key={c.code}>
                    <button
                      type="button"
                      onClick={() => {
                        props.onPlace({ name: `${c.name} (${c.province})`, code: c.code });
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
              <p className="hint">Nessun comune trovato. Se il comune non esiste più, scegli "All'estero o comune soppresso".</p>
            )}
          </div>
        )}

        {abroad && (
          <div className="birth-abroad">
            <div className="field">
              <label htmlFor="pf-place">Stato o comune</label>
              <input
                id="pf-place"
                type="text"
                autoComplete="off"
                maxLength={100}
                value={place.name}
                placeholder="Germania"
                onChange={(e) => props.onPlace({ ...place, name: e.target.value })}
              />
            </div>
            <div className="field">
              <label htmlFor="pf-place-code">Codice catastale</label>
              <input
                id="pf-place-code"
                type="text"
                className="mono-ish cf-code"
                autoComplete="off"
                spellCheck={false}
                maxLength={4}
                value={place.code}
                placeholder="Z112"
                onChange={(e) => props.onPlace({ ...place, code: e.target.value.toUpperCase().trim() })}
                aria-invalid={props.codeError || (place.code.length === 4 && !PLACE_CODE.test(place.code)) ? true : undefined}
                aria-describedby={props.codeError ? "pf-place-code-error" : undefined}
              />
              {props.codeError && (
                <p className="field-error" id="pf-place-code-error">
                  {props.codeError}
                </p>
              )}
            </div>
            <p className="hint wide">
              Una lettera e tre cifre; per gli stati esteri inizia con Z. Si legge nei caratteri 12–15 del codice fiscale di chi è
              nato nello stesso posto.
            </p>
          </div>
        )}
      </fieldset>
    </>
  );
}
