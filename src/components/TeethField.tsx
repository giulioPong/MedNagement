import { useState } from "react";
import { formatTeeth, parseTeeth } from "../teeth";

/**
 * Denti scritti a mano in numerazione FDI ("36, 37"). Al genitore arriva l'elenco (vuoto se
 * il campo è vuoto) oppure `null` se c'è un numero che non è un dente.
 */
export function TeethField(props: { id: string; label?: string; value: number[]; onChange: (teeth: number[] | null) => void; disabled?: boolean }) {
  const [text, setText] = useState(() => formatTeeth(props.value));
  const check = parseTeeth(text);
  const errorId = `${props.id}-error`;
  return (
    <div className="field teeth-field">
      <label htmlFor={props.id}>
        {props.label ?? "Denti"} <span className="optional">(facoltativi, es. 36, 37)</span>
      </label>
      <input
        id={props.id}
        type="text"
        inputMode="numeric"
        autoComplete="off"
        spellCheck={false}
        maxLength={120}
        value={text}
        disabled={props.disabled}
        placeholder="36, 37"
        aria-invalid={!check.ok ? true : undefined}
        aria-describedby={!check.ok ? errorId : undefined}
        onChange={(e) => {
          setText(e.target.value);
          const r = parseTeeth(e.target.value);
          props.onChange(r.ok ? r.teeth : null);
        }}
      />
      {!check.ok && (
        <p className="field-error" id={errorId}>
          {check.error}
        </p>
      )}
    </div>
  );
}
