import { useEffect, useRef, useState } from "react";
import { on } from "../api/client";
import { api, EVENTS } from "../api/commands";
import { CATEGORY_TAGS, type CategoryTag, type CommandError, type Progress, type UploadReport } from "../api/types";

function baseName(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).pop() ?? path;
}

const SHOWN_NAMES = 6;

/**
 * Caricamento dei file trascinati o scelti: categoria, avanzamento, esito. Le cartelle
 * vengono importate con tutto il loro contenuto (lo fa Rust). Mentre carica non si chiude:
 * Rust non ha un'interruzione a metà, e chiudere farebbe solo perdere l'avanzamento.
 */
export function UploadDialog(props: {
  patientId: string;
  patientName: string;
  paths: string[];
  initialTag: CategoryTag | null;
  onDone: (report: UploadReport) => void;
  onCancel: () => void;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const [tag, setTag] = useState<CategoryTag | null>(props.initialTag);
  const [busy, setBusy] = useState(false);
  const [progress, setProgress] = useState<Progress | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const d = ref.current;
    if (d && !d.open) d.showModal();
    return () => d?.close();
  }, []);

  async function upload() {
    if (!tag || busy) return;
    setBusy(true);
    setError(null);
    const unlisten = await on<Progress>(EVENTS.uploadProgress, setProgress);
    try {
      props.onDone(await api.uploadDocuments(props.patientId, props.paths, tag));
    } catch (e) {
      setError((e as CommandError).message);
      setBusy(false);
    } finally {
      unlisten();
    }
  }

  const names = props.paths.map(baseName);
  return (
    <dialog
      ref={ref}
      className="dialog upload-dialog"
      aria-labelledby="upload-title"
      onCancel={(e) => {
        e.preventDefault();
        if (!busy) props.onCancel();
      }}
    >
      <h2 id="upload-title">
        {props.paths.length === 1 ? "Aggiungi un elemento" : `Aggiungi ${props.paths.length} elementi`} alla scheda di{" "}
        {props.patientName}
      </h2>
      <ul className="upload-names">
        {names.slice(0, SHOWN_NAMES).map((n, i) => (
          <li key={i}>{n}</li>
        ))}
        {names.length > SHOWN_NAMES && <li className="more">e altri {names.length - SHOWN_NAMES}</li>}
      </ul>
      <p className="hint">Le cartelle vengono aggiunte con tutti i file che contengono.</p>

      <fieldset className="tag-picker" disabled={busy}>
        <legend>Categoria</legend>
        {CATEGORY_TAGS.map((t) => (
          <label key={t} className={tag === t ? "chip on" : "chip"}>
            <input type="radio" name="tag" value={t} checked={tag === t} onChange={() => setTag(t)} />
            {t}
          </label>
        ))}
      </fieldset>

      <div aria-live="polite" className="upload-status">
        {busy && (
          <>
            <progress value={progress?.done ?? 0} max={progress?.total || 1} />
            <span>{progress ? `Caricati ${progress.done} di ${progress.total}` : "Preparazione dei file…"}</span>
          </>
        )}
        {error && (
          <p className="callout danger" role="alert">
            {error}
          </p>
        )}
      </div>

      <div className="dialog-actions">
        <button type="button" className="button" onClick={props.onCancel} disabled={busy}>
          Annulla
        </button>
        <button type="button" className="button primary" onClick={upload} disabled={!tag || busy} autoFocus={tag !== null}>
          {busy && <span className="spinner" aria-hidden="true" />}
          {tag ? `Aggiungi come ${tag}` : "Scegli una categoria"}
        </button>
      </div>
    </dialog>
  );
}
