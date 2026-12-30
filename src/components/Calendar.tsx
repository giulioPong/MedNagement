import { type KeyboardEvent, useEffect, useRef, useState } from "react";
import { addDays, formatDay, weekOf } from "../agenda";
import { MIN_YEAR, todayIso } from "../dates";

const MONTHS = ["gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre"];
const WEEKDAYS = ["lu", "ma", "me", "gi", "ve", "sa", "do"];
const FUTURE_YEARS = 10;

/** `iso` spostata di `n` mesi; il 31 diventa l'ultimo giorno se il mese è più corto. */
function addMonths(iso: string, n: number): string {
  const [y, m, d] = iso.split("-").map(Number);
  const last = new Date(Date.UTC(y, m + n, 0)).getUTCDate();
  return new Date(Date.UTC(y, m - 1 + n, Math.min(d, last))).toISOString().slice(0, 10);
}

/**
 * Un mese da cliccare. `value` è la data nel campo (vuota se manca): scrivendone una, il mese la
 * segue. Da tastiera: frecce per i giorni, Pagina su/giù per i mesi, Invio per scegliere.
 */
export function Calendar(props: { value: string; allowFuture?: boolean; focusDay: boolean; onPick: (iso: string) => void }) {
  const today = todayIso();
  const min = `${MIN_YEAR}-01-01`;
  const max = props.allowFuture ? `${Number(today.slice(0, 4)) + FUTURE_YEARS}-12-31` : today;
  const clamp = (iso: string) => (iso < min ? min : iso > max ? max : iso);

  const [cursor, setCursor] = useState(() => clamp(props.value || today)); // il giorno raggiunto con le frecce
  const grid = useRef<HTMLDivElement>(null);
  const moved = useRef(false);

  useEffect(() => {
    if (props.value) setCursor(clamp(props.value));
    // solo quando cambia la data: i limiti dipendono da oggi
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [props.value]);
  useEffect(() => {
    if (props.focusDay) grid.current?.querySelector<HTMLButtonElement>('[tabindex="0"]')?.focus();
  }, [props.focusDay]);
  useEffect(() => {
    if (!moved.current) return;
    moved.current = false;
    grid.current?.querySelector<HTMLButtonElement>('[tabindex="0"]')?.focus();
  });

  const [year, month] = cursor.split("-").map(Number);
  const first = weekOf(`${cursor.slice(0, 7)}-01`)[0];
  const days = Array.from({ length: 42 }, (_, i) => addDays(first, i));
  const years = Array.from({ length: Number(max.slice(0, 4)) - MIN_YEAR + 1 }, (_, i) => MIN_YEAR + i);
  const goMonths = (n: number) => setCursor((c) => clamp(addMonths(c, n)));

  function onKeyDown(e: KeyboardEvent) {
    const next = {
      ArrowLeft: () => addDays(cursor, -1),
      ArrowRight: () => addDays(cursor, 1),
      ArrowUp: () => addDays(cursor, -7),
      ArrowDown: () => addDays(cursor, 7),
      PageUp: () => addMonths(cursor, -1),
      PageDown: () => addMonths(cursor, 1),
    }[e.key];
    if (!next) return;
    e.preventDefault();
    moved.current = true;
    setCursor(clamp(next()));
  }

  return (
    <>
      <div className="calendar-head">
        <button type="button" className="calendar-step" aria-label="Mese prima" disabled={cursor.slice(0, 7) <= min.slice(0, 7)} onClick={() => goMonths(-1)}>
          ‹
        </button>
        <select aria-label="Mese" value={month} onChange={(e) => goMonths(Number(e.target.value) - month)}>
          {MONTHS.map((m, i) => (
            <option key={m} value={i + 1} disabled={`${cursor.slice(0, 5)}${String(i + 1).padStart(2, "0")}` > max.slice(0, 7)}>
              {m}
            </option>
          ))}
        </select>
        <select aria-label="Anno" value={year} onChange={(e) => goMonths((Number(e.target.value) - year) * 12)}>
          {years.map((y) => (
            <option key={y}>{y}</option>
          ))}
        </select>
        <button type="button" className="calendar-step" aria-label="Mese dopo" disabled={cursor.slice(0, 7) >= max.slice(0, 7)} onClick={() => goMonths(1)}>
          ›
        </button>
      </div>
      <div className="calendar-grid" ref={grid} onKeyDown={onKeyDown}>
        {WEEKDAYS.map((d) => (
          <span key={d} className="calendar-weekday" aria-hidden="true">
            {d}
          </span>
        ))}
        {days.map((d) => (
          <button
            key={d}
            type="button"
            className={`calendar-day${d.slice(0, 7) === cursor.slice(0, 7) ? "" : " other"}${d === today ? " today" : ""}`}
            tabIndex={d === cursor ? 0 : -1}
            aria-label={formatDay(d)}
            aria-pressed={d === props.value}
            disabled={d < min || d > max}
            onClick={() => props.onPick(d)}
          >
            {Number(d.slice(8))}
          </button>
        ))}
      </div>
      <button type="button" className="button quiet small calendar-today" onClick={() => props.onPick(today)}>
        Oggi
      </button>
    </>
  );
}
