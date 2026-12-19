import { type CSSProperties, useEffect, useRef } from "react";
import { DEFAULT_DURATION, formatDay, formatRange, formatShortDay, formatTime, isBusy, isOpen, layoutDay, STATUS_LABELS, weekSpan } from "../agenda";
import type { Appointment, OpeningHours } from "../api/types";
import { useNowMin } from "../useNowMin";

const SLOT = 30; // ogni casella da cliccare è mezz'ora

/** Dove parte e quanto dura un appuntamento fissato da una casella: si appoggia a quelli vicini. */
function freeAt(list: Appointment[], slot: number): { startMin: number; durationMin: number } {
  const busy = list.filter(isBusy).sort((a, b) => a.startMin - b.startMin);
  let startMin = slot;
  for (const a of busy) {
    const end = a.startMin + a.durationMin;
    if (a.startMin <= startMin && end > startMin && end < slot + SLOT) startMin = end;
  }
  const next = busy.find((a) => a.startMin > startMin);
  const room = next ? next.startMin - startMin : DEFAULT_DURATION;
  return { startMin, durationMin: room >= 15 ? Math.min(DEFAULT_DURATION, room) : DEFAULT_DURATION };
}

/**
 * Un giorno o una settimana a colonne, con l'altezza proporzionale alla durata. Le caselle vuote
 * si cliccano per fissare; da tastiera ci sono gli spazi liberi accanto al giorno.
 */
export function AgendaGrid(props: {
  days: string[];
  list: Appointment[];
  hours: OpeningHours;
  today: string;
  /** Appuntamento mostrato accanto. */
  selected?: string;
  onDay: (day: string) => void;
  onOpen: (a: Appointment) => void;
  onFree: (day: string, startMin: number, durationMin: number) => void;
}) {
  const { hours, days } = props;
  const single = days.length === 1;
  const box = useRef<HTMLDivElement>(null);
  const now = useNowMin();
  const { start, end } = weekSpan(props.list, hours);
  const slots = Array.from({ length: (end - start) / SLOT }, (_, i) => start + i * SLOT);
  const at = (min: number, height?: number): CSSProperties => ({
    top: `calc(var(--ora) * ${(min - start) / 60})`,
    ...(height !== undefined && { height: `calc(var(--ora) * ${height / 60})` }),
  });

  // oggi si parte da adesso, con un'ora di margine sopra
  useEffect(() => {
    const b = box.current;
    if (b && days.includes(props.today)) b.scrollTop = ((now - 60 - start) / (end - start)) * b.scrollHeight;
  }, [days.join(" ")]);

  return (
    <div className={`cal${single ? " single" : ""}`} ref={box} role="group" aria-label={single ? "Giorno" : "Settimana"}>
      <div className="cal-grid" style={{ "--giorni": days.length } as CSSProperties}>
        {!single && <div className="cal-corner" />}
        {!single && days.map((d) => (
          <button
            key={d}
            type="button"
            className={`cal-day${d === props.today ? " today" : ""}`}
            aria-label={`Apri ${formatDay(d)}`}
            aria-current={d === props.today ? "date" : undefined}
            onClick={() => props.onDay(d)}
          >
            <span className="cal-day-name">{formatShortDay(d)}</span>
            <span className="cal-day-number">{Number(d.slice(8))}</span>
          </button>
        ))}
        <div className="cal-hours" aria-hidden="true">
          {slots.filter((m) => m % 60 === 0).map((m) => (
            <span key={m} className={m === start ? "first" : undefined} style={at(m)}>
              {formatTime(m)}
            </span>
          ))}
        </div>
        {days.map((d) => {
          const list = props.list.filter((a) => a.day === d);
          return (
            <div key={d} className="cal-column">
              {slots.map((m) => (
                <button
                  key={m}
                  type="button"
                  tabIndex={-1}
                  className={`cal-slot${isOpen(hours, m) ? "" : " closed"}`}
                  aria-label={`Fissa ${formatDay(d)}, ${formatTime(m)}`}
                  title={`Fissa alle ${formatTime(freeAt(list, m).startMin)}`}
                  onClick={() => {
                    const free = freeAt(list, m);
                    props.onFree(d, free.startMin, free.durationMin);
                  }}
                />
              ))}
              {layoutDay(list).map(({ appointment: a, lane, lanes }) => {
                const time = formatRange(a);
                const text = [time, a.name, a.reason, a.status !== "fissato" && STATUS_LABELS[a.status]].filter(Boolean).join(" · ");
                return (
                  <button
                    key={a.id}
                    type="button"
                    className={`cal-event ${a.status}${a.durationMin < SLOT ? " short" : ""}${a.id === props.selected ? " selected" : ""}`}
                    aria-current={a.id === props.selected || undefined}
                    style={{ ...at(a.startMin, a.durationMin), left: `${(lane / lanes) * 100}%`, width: `${100 / lanes}%` }}
                    title={text}
                    aria-label={`${formatDay(d)}, ${text}`}
                    onClick={() => props.onOpen(a)}
                  >
                    <span className="cal-event-name">{a.name}</span>
                    <span className="cal-event-time">{a.durationMin < SLOT ? formatTime(a.startMin) : time}</span>
                    {/* sotto i tre quarti d'ora la terza riga non ci sta */}
                    {a.reason && (single || a.durationMin >= 45) && <span className="cal-event-reason">{a.reason}</span>}
                    {single && a.allergies && <span className="status-tag allergy">Allergie</span>}
                    {single && a.status !== "fissato" && <span className={`status-tag ${a.status}`}>{STATUS_LABELS[a.status]}</span>}
                  </button>
                );
              })}
              {d === props.today && now >= start && now <= end && <div className="cal-now" style={at(now)} aria-hidden="true" />}
            </div>
          );
        })}
      </div>
    </div>
  );
}
