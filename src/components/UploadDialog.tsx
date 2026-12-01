import { useEffect, useRef, useState } from "react";
import { on } from "../api/client";
import { api, EVENTS } from "../api/commands";
import { CATEGORY_TAGS, type CategoryTag, type CommandError, type Progress, type UploadReport } from "../api/types";
import { TagPicker } from "./DocTag";

function baseName(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).pop() ?? path;
}

/** Senza estensione: probabilmente una cartella (si importa con tutto il contenuto). */
function looksLikeFolder(name: string): boolean {
  return !/\.[a-z0-9]{1,5}$/i.test(name);
}

/**
 * Categoria proposta dal nome del file: parole tipiche ("panoramica", "consenso"…) e
 * estensioni (STL e PLY sono scansioni 3D, JPEG e HEIC di solito foto). `null` se non si
 * può dire: allora sceglie chi carica.
 */
export function guessCategory(name: string): CategoryTag | null {
  // `_`, spazi, punti e cifre separano le parole ("OPT_rossi", "IMG_2034")
  const n = ` ${name.toLowerCase().replace(/[^a-zà-ù]+/g, " ")} `;
  const ext = name.toLowerCase().match(/\.([a-z0-9]+)$/)?.[1] ?? "";
  const rules: [boolean, CategoryTag][] = [
    [/panoram| opt |ortopan/.test(n), "Panoramica"],
    [/endoral|periapic|bite ?wing| endo |sensore/.test(n), "Endorale"],
    // "scansione" no: di solito è un documento di carta scansionato
    [["stl", "ply", "obj", "3mf"].includes(ext) || / scan |intraoral/.test(n), "Scan 3D"],
    [/consens/.test(n), "Consenso"],
    [/preventiv/.test(n), "Preventivo"],
    [/certificat/.test(n), "Certificato"],
    [/refert/.test(n), "Referto"],
    [["jpg", "jpeg", "heic", "heif"].includes(ext) || / foto | img | dsc /.test(n), "Foto"],
  ];
  return rules.find(([hit]) => hit)?.[1] ?? null;
}

const SHOWN_ROWS = 200;

/**
 * Caricamento dei file trascinati o scelti: una categoria per elemento (proposta dal nome
 * del file, si cambia con un clic, oppure "tutti in…"), avanzamento, esito. Le cartelle
 * vengono importate con tutto il loro contenuto, nella categoria scelta per la cartella.
 * Mentre carica non si chiude: Rust non ha un'interruzione a metà.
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
  const [tags, setTags] = useState<(CategoryTag | null)[]>(() =>
    props.paths.map((p) => props.initialTag ?? guessCategory(baseName(p))),
  );
  const [busy, setBusy] = useState(false);
  const [progress, setProgress] = useState<Progress | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const d = ref.current;
    if (d && !d.open) d.showModal();
    return () => d?.close();
  }, []);

  const missing = tags.filter((t) => t === null).length;
  const guessed = props.initialTag === null && tags.some((t) => t !== null);
  const allSame = tags.every((t) => t !== null && t === tags[0]) ? tags[0] : null;

  async function upload() {
    if (missing > 0 || busy) return;
    setBusy(true);
    setError(null);
    const unlisten = await on<Progress>(EVENTS.uploadProgress, setProgress);
    try {
      const items = props.paths.map((path, i) => ({ path, category: tags[i]! }));
      props.onDone(await api.uploadDocuments(props.patientId, items));
    } catch (e) {
      setError((e as CommandError).message);
      setBusy(false);
    } finally {
      unlisten();
    }
  }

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

      {props.paths.length > 1 && (
        <fieldset className="tag-picker" disabled={busy}>
          <legend>Tutti nella stessa categoria</legend>
          {CATEGORY_TAGS.map((t) => (
            <label key={t} className={allSame === t ? "chip on" : "chip"}>
              <input type="radio" name="all-tags" value={t} checked={allSame === t} onChange={() => setTags(tags.map(() => t))} />
              {t}
            </label>
          ))}
        </fieldset>
      )}

      <p className="hint">
        {props.paths.length > 1 ? "Oppure scegli la categoria di ogni elemento. " : ""}
        {guessed ? "Le categorie già indicate sono proposte dal nome del file: controllale. " : ""}
        Le cartelle vengono aggiunte con tutti i file che contengono.
      </p>
      <ul className="upload-rows">
        {props.paths.slice(0, SHOWN_ROWS).map((p, i) => {
          const name = baseName(p);
          return (
            <li key={i} className="upload-row">
              <span className="upload-name">
                {looksLikeFolder(name) && (
                  <span className="upload-folder" aria-label="Cartella">
                    📁
                  </span>
                )}
                {name}
              </span>
              <TagPicker
                tag={tags[i]}
                label={`Categoria di ${name}`}
                disabled={busy}
                onChange={(t) => setTags((x) => x.map((y, j) => (j === i ? t : y)))}
              />
            </li>
          );
        })}
        {props.paths.length > SHOWN_ROWS && (
          <li className="more">e altri {props.paths.length - SHOWN_ROWS}: scegli per loro "Tutti nella stessa categoria"</li>
        )}
      </ul>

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
        <button type="button" className="button primary" onClick={upload} disabled={missing > 0 || busy} autoFocus={missing === 0}>
          {busy && <span className="spinner" aria-hidden="true" />}
          {missing === 0
            ? allSame
              ? `Aggiungi come ${allSame}`
              : "Aggiungi"
            : missing === 1
              ? "Scegli la categoria mancante"
              : `Scegli ${missing} categorie mancanti`}
        </button>
      </div>
    </dialog>
  );
}
