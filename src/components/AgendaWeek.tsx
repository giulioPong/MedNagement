import { type CSSProperties, useEffect, useState } from "react";
import { DEFAULT_DURATION, formatDay, formatShortDay, formatTime, isBusy, isOpen, layoutDay, STATUS_LABELS, weekSpan } from "../agenda";
import type { Appointment, OpeningHours } from "../api/types";

const SLOT = 30; // ogni casella da cliccare è mezz'ora

/** Minuti dalla mezzanotte, aggiornati ogni minuto: la riga rossa di adesso. */
function useNowMin(): number {
  const read = () => new Date().getHours() * 60 + new Date().getMinutes();
  const [now, setNow] = useState(read);
  useEffect(() => {
    const t = setInterval(() => setNow(read()), 60_000);
    return () => clearInterval(t);
  }, []);
  return now;
}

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
 * La settimana in sette colonne, con l'altezza proporzionale alla durata. Le caselle vuote si
 * cliccano per fissare; da tastiera c'è "Nuovo appuntamento", o il giorno con i suoi spazi liberi.
 */
export function AgendaWeek(props: {
  days: string[];
  list: Appointment[];
  hours: OpeningHours;
  today: string;
  onDay: (day: string) => void;
  onOpen: (a: Appointment) => void;
  onFree: (day: string, startMin: number, durationMin: number) => void;
}) {
  const { hours } = props;
  const now = useNowMin();
  const { start, end } = weekSpan(props.list, hours);
  const slots = Array.from({ length: (end - start) / SLOT }, (_, i) => start + i * SLOT);
  const at = (min: number, height?: number): CSSProperties => ({
    top: `calc(var(--ora) * ${(min - start) / 60})`,
    ...(height !== undefined && { height: `calc(var(--ora) * ${height / 60})` }),
  });

  return (
    <div className="week" role="group" aria-label="Settimana">
      <div className="week-grid">
        <div className="week-corner" />
        {props.days.map((d) => (
          <button
            key={d}
            type="button"
            className={`week-day${d === props.today ? " today" : ""}`}
            aria-label={`Apri ${formatDay(d)}`}
            aria-current={d === props.today ? "date" : undefined}
            onClick={() => props.onDay(d)}
          >
            <span className="week-day-name">{formatShortDay(d)}</span>
            <span className="week-day-number">{Number(d.slice(8))}</span>
          </button>
        ))}
        <div className="week-hours" aria-hidden="true">
          {slots.filter((m) => m % 60 === 0 && m > start).map((m) => (
            <span key={m} style={at(m)}>
              {formatTime(m)}
            </span>
          ))}
        </div>
        {props.days.map((d) => {
          const list = props.list.filter((a) => a.day === d);
          return (
            <div key={d} className="week-column">
              {slots.map((m) => (
                <button
                  key={m}
                  type="button"
                  tabIndex={-1}
                  className={`week-slot${isOpen(hours, m) ? "" : " closed"}`}
                  aria-label={`Fissa ${formatDay(d)}, ${formatTime(m)}`}
                  title={`Fissa alle ${formatTime(freeAt(list, m).startMin)}`}
                  onClick={() => {
                    const free = freeAt(list, m);
                    props.onFree(d, free.startMin, free.durationMin);
                  }}
                />
              ))}
              {layoutDay(list).map(({ appointment: a, lane, lanes }) => {
                const time = `${formatTime(a.startMin)}–${formatTime(a.startMin + a.durationMin)}`;
                const text = [time, a.name, a.reason, a.status !== "fissato" && STATUS_LABELS[a.status]].filter(Boolean).join(" · ");
                return (
                  <button
                    key={a.id}
                    type="button"
                    className={`week-event ${a.status}${a.durationMin < SLOT ? " short" : ""}`}
                    style={{ ...at(a.startMin, a.durationMin), left: `${(lane / lanes) * 100}%`, width: `${100 / lanes}%` }}
                    title={text}
                    aria-label={`${formatDay(d)}, ${text}`}
                    onClick={() => props.onOpen(a)}
                  >
                    <span className="week-event-name">{a.name}</span>
                    <span className="week-event-time">{a.durationMin < SLOT ? formatTime(a.startMin) : time}</span>
                    {a.reason && <span className="week-event-reason">{a.reason}</span>}
                  </button>
                );
              })}
              {d === props.today && now >= start && now <= end && <div className="week-now" style={at(now)} aria-hidden="true" />}
            </div>
          );
        })}
      </div>
    </div>
  );
}
