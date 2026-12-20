import { type ReactNode, useEffect, useRef, useState } from "react";
import {
  addDays, formatDay, formatTime, formatWeek, freeFrom, freeSlots, inputOf, isBusy, overlapsOf, overlapText, weekOf,
} from "../agenda";
import { errorMessage } from "../api/client";
import { api } from "../api/commands";
import type { Appointment, OpeningHours } from "../api/types";
import { AgendaDay } from "../components/AgendaDay";
import { AgendaGrid } from "../components/AgendaGrid";
import { AppointmentDetails } from "../components/AppointmentDetails";
import { AppointmentDialog, type AppointmentDraft, newDraft } from "../components/AppointmentDialog";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { DateField } from "../components/DateField";
import { ErrorCallout } from "../components/ErrorCallout";
import { todayIso } from "../dates";
import { identityText, plural } from "../format";
import { usePhoneUpdates } from "../session/PhoneContext";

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

/** Finestra con un appuntamento: dettagli e cosa farne. */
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
      aria-label={formatDay(props.day)}
      onCancel={(e) => {
        e.preventDefault();
        props.onClose();
      }}
    >
      <p className="appointment-panel-day">{formatDay(props.day)}</p>
      {props.children}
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

/** Appuntamenti di uno o più giorni (separati da spazi), in ordine. */
async function readDays(range: string): Promise<Appointment[]> {
  return (await Promise.all(range.split(" ").map(api.listAppointments))).flat();
}

/**
 * Agenda: il giorno in mattina e pomeriggio, la settimana in un calendario a colonne. Un clic su un
 * appuntamento apre la stessa finestra. Annullati e assenti restano, sbiaditi: il loro spazio è libero.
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
  const phoneUpdates = usePhoneUpdates();
  const today = todayIso();
  const days = view === "week" ? weekOf(day) : [day];
  const range = days.join(" ");
  const list = loaded?.range === range ? loaded.list : null; // null: non ancora letti
  const week = view === "week";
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
  }, [range, attempt, phoneUpdates]);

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

  async function setStatus(a: Appointment, status: Appointment["status"]) {
    await change(a.id, () => api.setAppointmentStatus(a.id, status));
  }

  function saved(a: Appointment) {
    setDraft(null);
    setError(null);
    setNote(`${a.name}: ${formatDay(a.day)}, ore ${formatTime(a.startMin)}.`);
    if (days.includes(a.day)) setAttempt((n) => n + 1);
    else setDay(a.day);
  }

  function openPanel(a: Appointment) {
    setError(null);
    setOpenId(a.id);
  }

  const from = freeFrom(day, today, new Date());
  const free = !week && list && hours ? freeSlots(list, hours, from) : [];
  const count = list?.filter(isBusy).length ?? 0;
  const step = week ? 7 : 1;
  const selected = list?.find((a) => a.id === openId);
  const unit = week ? "Settimana" : "Giorno";

  return (
    <section className="agenda">
      <header className="agenda-head">
        <div>
          <h1>Agenda</h1>
          <p className="agenda-day" aria-live="polite">
            {week ? formatWeek(days) : formatDay(day)}
            {!week && day === today && " · oggi"}
            {list && <span className="agenda-count"> · {count === 0 ? "nessun appuntamento" : plural(count, "appuntamento", "appuntamenti")}</span>}
          </p>
        </div>
        <button type="button" className="button primary" disabled={!hours} onClick={() => hours && setDraft(newDraft(week && days.includes(today) ? today : day, free[0]?.start ?? hours.open))}>
          Nuovo appuntamento
        </button>
      </header>

      <div className="agenda-nav">
        <button type="button" className="button agenda-step" aria-label={`${unit} prima`} title={`${unit} prima`} onClick={() => goTo(addDays(day, -step))}>
          ‹
        </button>
        <button type="button" className="button" onClick={() => goTo(today)} disabled={days.includes(today)}>
          Oggi
        </button>
        <button type="button" className="button agenda-step" aria-label={`${unit} dopo`} title={`${unit} dopo`} onClick={() => goTo(addDays(day, step))}>
          ›
        </button>
        {/* la chiave rimette nel campo il giorno mostrato quando si cambia con i pulsanti */}
        <DateField key={day} id="agenda-go" label="Vai al giorno" value={day} allowFuture onChange={(iso) => iso && iso !== day && goTo(iso)} />
        <div className="agenda-views" role="group" aria-label="Vista">
          {(["day", "week"] as const).map((v) => (
            <button key={v} type="button" className="button" aria-pressed={view === v} onClick={() => view !== v && goTo(day, v)}>
              {v === "day" ? "Giorno" : "Settimana"}
            </button>
          ))}
        </div>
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
      ) : !week ? (
        <AgendaDay
          list={list}
          hours={hours}
          from={from}
          isToday={day === today}
          onOpen={openPanel}
          onFree={(startMin, durationMin) => setDraft(newDraft(day, startMin, { durationMin }))}
        />
      ) : (
        <AgendaGrid
          days={days}
          list={list}
          hours={hours}
          today={today}
          onDay={(d) => goTo(d, "day")}
          onOpen={openPanel}
          onFree={(d, startMin, durationMin) => setDraft(newDraft(d, startMin, { durationMin }))}
        />
      )}

      {selected && (
        <AppointmentPanel day={selected.day} error={error} onClose={() => setOpenId(null)}>
          <AppointmentDetails
            a={selected}
            list={list!.filter((x) => x.day === selected.day)}
            future={selected.day > today}
            busy={busyId === selected.id}
            onStatus={(s) => void setStatus(selected, s)}
            onShift={(m) => void shift(selected, m)}
            onEdit={() => {
              setOpenId(null);
              setDraft({ ...inputOf(selected), id: selected.id, patient: selected.patientId ? { id: selected.patientId, name: identityText(selected.name, selected.birthDate) } : null });
            }}
            onDelete={() => {
              setOpenId(null);
              setDeleting(selected);
            }}
            onOpenPatient={onOpenPatient}
          />
        </AppointmentPanel>
      )}
      {draft && <AppointmentDialog initial={draft} onSaved={saved} onClose={() => setDraft(null)} />}
      {deleting && (
        <ConfirmDialog
          title={`Eliminare l'appuntamento di ${identityText(deleting.name, deleting.birthDate)}?`}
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
