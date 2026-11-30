import { useEffect, useState, type FormEvent, type KeyboardEvent } from "react";
import { api } from "../api/commands";
import type { CommandError, PatientNote } from "../api/types";
import { formatDateTime } from "../format";
import { ConfirmDialog } from "./ConfirmDialog";
import { TrashIcon } from "./DocTag";

const MAX_CHARS = 5000;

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

/**
 * Diario clinico della scheda: annotazioni datate (visite, telefonate, controlli da fissare),
 * dalla più recente. Diverse dalle "Note" anagrafiche (allergie, protesi) che stanno nei dati.
 * Nella scheda nel cestino si leggono soltanto.
 */
export function QuickNotes({ patientId, readOnly }: { patientId: string; readOnly: boolean }) {
  const [notes, setNotes] = useState<PatientNote[] | null>(null);
  const [draft, setDraft] = useState("");
  const [editing, setEditing] = useState<{ id: string; body: string } | null>(null);
  const [confirmDelete, setConfirmDelete] = useState<PatientNote | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api.listNotes(patientId).then(setNotes, (e: CommandError) => setError(e.message));
  }, [patientId]);

  async function add(e?: FormEvent) {
    e?.preventDefault();
    if (!draft.trim() || busy) return;
    setBusy(true);
    setError(null);
    try {
      const n = await api.addNote(patientId, draft);
      setNotes((l) => [n, ...(l ?? [])]);
      setDraft("");
    } catch (err) {
      setError((err as CommandError).message);
    } finally {
      setBusy(false);
    }
  }

  async function saveEdit() {
    if (!editing || !editing.body.trim() || busy) return;
    setBusy(true);
    setError(null);
    try {
      const n = await api.updateNote(editing.id, editing.body);
      setNotes((l) => (l ?? []).map((x) => (x.id === n.id ? n : x)));
      setEditing(null);
    } catch (err) {
      setError((err as CommandError).message);
    } finally {
      setBusy(false);
    }
  }

  async function remove(n: PatientNote) {
    setBusy(true);
    setError(null);
    try {
      await api.deleteNote(n.id);
      setNotes((l) => (l ?? []).filter((x) => x.id !== n.id));
      setConfirmDelete(null);
    } catch (err) {
      setConfirmDelete(null);
      setError((err as CommandError).message);
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="quick-notes" aria-labelledby="qn-title">
      <h2 id="qn-title">Diario clinico</h2>
      {!readOnly && (
        <form className="qn-new" onSubmit={add}>
          <label htmlFor="qn-text" className="visually-hidden">
            Nuova annotazione nel diario clinico
          </label>
          <textarea
            id="qn-text"
            rows={2}
            value={draft}
            maxLength={MAX_CHARS}
            placeholder="Scrivi un'annotazione: una visita, una telefonata, un controllo da fissare…"
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => {
              if (isSubmitKey(e)) {
                e.preventDefault();
                void add();
              }
            }}
          />
          <div className="qn-new-actions">
            <span className="hint">Ctrl+Invio per salvare</span>
            <button type="submit" className="button primary" disabled={busy || !draft.trim()}>
              {busy && !editing && <span className="spinner" aria-hidden="true" />}
              Aggiungi al diario
            </button>
          </div>
        </form>
      )}
      {error && (
        <p className="callout danger" role="alert">
          {error}
        </p>
      )}
      {notes && notes.length === 0 && <p className="empty">Il diario clinico è vuoto.</p>}
      {notes && notes.length > 0 && (
        <ul className="qn-list">
          {notes.map((n) => (
            <li key={n.id} className="qn-item">
              <div className="qn-head">
                <time dateTime={n.createdAt}>{formatDateTime(Date.parse(n.createdAt))}</time>
                {n.updatedAt && <span className="qn-edited">· modificata il {formatDateTime(Date.parse(n.updatedAt))}</span>}
                {!readOnly && editing?.id !== n.id && (
                  <span className="qn-actions">
                    <button
                      type="button"
                      className="icon-button small"
                      onClick={() => setEditing({ id: n.id, body: n.body })}
                      disabled={busy}
                      aria-label="Modifica l'annotazione"
                      title="Modifica"
                    >
                      <PencilIcon />
                    </button>
                    <button
                      type="button"
                      className="icon-button small danger"
                      onClick={() => setConfirmDelete(n)}
                      disabled={busy}
                      aria-label="Elimina l'annotazione"
                      title="Elimina"
                    >
                      <TrashIcon />
                    </button>
                  </span>
                )}
              </div>
              {editing?.id === n.id ? (
                <div className="qn-edit">
                  <label htmlFor={`qn-edit-${n.id}`} className="visually-hidden">
                    Testo dell'annotazione
                  </label>
                  <textarea
                    id={`qn-edit-${n.id}`}
                    rows={3}
                    value={editing.body}
                    maxLength={MAX_CHARS}
                    autoFocus
                    onChange={(e) => setEditing({ id: n.id, body: e.target.value })}
                    onKeyDown={(e) => {
                      if (isSubmitKey(e)) {
                        e.preventDefault();
                        void saveEdit();
                      } else if (e.key === "Escape") {
                        e.preventDefault();
                        setEditing(null);
                      }
                    }}
                  />
                  <div className="row">
                    <button type="button" className="button primary small" onClick={saveEdit} disabled={busy || !editing.body.trim()}>
                      Salva
                    </button>
                    <button type="button" className="button quiet small" onClick={() => setEditing(null)} disabled={busy}>
                      Annulla
                    </button>
                  </div>
                </div>
              ) : (
                <p className="qn-body">{n.body}</p>
              )}
            </li>
          ))}
        </ul>
      )}
      {confirmDelete && (
        <ConfirmDialog
          title="Eliminare l'annotazione?"
          confirmLabel="Elimina l'annotazione"
          tone="danger"
          busy={busy}
          onConfirm={() => remove(confirmDelete)}
          onCancel={() => setConfirmDelete(null)}
        >
          <p className="qn-preview">{confirmDelete.body}</p>
          <p>L'annotazione viene eliminata definitivamente dal diario clinico.</p>
        </ConfirmDialog>
      )}
    </section>
  );
}
