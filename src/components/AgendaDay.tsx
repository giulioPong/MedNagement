import { DEFAULT_DURATION, formatDuration, formatRange, formatTime, freeSlots, isBusy, MIN_FREE, overlapsOf, STATUS_LABELS } from "../agenda";
import { allergyState } from "../allergies";
import type { Appointment, OpeningHours } from "../api/types";
import { identityText, plural } from "../format";
import { PatientIdentity } from "./PatientIdentity";
import { useNowMin } from "../useNowMin";

const NOON = 13 * 60; // dove finisce la mattina se lo studio non fa pausa

function Card({ a, list, tag, onOpen }: { a: Appointment; list: Appointment[]; tag?: string; onOpen: () => void }) {
  const clash = isBusy(a) && overlapsOf(list, a).length > 0;
  const allergic = allergyState(a.allergies) === "known";
  const status = a.status !== "fissato" && STATUS_LABELS[a.status];
  const label = [formatRange(a), identityText(a.name, a.birthDate), a.reason, tag, status, allergic && "Allergie", clash && "Si sovrappone"];
  return (
    <button type="button" className={`day-card ${a.status}${tag ? " next" : ""}`} aria-label={label.filter(Boolean).join(" · ")} onClick={onOpen}>
      <span className="day-top">
        <span className="day-time">{formatRange(a)}</span>
        {tag && <span className="status-tag next">{tag}</span>}
        {status && <span className={`status-tag ${a.status}`}>{status}</span>}
        {allergic && <span className="status-tag allergy">Allergie</span>}
        {clash && <span className="status-tag clash">Si sovrappone</span>}
      </span>
      <span className="day-who">
        <span className="day-name">
          <PatientIdentity name={a.name} birthDate={a.birthDate} />
        </span>
        {a.reason && <span className="day-reason">{a.reason}</span>}
      </span>
    </button>
  );
}

/** Un giorno in due colonne, mattina e pomeriggio: gli appuntamenti in ordine e, in mezzo, gli spazi liberi. */
export function AgendaDay(props: {
  list: Appointment[];
  hours: OpeningHours;
  /** Da che ora proporre spazi liberi. */
  from: number;
  isToday: boolean;
  onOpen: (a: Appointment) => void;
  onFree: (startMin: number, durationMin: number) => void;
}) {
  const { list, hours } = props;
  const now = useNowMin();
  const split = hours.breakStart ?? NOON;
  // senza pausa uno spazio può andare dalla mattina al pomeriggio: si divide, se no di là sembrerebbe tutto occupato
  const free = freeSlots(list, hours, props.from).flatMap((f) =>
    split - f.start >= MIN_FREE && f.end - split >= MIN_FREE ? [{ start: f.start, end: split }, { start: split, end: f.end }] : [f],
  );
  const next = props.isToday ? list.find((a) => a.status === "fissato" && a.startMin + a.durationMin > now) : undefined;

  const halves = [
    { name: "Mattina", has: (min: number) => min < split, open: hours.open < split },
    { name: "Pomeriggio", has: (min: number) => min >= split, open: hours.close > split },
  ];
  return (
    <div className="day">
      {halves.map(({ name, has, open }) => {
        const appointments = list.filter((a) => has(a.startMin));
        const slots = free.filter((f) => has(f.start));
        if (!open && appointments.length === 0) return null; // lo studio in quella metà è chiuso
        const count = appointments.filter(isBusy).length;
        const items = [
          ...appointments.map((a) => ({
            start: a.startMin,
            id: a.id,
            node: <Card a={a} list={list} tag={a === next ? (a.startMin <= now ? "Adesso" : "Prossimo") : undefined} onOpen={() => props.onOpen(a)} />,
          })),
          ...slots.map((f) => ({
            start: f.start,
            id: `libero-${f.start}`,
            node: (
              <button type="button" className="day-free" onClick={() => props.onFree(f.start, Math.min(DEFAULT_DURATION, f.end - f.start))}>
                <span>
                  Libero {formatTime(f.start)}–{formatTime(f.end)} <span className="day-soft">· {formatDuration(f.end - f.start)}</span>
                </span>
                <span className="day-add">Fissa</span>
              </button>
            ),
          })),
        ].sort((x, y) => x.start - y.start);
        return (
          <section key={name} className="day-half" aria-label={name}>
            <h2>
              {name} <span className="day-soft">· {count === 0 ? "nessun appuntamento" : plural(count, "appuntamento", "appuntamenti")}</span>
            </h2>
            <ul>
              {items.map((i) => (
                <li key={i.id}>{i.node}</li>
              ))}
            </ul>
          </section>
        );
      })}
    </div>
  );
}
