import { useState } from "react";
import { formatTime, parseTime } from "../agenda";

/** Orario scritto da tastiera: `9`, `930`, `9.30` o `09:30`. Al genitore arrivano i minuti, o `null`. */
export function TimeField(props: { id: string; label: string; value: number; onChange: (min: number | null) => void }) {
  const [text, setText] = useState(() => formatTime(props.value));
  const [touched, setTouched] = useState(false);
  const bad = touched && parseTime(text) === null;
  return (
    <div className="field time-field">
      <label htmlFor={props.id}>{props.label}</label>
      <input
        id={props.id}
        type="text"
        inputMode="numeric"
        autoComplete="off"
        placeholder="09:30"
        maxLength={5}
        value={text}
        onChange={(e) => {
          setText(e.target.value);
          props.onChange(parseTime(e.target.value));
        }}
        onBlur={() => {
          setTouched(true);
          const min = parseTime(text);
          if (min !== null) setText(formatTime(min));
        }}
        aria-invalid={bad || undefined}
        aria-describedby={bad ? `${props.id}-error` : undefined}
      />
      {bad && (
        <p className="field-error" id={`${props.id}-error`}>
          Orario non valido (es. 09:30).
        </p>
      )}
    </div>
  );
}
