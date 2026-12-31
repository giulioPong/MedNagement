import { errorMessage } from "../api/client";
import { useEffect, useRef, useState, type FormEvent, type KeyboardEvent } from "react";
import { api } from "../api/commands";
import type { DocumentInfo, NoteInput, PatientNote } from "../api/types";
import { todayIso } from "../dates";
import { formatDate, formatDateTime } from "../format";
import { ErrorCallout } from "./ErrorCallout";
import { ConfirmDialog } from "./ConfirmDialog";
import { DateField } from "./DateField";
import { TagBadge, TrashIcon } from "./DocTag";
import { TeethField } from "./TeethField";
import { formatTeeth } from "../teeth";
import { confirmDiscardDraft, useUnsavedChanges } from "../unsaved";

const MAX_BODY = 5000;
const MAX_REASON = 200;

function PencilIcon() {
  return (
    <svg viewBox="0 0 24 24" width="20" height="20" aria-hidden="true" focusable="false">
      <path
        d="M4 20h4L19 9l-4-4L4 16v4zM13.5 6.5l4 4"
        fill="none"
        stroke="currentColor"
        strokeWidth="2.2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

/** Ctrl+Invio (o Cmd+Invio) salva, come nei programmi di posta. */
const isSubmitKey = (e: KeyboardEvent) => e.key === "Enter" && (e.ctrlKey || e.metaKey);

/** Giorni da oggi a `iso` (negativi se passata). */
export function daysFromToday(iso: string, today = todayIso()): number {
  const toUtc = (s: string) => Date.UTC(Number(s.slice(0, 4)), Number(s.slice(5, 7)) - 1, Number(s.slice(8, 10)));
  return Math.round((toUtc(iso) - toUtc(today)) / 86_400_000);
}

/** "oggi", "domani", "tra 12 giorni", "scaduto ieri", "scaduto da 5 giorni". */
export function recallWhen(iso: string, today = todayIso()): string {
  const d = daysFromToday(iso, today);
  if (d === 0) return "oggi";
  if (d === 1) return "domani";
  if (d > 1) return `tra ${d} giorni`;
  if (d === -1) return "scaduto ieri";
  return `scaduto da ${-d} giorni`;
}

interface Draft {
  /** ISO; `""` vuota, `null` testo non valido (come DateField). */
  visitDate: string | null;
  reason: string;
  body: string;
  nextVisitDate: string | null;
  documentIds: string[];
  /** `null`: testo dei denti non valido. */
  teeth: number[] | null;
}

function draftOf(n?: PatientNote): Draft {
  return n
    ? { visitDate: n.visitDate, reason: n.reason, body: n.body, nextVisitDate: n.nextVisitDate ?? "", documentIds: n.documentIds, teeth: n.teeth }
    : { visitDate: todayIso(), reason: "", body: "", nextVisitDate: "", documentIds: [], teeth: [] };
}

/** Controlli prima di inviare (gli stessi li rifà Rust). */
function toInput(d: Draft): NoteInput | string {
  if (d.visitDate === "") return "Indica la data della visita.";
  if (d.visitDate === null) return "La data della visita non è valida: scrivila come gg/mm/aaaa.";
  if (d.nextVisitDate === null) return "La data del richiamo non è valida: scrivila come gg/mm/aaaa.";
  if (d.nextVisitDate && d.nextVisitDate <= d.visitDate) return "Il richiamo deve essere dopo la data della visita.";
  if (!d.reason.trim() && !d.body.trim()) return "Scrivi il motivo della visita o una nota.";
  if (d.teeth === null) return "Controlla i denti: usa la numerazione FDI (es. 36, 37).";
  return {
    visitDate: d.visitDate, reason: d.reason, body: d.body, nextVisitDate: d.nextVisitDate || null, documentIds: d.documentIds,
    teeth: d.teeth,
  };
}

/** Modulo di una visita: nuova (in cima al diario) o in modifica (al posto della voce). */
function NoteEditor(props: {
  idPrefix: string;
  initial: Draft;
  docs: DocumentInfo[];
  busy: boolean;
  submitLabel: string;
  onSubmit: (n: NoteInput) => Promise<boolean>;
  onCancel?: () => void;
  /** Il fuoco parte dal motivo (nuova visita) invece che dalle note (modifica). */
  focusReason?: boolean;
}) {
  const [d, setD] = useState<Draft>(props.initial);
  const [error, setError] = useState<string | null>(null);
  const [showDocs, setShowDocs] = useState(props.initial.documentIds.length > 0);
  const p = props.idPrefix;
  const initialJson = useRef(JSON.stringify(props.initial));
  const dirty = JSON.stringify(d) !== initialJson.current;
  useUnsavedChanges(dirty);

  async function cancel() {
    if (!props.busy && props.onCancel && (await confirmDiscardDraft(dirty))) props.onCancel();
  }

  async function submit(e?: FormEvent) {
    e?.preventDefault();
    if (props.busy) return;
    const input = toInput(d);
    if (typeof input === "string") return setError(input);
    setError(null);
    await props.onSubmit(input);
  }

  const keys = (e: KeyboardEvent) => {
    if (isSubmitKey(e)) {
      e.preventDefault();
      void submit();
    } else if (e.key === "Escape" && props.onCancel) {
      e.preventDefault();
      void cancel();
    }
  };

  function toggleDoc(id: string) {
    setD((x) => ({ ...x, documentIds: x.documentIds.includes(id) ? x.documentIds.filter((y) => y !== id) : [...x.documentIds, id] }));
  }

  return (
    <form className="note-editor" onSubmit={submit} noValidate>
      <div className="note-editor-row">
        <DateField
          id={`${p}-date`}
          label="Data della visita"
          value={props.initial.visitDate ?? ""}
          readOnly={props.busy}
          onChange={(iso) => setD((x) => ({ ...x, visitDate: iso }))}
        />
        <div className="field grow">
          <label htmlFor={`${p}-reason`}>
            Motivo / prestazione <span className="optional">(facoltativo)</span>
          </label>
          <input
            id={`${p}-reason`}
            type="text"
            autoComplete="off"
            value={d.reason}
            readOnly={props.busy}
            maxLength={MAX_REASON}
            placeholder="Igiene, controllo, otturazione 36…"
            autoFocus={props.focusReason}
            onChange={(e) => setD({ ...d, reason: e.target.value })}
            onKeyDown={keys}
          />
        </div>
      </div>
      <div className="field">
        <label htmlFor={`${p}-body`}>
          Note della visita <span className="optional">(facoltative se c'è il motivo)</span>
        </label>
        <textarea
          id={`${p}-body`}
          rows={3}
          value={d.body}
          readOnly={props.busy}
          maxLength={MAX_BODY}
          autoFocus={!props.focusReason}
          placeholder="Cosa è stato fatto, cosa resta da fare, una telefonata…"
          onChange={(e) => setD({ ...d, body: e.target.value })}
          onKeyDown={keys}
        />
      </div>
      <TeethField id={`${p}-teeth`} value={props.initial.teeth ?? []} disabled={props.busy} onChange={(t) => setD((x) => ({ ...x, teeth: t }))} />
      <div className="note-editor-row">
        <DateField
          id={`${p}-next`}
          label="Richiamo"
          optional
          allowFuture
          value={props.initial.nextVisitDate ?? ""}
          readOnly={props.busy}
          onChange={(iso) => setD((x) => ({ ...x, nextVisitDate: iso }))}
        />
        {props.docs.length > 0 && (
          <div className="field grow">
            <span className="label-like">Documenti della visita</span>
            <button type="button" className="button small" aria-expanded={showDocs} onClick={() => setShowDocs((s) => !s)}>
              {d.documentIds.length === 0
                ? "Collega documenti"
                : d.documentIds.length === 1
                  ? "1 documento collegato"
                  : `${d.documentIds.length} documenti collegati`}
            </button>
          </div>
        )}
      </div>
      {showDocs && props.docs.length > 0 && (
        <fieldset className="doc-picker">
          <legend className="visually-hidden">Documenti da collegare alla visita</legend>
          {props.docs.map((doc) => (
            <label key={doc.id} className="doc-pick">
              <input type="checkbox" checked={d.documentIds.includes(doc.id)} disabled={props.busy} onChange={() => toggleDoc(doc.id)} />
              <span className="doc-pick-name">{doc.originalFilename}</span>
              <TagBadge tag={doc.categoryTag} />
              <span className="doc-pick-date">{formatDate(doc.createdAt)}</span>
            </label>
          ))}
        </fieldset>
      )}
      {error && (
        <p className="callout danger" role="alert">
          {error}
        </p>
      )}
      <div className="note-editor-actions">
        <span className="hint">Ctrl+Invio per salvare</span>
        <span className="row">
          {props.onCancel && (
            <button type="button" className="button quiet" onClick={() => void cancel()} disabled={props.busy}>
              Annulla
            </button>
          )}
          <button type="submit" className="button primary" disabled={props.busy}>
            {props.busy && <span className="spinner" aria-hidden="true" />}
            {props.submitLabel}
          </button>
        </span>
      </div>
    </form>
  );
}

/**
 * Diario clinico: le visite (e le telefonate, i controlli) dalla più recente, con motivo,
 * note, richiamo e documenti collegati che si aprono con un clic. Nella scheda nel cestino
 * si legge soltanto.
 */
export function ClinicalDiary(props: {
  patientId: string;
  /** Quando cambia si rileggono le visite (una nota dal telefono): la bozza aperta resta. */
  version?: number;
  readOnly: boolean;
  docs: DocumentInfo[];
  onOpenDocuments: (docs: DocumentInfo[], index: number) => void;
  /** Dopo ogni lettura o modifica delle visite. */
  onNotesChange?: (notes: PatientNote[]) => void;
}) {
  const [notes, setNotes] = useState<PatientNote[] | null>(null);
  const { onNotesChange } = props;
  // la scheda aggiorna il riassunto (ultima visita, richiamo) senza ricaricare
  useEffect(() => {
    if (notes) onNotesChange?.(notes);
  }, [notes, onNotesChange]);
  const [editing, setEditing] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState<PatientNote | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  /** Lettura dell'elenco non riuscita: si dice, con "Riprova"; l'elenco già a schermo resta. */
  const [loadError, setLoadError] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);
  const docById = new Map(props.docs.map((d) => [d.id, d]));
  const today = todayIso();

  /** Cresce a ogni modifica fatta qui: un elenco letto prima non la cancella dallo schermo. */
  const changes = useRef(0);
  useEffect(() => {
    let current = true;
    const read = async () => {
      try {
        let before: number;
        let list: PatientNote[];
        do {
          before = changes.current;
          list = await api.listNotes(props.patientId);
        } while (current && before !== changes.current);
        if (current) {
          setNotes(list);
          setLoadError(null);
        }
      } catch (e) {
        if (current) setLoadError(errorMessage(e));
      }
    };
    void read();
    return () => {
      current = false;
    };
  }, [props.patientId, props.version, attempt]);

  const sorted = (l: PatientNote[]) =>
    [...l].sort((x, y) => y.visitDate.localeCompare(x.visitDate) || y.createdAt.localeCompare(x.createdAt));

  async function run(f: () => Promise<void>): Promise<boolean> {
    setBusy(true);
    setError(null);
    try {
      await f();
      return true;
    } catch (err) {
      setError(errorMessage(err));
      return false;
    } finally {
      setBusy(false);
    }
  }

  const add = (input: NoteInput) =>
    run(async () => {
      const n = await api.addNote(props.patientId, input);
      changes.current += 1;
      setNotes((l) => sorted([n, ...(l ?? [])]));
      setAdding(false);
    });

  const save = (id: string) => (input: NoteInput) =>
    run(async () => {
      const n = await api.updateNote(id, input);
      changes.current += 1;
      setNotes((l) => sorted((l ?? []).map((x) => (x.id === n.id ? n : x))));
      setEditing(null);
    });

  async function remove(n: PatientNote) {
    await run(async () => {
      await api.deleteNote(n.id);
      changes.current += 1;
      setNotes((l) => (l ?? []).filter((x) => x.id !== n.id));
    });
    setConfirmDelete(null);
  }

  return (
    <section className="diary" aria-labelledby="diary-title">
      <h2 id="diary-title" className="visually-hidden">
        Diario clinico
      </h2>
      {!props.readOnly &&
        (adding ? (
          <div className="diary-new">
            <h3>Nuova visita</h3>
            <NoteEditor
              idPrefix="nv"
              initial={draftOf()}
              docs={props.docs}
              busy={busy && editing === null}
              submitLabel="Aggiungi al diario"
              onSubmit={add}
              onCancel={() => setAdding(false)}
              focusReason
            />
          </div>
        ) : (
          <div className="diary-actions">
            {/* elenco non caricato: la visita nuova sembrerebbe l'unica (mentre carica invece va bene,
                la lettura si ripete se intanto se ne aggiunge una) */}
            <button type="button" className="button primary" onClick={() => setAdding(true)} disabled={editing !== null || (notes === null && loadError !== null)}>
              Registra una visita
            </button>
          </div>
        ))}
      {error && (
        <p className="callout danger" role="alert">
          {error}
        </p>
      )}
      {loadError && (
        <ErrorCallout
          message={notes === null ? `Il diario clinico non si è caricato: ${loadError}` : `Il diario clinico non si è aggiornato: ${loadError}`}
          onRetry={() => {
            setLoadError(null);
            setAttempt((n) => n + 1);
          }}
        />
      )}
      {notes === null && loadError === null && (
        <p className="hint" role="status">
          <span className="spinner" aria-hidden="true" /> Caricamento del diario clinico…
        </p>
      )}
      {notes && notes.length === 0 && <p className="empty">Il diario clinico è vuoto.</p>}
      {notes && notes.length > 0 && (
        <ol className="visit-list">
          {notes.map((n) => {
            const linked = n.documentIds.map((id) => docById.get(id)).filter((d): d is DocumentInfo => d !== undefined);
            return (
              <li key={n.id} className="visit">
                {editing === n.id ? (
                  <NoteEditor
                    idPrefix={`ne-${n.id}`}
                    initial={draftOf(n)}
                    docs={props.docs}
                    busy={busy}
                    submitLabel="Salva"
                    onSubmit={save(n.id)}
                    onCancel={() => setEditing(null)}
                  />
                ) : (
                  <>
                    <div className="visit-head">
                      <time className="visit-date" dateTime={n.visitDate}>
                        {formatDate(n.visitDate)}
                      </time>
                      {n.reason && <span className="visit-reason">{n.reason}</span>}
                      {n.teeth.length > 0 && <span className="visit-teeth">denti {formatTeeth(n.teeth)}</span>}
                      {!props.readOnly && (
                        <span className="qn-actions">
                          <button
                            type="button"
                            className="icon-button small"
                            onClick={() => setEditing(n.id)}
                            disabled={busy || editing !== null}
                            aria-label={`Modifica la visita del ${formatDate(n.visitDate)}`}
                            title="Modifica"
                          >
                            <PencilIcon />
                          </button>
                          <button
                            type="button"
                            className="icon-button small danger"
                            onClick={() => setConfirmDelete(n)}
                            disabled={busy || editing !== null}
                            aria-label={`Elimina la visita del ${formatDate(n.visitDate)}`}
                            title="Elimina"
                          >
                            <TrashIcon />
                          </button>
                        </span>
                      )}
                    </div>
                    {n.body && <p className="qn-body">{n.body}</p>}
                    {(n.nextVisitDate || linked.length > 0) && (
                      <div className="visit-extra">
                        {n.nextVisitDate && (
                          <span className={n.nextVisitDate < today ? "recall-chip overdue" : "recall-chip"}>
                            Richiamo: {formatDate(n.nextVisitDate)} ({recallWhen(n.nextVisitDate, today)})
                          </span>
                        )}
                        {linked.map((d, i) => (
                          <button
                            key={d.id}
                            type="button"
                            className="linked-doc"
                            onClick={() => props.onOpenDocuments(linked, i)}
                            title="Apri il documento"
                          >
                            {d.originalFilename}
                          </button>
                        ))}
                      </div>
                    )}
                    <p className="visit-written">
                      Scritta il {formatDateTime(Date.parse(n.createdAt))}
                      {n.updatedAt && `, modificata il ${formatDateTime(Date.parse(n.updatedAt))}`}
                    </p>
                  </>
                )}
              </li>
            );
          })}
        </ol>
      )}
      {confirmDelete && (
        <ConfirmDialog
          title="Eliminare la visita dal diario?"
          confirmLabel="Elimina la visita"
          tone="danger"
          busy={busy}
          onConfirm={() => remove(confirmDelete)}
          onCancel={() => setConfirmDelete(null)}
        >
          <p className="qn-preview">
            {formatDate(confirmDelete.visitDate)}
            {confirmDelete.reason && ` · ${confirmDelete.reason}`}
            {confirmDelete.body && `\n${confirmDelete.body}`}
          </p>
          <p>La visita viene eliminata definitivamente dal diario clinico. I documenti collegati restano nella scheda.</p>
        </ConfirmDialog>
      )}
    </section>
  );
}
