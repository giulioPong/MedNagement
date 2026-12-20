import { useEffect, useRef, useState } from "react";
import { addDays, formatDuration, formatRange, formatTime, freeFrom, freeSlots, isBusy, STATUS_LABELS } from "../agenda";
import { api } from "../api/commands";
import type { Appointment, OpeningHours } from "../api/types";
import { todayIso } from "../dates";
import { plural } from "../format";
import { usePhoneUpdates } from "../session/PhoneContext";
import { useNowMin } from "../useNowMin";
import { PatientIdentity } from "./PatientIdentity";

/** "La giornata" nella pagina iniziale: chi tocca adesso, a che punto si è e tutti gli impegni di oggi. */
export function TodayCard(props: { onAgenda: () => void; onOpenPatient?: (id: string) => void }) {
  const [data, setData] = useState<{ today: Appointment[]; tomorrow: Appointment[]; hours: OpeningHours } | null>(null);
  const now = useNowMin();
  const phoneUpdates = usePhoneUpdates();
  const list = useRef<HTMLOListElement>(null);

  useEffect(() => {
    let current = true;
    const day = todayIso();
    Promise.all([api.listAppointments(day), api.listAppointments(addDays(day, 1)), api.getPreferences()]).then(
      ([today, tomorrow, p]) => current && setData({ today, tomorrow: tomorrow.filter(isBusy), hours: p.openingHours }),
      () => {}, // l'errore lo mostra l'agenda
    );
    return () => {
      current = false;
    };
  }, [phoneUpdates]);

  // con molti impegni l'elenco parte dal prossimo, con quello prima ancora in vista
  useEffect(() => {
    const row = list.current?.querySelector<HTMLElement>(".next");
    if (row) list.current!.scrollTop = row.offsetTop - row.offsetHeight;
  }, [data]);

  if (!data) return null;
  const { today, tomorrow, hours } = data;
  const day = todayIso();
  const busy = today.filter(isBusy);
  const ended = (a: Appointment) => a.startMin + a.durationMin <= now;
  const todo = today.filter((a) => a.status === "fissato" && !ended(a));
  const next = todo[0];
  const unresolved = today.filter((a) => a.status === "fissato" && ended(a)).length;
  const done = today.filter((a) => a.status === "completato").length;
  const missed = today.length - busy.length;
  const free = freeSlots(today, hours, freeFrom(day, day, new Date())).reduce((t, s) => t + s.end - s.start, 0);

  return (
    <section className="panel today-card" aria-labelledby="today-title">
      <header className="today-head">
        <h2 id="today-title">La giornata</h2>
        <p className="today-count">{busy.length === 0 ? "nessun appuntamento oggi" : plural(busy.length, "appuntamento", "appuntamenti")}</p>
        <button type="button" className="button small" onClick={props.onAgenda}>
          Apri agenda
        </button>
      </header>

      {today.length > 0 && (
        <div className="today-body">
          <div className="today-now">
            {next ? (
              <>
                <p className="today-when">{next.startMin <= now ? "Adesso" : `Prossimo, tra ${formatDuration(next.startMin - now)}`}</p>
                <p className="today-next">
                  <span className="today-time">{formatTime(next.startMin)}</span> <PatientIdentity name={next.name} birthDate={next.birthDate} />
                </p>
                {next.reason && <p className="today-soft">{next.reason}</p>}
                {next.allergies && (
                  <p className="callout danger">
                    <span>
                      <strong>Allergie:</strong> {next.allergies}
                    </span>
                  </p>
                )}
              </>
            ) : (
              <p className="today-next">Nessun altro appuntamento per oggi</p>
            )}
            <ul className="today-facts">
              {todo.length > 0 && <li>{todo.length} da fare</li>}
              {done > 0 && <li>{plural(done, "completato", "completati")}</li>}
              {missed > 0 && <li>{plural(missed, "annullato o assente", "annullati o assenti")}</li>}
              {free > 0 && <li>{formatDuration(free)} liberi da adesso</li>}
            </ul>
            {unresolved > 0 && (
              <p className="callout warning">
                {unresolved === 1 ? "Un appuntamento passato è ancora" : `${unresolved} appuntamenti passati sono ancora`} “Fissato”: segna in
                agenda com'è andata.
              </p>
            )}
          </div>
          <ol className="today-list" ref={list}>
            {today.map((a) => {
              const content = (
                <>
                  <span className="today-time">{formatRange(a)}</span>
                  <span className="today-name">
                    <PatientIdentity name={a.name} birthDate={a.birthDate} />
                    {a.reason && <span className="today-soft"> · {a.reason}</span>}
                  </span>
                  {a.status !== "fissato" && <span className={`status-tag ${a.status}`}>{STATUS_LABELS[a.status]}</span>}
                </>
              );
              return (
                <li key={a.id} className={`${a.status}${a === next ? " next" : ""}`}>
                  {a.patientId && props.onOpenPatient ? (
                    <button type="button" title="Apri la scheda" onClick={() => props.onOpenPatient!(a.patientId!)}>
                      {content}
                    </button>
                  ) : (
                    <div>{content}</div>
                  )}
                </li>
              );
            })}
          </ol>
        </div>
      )}
      {tomorrow.length > 0 && (
        <p className="today-tomorrow">
          <strong>Domani:</strong> {plural(tomorrow.length, "appuntamento", "appuntamenti")}, il primo alle {formatTime(tomorrow[0].startMin)}
        </p>
      )}
    </section>
  );
}
