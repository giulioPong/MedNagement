import { type ReactNode, useEffect, useRef, useState } from "react";
import {
  addDays, DEFAULT_DURATION, dayRows, formatDay, formatDuration, formatTime, formatWeek, freeFrom, freeSlots, inputOf, isBusy, overlapsOf,
  overlapText, STATUS_LABELS, weekOf,
} from "../agenda";
import { errorMessage } from "../api/client";
import { api } from "../api/commands";
import type { Appointment, AppointmentStatus, OpeningHours } from "../api/types";
import { AgendaWeek } from "../components/AgendaWeek";
import { AppointmentDialog, type AppointmentDraft, newDraft } from "../components/AppointmentDialog";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { CopyValue } from "../components/CopyValue";
import { DateField } from "../components/DateField";
import { ErrorCallout } from "../components/ErrorCallout";
import { todayIso } from "../dates";
import { formatAge, plural } from "../format";

/** Spostamenti rapidi, in minuti. */
const SHIFTS = [-30, -15, 15, 30];
const STATUSES = Object.keys(STATUS_LABELS) as AppointmentStatus[];

type AgendaView = "day" | "week";
const VIEW_KEY = "agenda-view";

function loadView(): AgendaView {
  try {
    return localStorage.getItem(VIEW_KEY) === "week" ? "week" : "day";
  } catch {
    return "day"; // archiviazione del browser non disponibile
  }
}

function saveView(v: AgendaView) {
  try {
    localStorage.setItem(VIEW_KEY, v);
  } catch {
    // non essenziale
  }
}

/** Finestra con un appuntamento, aperta dalla settimana: gli stessi comandi della riga del giorno. */
function AppointmentPanel(props: { day: string; error: string | null; onClose: () => void; children: ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    const d = ref.current;
    if (d && !d.open) d.showModal();
    closeRef.current?.focus(); // non su uno spostamento, che un Invio distratto premerebbe
    return () => d?.close();
  }, []);
  return (
    <dialog
      ref={ref}
      className="dialog appointment-panel"
      aria-labelledby="appointment-panel-title"
      onCancel={(e) => {
        e.preventDefault();
        props.onClose();
      }}
    >
      <h2 id="appointment-panel-title">{formatDay(props.day)}</h2>
      <ol className="agenda-list">{props.children}</ol>
      {props.error && (
        <p className="callout danger" role="alert">
          {props.error}
        </p>
      )}
      <div className="dialog-actions">
        <button type="button" className="button" onClick={props.onClose} ref={closeRef}>
          Chiudi
        </button>
      </div>
    </dialog>
  );
}

function Row(props: {
  a: Appointment;
  list: Appointment[];
  future: boolean;
  busy: boolean;
  open: boolean;
  /** Assente: la riga è sempre aperta (nella finestra della settimana). */
  onToggle?: () => void;
  onStatus: (s: AppointmentStatus) => void;
  onShift: (min: number) => void;
  onEdit: () => void;
  onDelete: () => void;
  onOpenPatient: (id: string) => void;
}) {
  const { a } = props;
  const clashes = isBusy(a) ? overlapsOf(props.list, a) : [];
  const details = `appointment-${a.id}`;
  const main = (
    <>
      <span className="agenda-time">
        {formatTime(a.startMin)} <span className="agenda-duration">· {formatDuration(a.durationMin)}</span>
      </span>
      <span className="agenda-who">
        <span className="agenda-name">{a.name}</span>
        {a.reason && <span className="agenda-reason">{a.reason}</span>}
        {clashes.length > 0 && <span className="agenda-clash">Si sovrappone a {overlapText(clashes)}</span>}
      </span>
    </>
  );
  return (
    <li className={`agenda-row ${a.status}`}>
      <div className="agenda-line">
        {props.onToggle ? (
          <button type="button" className="agenda-main" aria-expanded={props.open} aria-controls={details} onClick={props.onToggle}>
            {main}
          </button>
        ) : (
          <div className="agenda-main">{main}</div>
        )}
        <div className="agenda-actions">
          {a.status === "fissato" &&
            SHIFTS.map((m) => {
              const how = `di ${Math.abs(m)} minuti ${m < 0 ? "prima" : "più tardi"}`;
              return (
                <button
                  key={m}
                  type="button"
                  className="button small agenda-shift"
                  aria-label={`Sposta ${a.name} ${how}`}
                  title={`Sposta ${how}`}
                  disabled={props.busy || a.startMin + m < 0 || a.startMin + m + a.durationMin > 24 * 60}
                  onClick={() => props.onShift(m)}
                >
                  {m < 0 ? "−" : "+"}
                  {Math.abs(m)}
                </button>
              );
            })}
          {a.status === "fissato" && (
            <span className="agenda-reason" aria-hidden="true">
              min
            </span>
          )}
          <select
            className="agenda-status"
            aria-label={`Stato dell'appuntamento di ${a.name}`}
            value={a.status}
            disabled={props.busy}
            onChange={(e) => props.onStatus(e.target.value as AppointmentStatus)}
          >
            {STATUSES.map((s) => (
              // domani non può essere già completato o assente
              <option key={s} value={s} disabled={props.future && (s === "completato" || s === "assente")}>
                {STATUS_LABELS[s]}
              </option>
            ))}
          </select>
        </div>
      </div>
      {props.open && (
        <div className="agenda-details" id={details}>
          {a.allergies && (
            <p className="callout danger">
              <span>
                <strong>Allergie:</strong> {a.allergies}
              </span>
            </p>
          )}
          <p className="agenda-facts">
            {a.patientId ? (
              <>
                {a.birthDate && formatAge(a.birthDate)}
                {" · "}
                {a.phone ? <CopyValue value={a.phone} label="Telefono" /> : "nessun telefono nella scheda"}
                {!a.allergies && " · nessuna allergia indicata"}
              </>
            ) : (
              "Appuntamento senza scheda."
            )}
          </p>
          <div className="row">
            {a.patientId && (
              <button type="button" className="button primary small" onClick={() => props.onOpenPatient(a.patientId!)}>
                Apri scheda
              </button>
            )}
            <button type="button" className="button small" onClick={props.onEdit} disabled={props.busy}>
              Modifica
            </button>
            <button type="button" className="button quiet small danger-text" onClick={props.onDelete} disabled={props.busy}>
              Elimina
            </button>
          </div>
        </div>
      )}
    </li>
  );
}

/** Appuntamenti di uno o più giorni (separati da spazi), in ordine. */
async function readDays(range: string): Promise<Appointment[]> {
  return (await Promise.all(range.split(" ").map(api.listAppointments))).flat();
}

/**
 * Agenda, a giorno o a settimana. Il giorno mostra solo gli impegni in ordine di orario e, tra l'uno e l'altro, gli
 * spazi liberi da cliccare. Annullati e assenti restano, sbiaditi: il loro spazio è libero.
 */
export function AgendaScreen({ onOpenPatient }: { onOpenPatient: (id: string) => void }) {
  const [view, setView] = useState(loadView);
  const [day, setDay] = useState(() => todayIso());
  // `range` dice a quali giorni si riferisce: cambiandoli, quelli di prima non si mostrano più
  const [loaded, setLoaded] = useState<{ range: string; list: Appointment[] } | null>(null);
  const [hours, setHours] = useState<OpeningHours | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState("");
  const [openId, setOpenId] = useState<string | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [draft, setDraft] = useState<AppointmentDraft | null>(null);
  const [deleting, setDeleting] = useState<Appointment | null>(null);
  const [attempt, setAttempt] = useState(0);
  const today = todayIso();
  const days = view === "week" ? weekOf(day) : [day];
  const range = days.join(" ");
  const list = loaded?.range === range ? loaded.list : null; // null: non ancora letti
  const shown = useRef(range);
  shown.current = range;

  useEffect(() => {
    let current = true;
    setLoadError(null);
    Promise.all([readDays(range), api.getPreferences()]).then(
      ([l, p]) => {
        if (!current) return;
        setLoaded({ range, list: l });
        setHours(p.openingHours);
      },
      (e: unknown) => current && setLoadError(errorMessage(e)),
    );
    return () => {
      current = false;
    };
  }, [range, attempt]);

  function goTo(next: string, as: AgendaView = view) {
    setDay(next);
    if (as !== view) {
      setView(as);
      saveView(as);
    }
    setOpenId(null);
    setNote("");
    setError(null);
  }

  /** Esegue una modifica, poi rilegge i giorni mostrati e li restituisce; `null` se non è riuscita. */
  async function change(id: string, run: () => Promise<unknown>): Promise<Appointment[] | null> {
    setBusyId(id);
    setError(null);
    setNote("");
    try {
      await run();
      const l = await readDays(range);
      if (shown.current !== range) return null; // nel frattempo si è passati ad altri giorni
      setLoaded({ range, list: l });
      return l;
    } catch (e) {
      setError(errorMessage(e));
      return null;
    } finally {
      setBusyId(null);
    }
  }

  async function shift(a: Appointment, min: number) {
    const moved = { ...a, startMin: a.startMin + min };
    const l = await change(a.id, () => api.updateAppointment(a.id, inputOf(moved)));
    if (!l) return;
    const clashes = overlapsOf(l.filter((x) => x.day === a.day), moved);
    setNote(`${a.name} spostato alle ${formatTime(moved.startMin)}.${clashes.length > 0 ? ` Ora si sovrappone a ${overlapText(clashes)}.` : ""}`);
  }

  function saved(a: Appointment) {
    setDraft(null);
    setError(null);
    setNote(`${a.name}: ${formatDay(a.day)}, ore ${formatTime(a.startMin)}.`);
    if (days.includes(a.day)) setAttempt((n) => n + 1);
    else {
      setDay(a.day);
      setOpenId(null);
    }
  }

  const from = freeFrom(day, today, new Date());
  const free = view === "day" && list && hours ? freeSlots(list, hours, from) : [];
  const count = list?.filter(isBusy).length ?? 0;
  const freeMinutes = free.reduce((t, s) => t + s.end - s.start, 0);
  const rows = view === "day" && list && hours ? dayRows(list, hours, from) : [];
  const panel = view === "week" ? list?.find((a) => a.id === openId) : undefined;
  const week = view === "week";
  const step = week ? 7 : 1;

  const rowOf = (a: Appointment, onToggle?: () => void) => (
    <Row
      key={a.id}
      a={a}
      list={list!.filter((x) => x.day === a.day)}
      future={a.day > today}
      busy={busyId === a.id}
      open={openId === a.id}
      onToggle={onToggle}
      onStatus={(s) => void change(a.id, () => api.setAppointmentStatus(a.id, s))}
      onShift={(m) => void shift(a, m)}
      onEdit={() => {
        if (week) setOpenId(null);
        setDraft({ ...inputOf(a), id: a.id, patient: a.patientId ? { id: a.patientId, name: a.name } : null });
      }}
      onDelete={() => {
        if (week) setOpenId(null);
        setDeleting(a);
      }}
      onOpenPatient={onOpenPatient}
    />
  );

  return (
    <section className={week ? "agenda agenda-wide" : "agenda"}>
      <header className="agenda-head">
        <div>
          <h1>Agenda</h1>
          <p className="agenda-day" aria-live="polite">
            {week ? formatWeek(days) : formatDay(day)}
            {!week && day === today && " · oggi"}
          </p>
        </div>
        <button type="button" className="button primary" disabled={!hours} onClick={() => hours && setDraft(newDraft(week && days.includes(today) ? today : day, free[0]?.start ?? hours.open))}>
          Nuovo appuntamento
        </button>
      </header>

      <div className="agenda-nav">
        <button type="button" className="button" onClick={() => goTo(addDays(day, -step))}>
          {week ? "‹ Settimana prima" : "‹ Giorno prima"}
        </button>
        <button type="button" className="button" onClick={() => goTo(today)} disabled={days.includes(today)}>
          Oggi
        </button>
        <button type="button" className="button" onClick={() => goTo(addDays(day, step))}>
          {week ? "Settimana dopo ›" : "Giorno dopo ›"}
        </button>
        <div className="agenda-views" role="group" aria-label="Vista">
          {(["day", "week"] as const).map((v) => (
            <button key={v} type="button" className="button" aria-pressed={view === v} onClick={() => view !== v && goTo(day, v)}>
              {v === "day" ? "Giorno" : "Settimana"}
            </button>
          ))}
        </div>
        {/* la chiave rimette nel campo il giorno mostrato quando si cambia con i pulsanti */}
        <DateField key={day} id="agenda-go" label="Vai al giorno" value={day} allowFuture onChange={(iso) => iso && iso !== day && goTo(iso)} />
      </div>

      <div aria-live="polite">{note && <p className="callout info">{note}</p>}</div>
      {error && (
        <p className="callout danger" role="alert">
          {error}
        </p>
      )}

      {loadError ? (
        <ErrorCallout message={loadError} onRetry={() => setAttempt((n) => n + 1)} />
      ) : !list || !hours ? (
        <p role="status">
          <span className="spinner" aria-hidden="true" /> Lettura dell'agenda…
        </p>
      ) : (
        <>
          <p className="agenda-count">
            {count === 0 ? "Nessun appuntamento" : plural(count, "appuntamento", "appuntamenti")}
            {freeMinutes > 0 && ` · tempo libero: ${formatDuration(freeMinutes)}`}
          </p>
          {week ? (
            <AgendaWeek
              days={days}
              list={list}
              hours={hours}
              today={today}
              onDay={(d) => goTo(d, "day")}
              onOpen={(a) => {
                setError(null);
                setOpenId(a.id);
              }}
              onFree={(d, startMin, durationMin) => setDraft(newDraft(d, startMin, { durationMin }))}
            />
          ) : (
            <ol className="agenda-list">
              {rows.map((r) =>
                r.kind === "appointment" ? (
                  rowOf(r.appointment, () => setOpenId((id) => (id === r.appointment.id ? null : r.appointment.id)))
                ) : r.kind === "break" ? (
                  <li key="break" className="agenda-break">
                    Pausa, {formatTime(r.start)}–{formatTime(r.end)}
                  </li>
                ) : (
                  <li key={`free-${r.start}`}>
                    <button
                      type="button"
                      className="agenda-free"
                      onClick={() => setDraft(newDraft(day, r.start, { durationMin: Math.min(DEFAULT_DURATION, r.end - r.start) }))}
                    >
                      {formatTime(r.start)}–{formatTime(r.end)} · libero, {formatDuration(r.end - r.start)}
                      <span className="agenda-free-add">Fissa qui</span>
                    </button>
                  </li>
                ),
              )}
            </ol>
          )}
        </>
      )}

      {panel && (
        <AppointmentPanel day={panel.day} error={error} onClose={() => setOpenId(null)}>
          {rowOf(panel)}
        </AppointmentPanel>
      )}
      {draft && <AppointmentDialog initial={draft} onSaved={saved} onClose={() => setDraft(null)} />}
      {deleting && (
        <ConfirmDialog
          title={`Eliminare l'appuntamento di ${deleting.name}?`}
          confirmLabel="Elimina"
          tone="danger"
          busy={busyId === deleting.id}
          onConfirm={() => void change(deleting.id, () => api.deleteAppointment(deleting.id)).then(() => setDeleting(null))}
          onCancel={() => setDeleting(null)}
        >
          <p>Viene cancellato del tutto e non si recupera. Se il paziente ha disdetto, usa invece lo stato “Annullato”: lo spazio si libera e resta traccia.</p>
        </ConfirmDialog>
      )}
    </section>
  );
}
