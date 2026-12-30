import { useEffect, useMemo, useState } from "react";
import { errorMessage } from "../../api/client";
import { CATEGORY_TAGS, type CategoryTag, type DocumentInfo } from "../../api/types";
import { DownloadIcon, TagBadge, TagPicker, ToothIcon, TrashIcon } from "../../components/DocTag";
import { TeethField } from "../../components/TeethField";
import { formatBytes, formatDate } from "../../format";
import { formatTeeth } from "../../teeth";
import { confirmDiscardDraft, useUnsavedChanges } from "../../unsaved";
import { pendingKey, type usePatientActions } from "./usePatientActions";

type DocSort = "newest" | "oldest" | "name" | "category" | "largest";
const DOC_SORT_KEY = "mednagement.documentSort";
const DOC_SORTS: { id: DocSort; label: string }[] = [
  { id: "newest", label: "Più recenti" },
  { id: "oldest", label: "Meno recenti" },
  { id: "name", label: "Nome (A-Z)" },
  { id: "category", label: "Categoria" },
  { id: "largest", label: "Più grandi" },
];

function loadDocSort(): DocSort {
  try {
    const v = localStorage.getItem(DOC_SORT_KEY);
    if (DOC_SORTS.some((s) => s.id === v)) return v as DocSort;
  } catch {
    // archiviazione del browser non disponibile: si usa l'ordine di serie
  }
  return "newest";
}

function saveDocSort(s: DocSort) {
  try {
    localStorage.setItem(DOC_SORT_KEY, s);
  } catch {
    // non essenziale
  }
}

const byName = new Intl.Collator("it", { sensitivity: "base", numeric: true });
const newestFirst = (a: DocumentInfo, b: DocumentInfo) => b.createdAt.localeCompare(a.createdAt);

/** Documenti nell'ordine scelto; a parità, i più recenti prima. */
function sortDocuments(docs: DocumentInfo[], sort: DocSort): DocumentInfo[] {
  const out = [...docs];
  switch (sort) {
    case "newest":
      return out.sort(newestFirst);
    case "oldest":
      return out.sort((a, b) => a.createdAt.localeCompare(b.createdAt));
    case "name":
      return out.sort((a, b) => byName.compare(a.originalFilename, b.originalFilename) || newestFirst(a, b));
    case "category":
      return out.sort(
        (a, b) => CATEGORY_TAGS.indexOf(a.categoryTag) - CATEGORY_TAGS.indexOf(b.categoryTag) || newestFirst(a, b),
      );
    case "largest":
      return out.sort((a, b) => b.sizeBytes - a.sizeBytes || newestFirst(a, b));
  }
}

/** Tipo di file a parole, per la riga del documento. */
function fileKindLabel(mime: string): string {
  if (mime.startsWith("image/")) return "Immagine";
  if (mime === "application/pdf") return "PDF";
  if (mime === "application/dicom") return "Immagine DICOM";
  if (mime.startsWith("model/")) return "Modello 3D";
  return "File";
}

export type DocFilter = CategoryTag | "Tutti";

type Actions = Pick<
  ReturnType<typeof usePatientActions>,
  "changeCategory" | "downloadDocument" | "trashDocument" | "saveDocumentTeeth" | "isPending" | "setFeedback"
>;

/**
 * Tab "Documenti": filtro per categoria, ordinamento, e per ogni documento categoria, denti,
 * download e cestino. Il filtro sta nella scheda (vale anche come categoria proposta per i
 * file trascinati); le azioni arrivano da `usePatientActions`.
 */
export function DocumentsTab(props: {
  docs: DocumentInfo[];
  readOnly: boolean;
  filter: DocFilter;
  onFilterChange: (f: DocFilter) => void;
  onAdd: () => void;
  onOpen: (list: DocumentInfo[], index: number) => void;
  actions: Actions;
}) {
  const { docs, filter, onFilterChange, actions } = props;
  const { isPending } = actions;
  const [docSort, setDocSort] = useState<DocSort>(loadDocSort);
  const [teethEdit, setTeethEdit] = useState<{ id: string; teeth: number[] | null } | null>(null);

  // vale anche mentre i numeri scritti non sono ancora validi (`teeth === null`)
  const teethDoc = teethEdit && docs.find((d) => d.id === teethEdit.id);
  const teethDirty = !!teethDoc && (teethEdit.teeth === null || teethEdit.teeth.join(",") !== teethDoc.teeth.join(","));
  useUnsavedChanges(teethDirty);

  const counts = useMemo(() => {
    const m = new Map<CategoryTag, number>();
    docs.forEach((d) => m.set(d.categoryTag, (m.get(d.categoryTag) ?? 0) + 1));
    return m;
  }, [docs]);
  // categoria rimasta vuota (documento spostato nel cestino): si torna a "Tutti"
  useEffect(() => {
    if (filter !== "Tutti" && !counts.has(filter)) onFilterChange("Tutti");
  }, [counts, filter, onFilterChange]);
  const shown = useMemo(
    () => sortDocuments(filter === "Tutti" ? docs : docs.filter((d) => d.categoryTag === filter), docSort),
    [docs, filter, docSort],
  );

  async function saveTeeth(d: DocumentInfo) {
    if (teethEdit?.id !== d.id || teethEdit.teeth === null) return;
    try {
      if (await actions.saveDocumentTeeth(d, teethEdit.teeth)) setTeethEdit(null);
    } catch (e) {
      actions.setFeedback({ tone: "danger", text: errorMessage(e) });
    }
  }

  return (
    <section className="documents" aria-labelledby="docs-title">
      <div className="docs-head">
        <h2 id="docs-title" className="visually-hidden">
          Documenti
        </h2>
        {!props.readOnly && (
          <span className="row">
            <button type="button" className="button primary" onClick={props.onAdd}>
              Aggiungi documenti
            </button>
          </span>
        )}
      </div>
      {!props.readOnly && <p className="hint">Puoi anche trascinare file o cartelle in questa finestra, o inviarli dal telefono ("Collega telefono", in alto).</p>}
      {docs.length === 0 ? (
        <p className="empty">Nessun documento in questa scheda.</p>
      ) : (
        <>
          <div className="docs-tools">
            {/* pulsanti che si accendono (non radio): si passa dall'uno all'altro con Tab */}
            <div className="filters" role="group" aria-label="Mostra la categoria">
              {(["Tutti", ...CATEGORY_TAGS] as const)
                .filter((t) => t === "Tutti" || counts.has(t))
                .map((t) => (
                  <button
                    key={t}
                    type="button"
                    aria-pressed={filter === t}
                    className={filter === t ? "chip on" : "chip"}
                    onClick={() => onFilterChange(t)}
                  >
                    {t} <span className="count">{t === "Tutti" ? docs.length : counts.get(t)}</span>
                  </button>
                ))}
            </div>
            {docs.length > 1 && (
              <label className="sort-select">
                <span>Ordina per</span>
                <select
                  value={docSort}
                  onChange={(e) => {
                    const s = e.target.value as DocSort;
                    setDocSort(s);
                    saveDocSort(s);
                  }}
                >
                  {DOC_SORTS.map((o) => (
                    <option key={o.id} value={o.id}>
                      {o.label}
                    </option>
                  ))}
                </select>
              </label>
            )}
          </div>
          <ul className="doc-list">
            {shown.map((d, i) => (
              <li key={d.id} className="doc">
                <button type="button" className="doc-open" onClick={() => props.onOpen(shown, i)} aria-label={`Apri ${d.originalFilename}`}>
                  <span className="doc-name">{d.originalFilename}</span>
                  <span className="doc-meta">
                    {fileKindLabel(d.mimeType)}, {formatBytes(d.sizeBytes)}, aggiunto il {formatDate(d.createdAt)}
                    {d.teeth.length > 0 && <>, denti {formatTeeth(d.teeth)}</>}
                  </span>
                </button>
                {props.readOnly ? (
                  <div className="doc-actions">
                    <TagBadge tag={d.categoryTag} />
                  </div>
                ) : (
                  <div className="doc-actions">
                    <TagPicker
                      tag={d.categoryTag}
                      label={`Categoria di ${d.originalFilename}`}
                      onChange={(t) => void actions.changeCategory(d, t)}
                      disabled={isPending(pendingKey.category(d.id))}
                    />
                    <button
                      type="button"
                      className={d.teeth.length > 0 ? "icon-button has-value" : "icon-button"}
                      onClick={() =>
                        void confirmDiscardDraft(teethDirty).then((ok) => ok && setTeethEdit(teethEdit?.id === d.id ? null : { id: d.id, teeth: d.teeth }))
                      }
                      aria-expanded={teethEdit?.id === d.id}
                      aria-label={`Denti di ${d.originalFilename}${d.teeth.length > 0 ? `: ${formatTeeth(d.teeth)}` : ""}`}
                      title={d.teeth.length > 0 ? `Denti: ${formatTeeth(d.teeth)}` : "Indica i denti a cui si riferisce"}
                    >
                      <ToothIcon />
                    </button>
                    <button
                      type="button"
                      className="icon-button"
                      onClick={() => void actions.downloadDocument(d)}
                      disabled={isPending(pendingKey.download(d.id))}
                      aria-label={`Scarica ${d.originalFilename}`}
                      title="Scarica il file"
                    >
                      <DownloadIcon />
                    </button>
                    <button
                      type="button"
                      className="icon-button danger"
                      onClick={() => void actions.trashDocument(d)}
                      disabled={isPending(pendingKey.trash(d.id))}
                      aria-label={`Sposta nel cestino ${d.originalFilename}`}
                      title="Sposta nel cestino"
                    >
                      <TrashIcon />
                    </button>
                  </div>
                )}
                {teethEdit?.id === d.id && (
                  <form
                    className="doc-teeth"
                    onSubmit={(e) => {
                      e.preventDefault();
                      void saveTeeth(d);
                    }}
                  >
                    <TeethField id={`doc-teeth-${d.id}`} value={d.teeth} onChange={(t) => setTeethEdit({ id: d.id, teeth: t })} />
                    <span className="row">
                      <button
                        type="submit"
                        className="button primary small"
                        disabled={teethEdit.teeth === null || isPending(pendingKey.teeth(d.id))}
                      >
                        Salva
                      </button>
                      <button type="button" className="button quiet small" onClick={() => void confirmDiscardDraft(teethDirty).then((ok) => ok && setTeethEdit(null))}>
                        Annulla
                      </button>
                    </span>
                  </form>
                )}
              </li>
            ))}
          </ul>
        </>
      )}
    </section>
  );
}
