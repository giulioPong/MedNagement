import { useState } from "react";
import { autoSlash, isoToItalian, parseItalianDate } from "../dates";

/**
 * Data scritta di fila da tastiera (`12/05/1980`), al posto del selettore nativo della
 * WebView, scomodo per date di 40–60 anni fa. Accetta anche `-` e `.` come separatori; la
 * `/` si aggiunge da sola mentre si scrive. Al genitore arriva solo ISO (`1980-05-12`):
 * `""` se il campo è vuoto, `null` se il testo non è una data valida.
 */
export function DateField(props: {
  id: string;
  label: string;
  value: string;
  onChange: (iso: string | null) => void;
  allowFuture?: boolean;
  optional?: boolean;
  /** Mostra l'errore anche senza aver lasciato il campo (es. dopo un invio). */
  showError?: boolean;
  /** Errore deciso dal modulo (es. data obbligatoria mancante), se il campo non ne ha uno suo. */
  error?: string | null;
}) {
  const [text, setText] = useState(() => isoToItalian(props.value));
  const [touched, setTouched] = useState(false);
  const check = text.trim() === "" ? null : parseItalianDate(text, { allowFuture: props.allowFuture });
  const error = (check && !check.ok && (touched || props.showError) ? check.error : null) ?? props.error ?? null;
  const errorId = `${props.id}-error`;

  function change(next: string) {
    const value = autoSlash(text, next);
    setText(value);
    if (value.trim() === "") return props.onChange("");
    const r = parseItalianDate(value, { allowFuture: props.allowFuture });
    props.onChange(r.ok ? r.iso : null);
  }

  return (
    <div className="field">
      <label htmlFor={props.id}>
        {props.label} {props.optional && <span className="optional">(facoltativo)</span>}
      </label>
      <input
        id={props.id}
        type="text"
        inputMode="numeric"
        autoComplete="off"
        spellCheck={false}
        placeholder="gg/mm/aaaa"
        maxLength={10}
        value={text}
        onChange={(e) => change(e.target.value)}
        onBlur={() => setTouched(true)}
        aria-invalid={error ? true : undefined}
        aria-describedby={error ? errorId : undefined}
        className="date-text"
      />
      {error && (
        <p className="field-error" id={errorId}>
          {error}
        </p>
      )}
    </div>
  );
}
