import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { autoSlash, isoToItalian, parseItalianDate } from "../dates";
import { Calendar } from "./Calendar";

/**
 * Data scritta di fila da tastiera (`12/05/1980`) o scelta dal calendario, che si apre cliccando
 * il campo o con freccia giù e non toglie il cursore a chi scrive. Accetta anche `-` e `.` come separatori; la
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
  /** Mentre il modulo si salva: si legge, non si scrive. */
  readOnly?: boolean;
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

  const [open, setOpen] = useState<false | "mouse" | "keyboard">(false);
  const input = useRef<HTMLInputElement>(null);
  const popup = useRef<HTMLDivElement>(null);

  // sopra a tutto (anche alle finestre, che altrimenti lo taglierebbero), sotto al campo se ci sta
  useLayoutEffect(() => {
    const p = popup.current;
    if (!open || !p || !input.current) return;
    p.showPopover();
    const r = input.current.getBoundingClientRect();
    const below = r.bottom + 4 + p.offsetHeight <= window.innerHeight;
    p.style.top = `${Math.max(4, below ? r.bottom + 4 : r.top - 4 - p.offsetHeight)}px`;
    p.style.left = `${Math.max(4, Math.min(r.left, document.documentElement.clientWidth - p.offsetWidth - 4))}px`;
  }, [open]);

  // scorrendo o ridimensionando resterebbe staccato dal campo
  useEffect(() => {
    if (!open) return;
    const close = () => setOpen(false);
    window.addEventListener("scroll", close, true);
    window.addEventListener("resize", close);
    return () => {
      window.removeEventListener("scroll", close, true);
      window.removeEventListener("resize", close);
    };
  }, [open]);

  function pick(iso: string) {
    setText(isoToItalian(iso));
    setOpen(false);
    input.current?.focus();
    props.onChange(iso);
  }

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
      <div
        className="date-box"
        onBlur={(e) => {
          if (!e.currentTarget.contains(e.relatedTarget)) setOpen(false);
        }}
        onKeyDown={(e) => {
          if (e.key !== "Escape" || !open) return;
          e.preventDefault(); // chiude il calendario, non la finestra che lo contiene
          e.stopPropagation();
          setOpen(false);
          input.current?.focus();
        }}
      >
        <input
          ref={input}
          id={props.id}
          type="text"
          inputMode="numeric"
          autoComplete="off"
          spellCheck={false}
          placeholder="gg/mm/aaaa"
          maxLength={10}
          value={text}
          readOnly={props.readOnly}
          onChange={(e) => change(e.target.value)}
          onClick={() => !props.readOnly && setOpen("mouse")}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown" && !props.readOnly) {
              e.preventDefault();
              setOpen("keyboard"); // anche se era già aperto: il cursore passa sul giorno
            } else if (e.key === "Tab" || e.key === "Enter") setOpen(false);
          }}
          onBlur={() => setTouched(true)}
          aria-invalid={error ? true : undefined}
          aria-describedby={error ? errorId : undefined}
          className="date-text"
        />
        {/* fuori dal giro di Tab: da tastiera c'è freccia giù, e chi scrive non ha una tappa in più */}
        <button
          type="button"
          className="date-open"
          tabIndex={-1}
          disabled={props.readOnly}
          aria-label="Apri il calendario"
          title="Apri il calendario"
          aria-expanded={open !== false}
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => {
            input.current?.focus();
            setOpen((o) => (o ? false : "mouse"));
          }}
        >
          <svg viewBox="0 0 20 20" aria-hidden="true">
            <rect x="3" y="4.5" width="14" height="12.5" rx="2" />
            <path d="M3 8.5h14M7 2.5v3.5M13 2.5v3.5" />
          </svg>
        </button>
        {open && (
          <div
            ref={popup}
            popover="manual"
            className="calendar"
            role="group"
            aria-label="Calendario"
            // il cursore resta nel campo; gli elenchi di mese e anno invece devono prenderlo
            onMouseDown={(e) => !(e.target instanceof HTMLSelectElement) && e.preventDefault()}
          >
            <Calendar value={check?.ok ? check.iso : ""} allowFuture={props.allowFuture} focusDay={open === "keyboard"} onPick={pick} />
          </div>
        )}
      </div>
      {error && (
        <p className="field-error" id={errorId}>
          {error}
        </p>
      )}
    </div>
  );
}
