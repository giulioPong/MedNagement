import { useCallback, useEffect, useMemo, useState } from "react";
import { api } from "../api/commands";
import { pickFiles } from "../api/dialogs";
import { useSafeSavePath } from "../components/useSafeSavePath";
import { DownloadIcon, TagBadge, TagPicker, ToothIcon, TrashIcon } from "../components/DocTag";
import { CopyValue } from "../components/CopyValue";
import { AllergyBanner, AnamnesisPanel } from "../components/Anamnesis";
import { ClinicalDiary } from "../components/ClinicalDiary";
import { Odontogram } from "../components/Odontogram";
import { FormSheet, PatientSheet, PrintArea } from "../components/Print";
import { PrivacyPanel } from "../components/PrivacyPanel";
import { TeethField } from "../components/TeethField";
import { todayIso } from "../dates";
import { DEFAULT_CONSENT, DEFAULT_PRIVACY, fillTemplate } from "../printTemplates";
import { formatTeeth } from "../teeth";
import {
  CATEGORY_TAGS,
  type CategoryTag,
  type CommandError,
  type DocumentInfo,
  type Patient,
  type PatientNote,
  type PatientTab,
  type UploadReport,
} from "../api/types";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { DocumentViewer } from "../components/DocumentViewer";
import { UploadDialog } from "../components/UploadDialog";
import { useFileDrop } from "../components/useFileDrop";
import { ClinicalSummaryLine, lastVisitOf, toTreatOf } from "../components/ClinicalSummaryLine";
import { formatAge, formatBytes, formatDate, formatDateTime } from "../format";
import { savedPatientTab, savePatientTab, useStudioName } from "../preferences";

const TABS: { id: PatientTab; label: string }[] = [
  { id: "overview", label: "Panoramica" },
  { id: "chart", label: "Odontogramma" },
  { id: "diary", label: "Diario clinico" },
  { id: "documents", label: "Documenti" },
];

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

function kindOf(mime: string): string {
  if (mime.startsWith("image/")) return "Immagine";
  if (mime === "application/pdf") return "PDF";
  if (mime === "application/dicom") return "Immagine DICOM";
  if (mime.startsWith("model/")) return "Modello 3D";
  return "File";
}

type Feedback = {
  tone: "info" | "warning" | "danger";
  text: string;
  items?: string[];
  undo?: () => void;
  /** Pulsante in più (es. "Carica il modulo firmato" dopo la stampa). */
  action?: { label: string; run: () => void };
};

/** Cosa si sta stampando. */
type Printing =
  | { kind: "sheet"; notes: PatientNote[] | null }
  | { kind: "consent" | "privacy"; text: string };

/**
 * Scheda del paziente: intestazione fissa (nome, azioni, allergie) e quattro tab: Panoramica
 * (dati, anamnesi, informativa privacy), Odontogramma, Diario clinico (visite) e Documenti.
 * Si riapre sull'ultima tab usata. "Stampa" prepara scheda e moduli da firmare.
 * Aprirla registra VIEW_PATIENT (una volta ogni 5 minuti per paziente, lo decide Rust).
 */
export function PatientScreen(props: {
  id: string;
  onBack: () => void;
  onEdit: (p: Patient) => void;
}) {
  const [patient, setPatient] = useState<Patient | null>(null);
  const [docs, setDocs] = useState<DocumentInfo[]>([]);
  const [filter, setFilter] = useState<CategoryTag | "Tutti">("Tutti");
  const [docSort, setDocSort] = useState<DocSort>(loadDocSort);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [feedback, setFeedback] = useState<Feedback | null>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [busy, setBusy] = useState<"export" | "delete" | "restore" | null>(null);
  const [viewer, setViewer] = useState<{ docs: DocumentInfo[]; index: number } | null>(null);
  const [tab, setTab] = useState<PatientTab>(savedPatientTab);
  const [pendingPaths, setPendingPaths] = useState<string[] | null>(null);
  const [printMenu, setPrintMenu] = useState(false);
  const [printing, setPrinting] = useState<Printing | null>(null);
  const [printJob, setPrintJob] = useState(0);
  const [teethEdit, setTeethEdit] = useState<{ id: string; teeth: number[] | null } | null>(null);
  const studio = useStudioName();
  const savePath = useSafeSavePath();
  const overlayOpen = confirmDelete || viewer !== null || pendingPaths !== null || savePath.dialog !== null;
  const { hovering } = useFileDrop(patient !== null && !patient.inTrash && !overlayOpen, setPendingPaths);

  const load = useCallback(async () => {
    try {
      const [p, d] = await Promise.all([api.getPatient(props.id), api.listDocuments(props.id)]);
      setPatient(p);
      setDocs(d);
      setLoadError(null);
    } catch (e) {
      setLoadError((e as CommandError).message);
    }
  }, [props.id]);

  useEffect(() => {
    void load();
  }, [load]);

  // Esc torna alla ricerca, se non si sta scrivendo e non c'è una finestra aperta
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement;
      if (e.key !== "Escape" || overlayOpen || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName)) return;
      props.onBack();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [overlayOpen, props]);

  const counts = useMemo(() => {
    const m = new Map<CategoryTag, number>();
    docs.forEach((d) => m.set(d.categoryTag, (m.get(d.categoryTag) ?? 0) + 1));
    return m;
  }, [docs]);
  // categoria rimasta vuota (documento spostato nel cestino): si torna a "Tutti"
  useEffect(() => {
    if (filter !== "Tutti" && !counts.has(filter)) setFilter("Tutti");
  }, [counts, filter]);
  const shown = useMemo(
    () => sortDocuments(filter === "Tutti" ? docs : docs.filter((d) => d.categoryTag === filter), docSort),
    [docs, filter, docSort],
  );

  function changeDocSort(s: DocSort) {
    setDocSort(s);
    try {
      localStorage.setItem(DOC_SORT_KEY, s);
    } catch {
      // non essenziale
    }
  }

  function chooseTab(t: PatientTab) {
    setTab(t);
    void savePatientTab(t);
  }

  function tabKeys(e: React.KeyboardEvent) {
    const i = TABS.findIndex((t) => t.id === tab);
    const next = e.key === "ArrowRight" ? i + 1 : e.key === "ArrowLeft" ? i - 1 : e.key === "Home" ? 0 : e.key === "End" ? TABS.length - 1 : null;
    if (next === null) return;
    e.preventDefault();
    const t = TABS[(next + TABS.length) % TABS.length].id;
    chooseTab(t);
    document.getElementById(`tab-${t}`)?.focus();
  }

  // ultima visita e richiamo nell'intestazione seguono le modifiche del diario
  const onNotesChange = useCallback(
    (notes: PatientNote[]) => setPatient((p) => (p ? { ...p, summary: { ...p.summary, ...lastVisitOf(notes) } } : p)),
    [],
  );

  async function startPrint(kind: "sheet" | "sheet-diary" | "consent" | "privacy") {
    if (!patient) return;
    setPrintMenu(false);
    setFeedback(null);
    try {
      if (kind === "sheet" || kind === "sheet-diary") {
        setPrinting({ kind: "sheet", notes: kind === "sheet-diary" ? await api.listNotes(patient.id) : null });
      } else {
        const t = await api.getPrintTemplates();
        const template = (kind === "consent" ? t.consent : t.privacy) ?? (kind === "consent" ? DEFAULT_CONSENT : DEFAULT_PRIVACY);
        setPrinting({ kind, text: fillTemplate(template, patient, studio) });
        const what = kind === "consent" ? "il consenso informato" : "l'informativa privacy";
        setFeedback({
          tone: "info",
          text: `Quando ${what} è firmato, scansionalo (o fotografalo) e caricalo nella scheda.`,
          action: { label: "Carica il modulo firmato", run: () => void uploadSigned(kind) },
        });
      }
      setPrintJob((j) => j + 1);
    } catch (e) {
      setFeedback({ tone: "danger", text: (e as CommandError).message });
    }
  }

  /** Scansione del modulo firmato: va tra i documenti (categoria Consenso); l'informativa si registra. */
  async function uploadSigned(kind: "consent" | "privacy") {
    if (!patient) return;
    const paths = await pickFiles();
    if (paths.length === 0) return;
    setFeedback(null);
    try {
      const r = await api.uploadDocuments(patient.id, paths.map((path) => ({ path, category: "Consenso" as const })));
      if (r.uploaded.length === 0) {
        setFeedback({ tone: "danger", text: "Il modulo non è stato caricato.", items: r.failed.map((f) => `${f.name}: ${f.message}`) });
        return;
      }
      if (kind === "privacy") {
        const privacy = await api.setPrivacy(patient.id, todayIso(), r.uploaded[0].id);
        setPatient((p) => (p ? { ...p, privacy } : p));
      }
      setDocs(await api.listDocuments(patient.id));
      setFeedback({
        tone: "info",
        text:
          kind === "privacy"
            ? `Informativa firmata caricata e registrata con la data di oggi (${formatDate(todayIso())}).`
            : "Consenso firmato caricato tra i documenti (categoria Consenso).",
      });
    } catch (e) {
      setFeedback({ tone: "danger", text: (e as CommandError).message });
    }
  }

  async function saveDocTeeth() {
    if (!teethEdit || teethEdit.teeth === null) return;
    try {
      const teeth = await api.setDocumentTeeth(teethEdit.id, teethEdit.teeth);
      setDocs((x) => x.map((d) => (d.id === teethEdit.id ? { ...d, teeth } : d)));
      setTeethEdit(null);
    } catch (e) {
      setFeedback({ tone: "danger", text: (e as CommandError).message });
    }
  }

  async function exportZip() {
    if (!patient) return;
    const dest = await savePath.pick(`${patient.lastName}_${patient.firstName}.zip`.replace(/\s+/g, "_"), "zip", "archivio ZIP");
    if (!dest) return;
    setBusy("export");
    setFeedback(null);
    try {
      const r = await api.exportPatientZip(patient.id, dest);
      setFeedback({
        tone: "warning",
        text: `Esportata in ${dest} la scheda completa (anagrafica, anamnesi e diario clinico, file 00_Scheda_paziente) ${
          r.documents === 0
            ? "senza documenti"
            : r.documents === 1
              ? `con 1 documento (${formatBytes(r.plainBytes)})`
              : `con ${r.documents} documenti (${formatBytes(r.plainBytes)})`
        }. Il file ZIP non è protetto da password: conservalo con cura e cancellalo quando non serve più.`,
      });
    } catch (e) {
      setFeedback({ tone: "danger", text: (e as CommandError).message });
    } finally {
      setBusy(null);
    }
  }

  async function chooseFiles() {
    const paths = await pickFiles();
    if (paths.length > 0) setPendingPaths(paths);
  }

  async function uploaded(r: UploadReport) {
    setPendingPaths(null);
    await load();
    setTab("documents");
    const ok = r.uploaded.length;
    const text =
      r.failed.length === 0
        ? `${ok === 1 ? "Aggiunto 1 documento" : `Aggiunti ${ok} documenti`}.`
        : `${ok === 1 ? "Aggiunto 1 documento" : `Aggiunti ${ok} documenti`}; ${r.failed.length} non ${r.failed.length === 1 ? "è stato aggiunto" : "sono stati aggiunti"}:`;
    setFeedback({
      tone: r.failed.length === 0 ? "info" : "warning",
      text,
      items: r.failed.map((f) => `${f.name}: ${f.message}`),
    });
  }

  async function changeCategory(d: DocumentInfo, category: CategoryTag) {
    if (category === d.categoryTag) return;
    try {
      await api.updateDocumentCategory(d.id, category);
      setDocs((x) => x.map((y) => (y.id === d.id ? { ...y, categoryTag: category } : y)));
    } catch (e) {
      setFeedback({ tone: "danger", text: (e as CommandError).message });
    }
  }

  /** Salva il file in chiaro dove si sceglie; restituisce l'esito da mostrare (anche nel visualizzatore). */
  async function downloadDocument(d: DocumentInfo): Promise<string | null> {
    const dot = d.originalFilename.lastIndexOf(".");
    const ext = dot > 0 ? d.originalFilename.slice(dot + 1).toLowerCase() : "";
    const dest = await savePath.pick(d.originalFilename, ext, ext ? `file ${ext.toUpperCase()}` : "file");
    if (!dest) return null;
    setBusy("export");
    setFeedback(null);
    try {
      await api.exportDocument(d.id, dest);
      const text = `“${d.originalFilename}” salvato in ${dest}. Il file non è cifrato: conservalo con cura e cancellalo quando non serve più.`;
      setFeedback({ tone: "warning", text });
      return text;
    } catch (e) {
      const text = (e as CommandError).message;
      setFeedback({ tone: "danger", text });
      return text;
    } finally {
      setBusy(null);
    }
  }

  /** Denti di un documento dal visualizzatore: aggiorna l'elenco e il visualizzatore aperto. */
  async function saveTeethOf(d: DocumentInfo, teeth: number[]) {
    const saved = await api.setDocumentTeeth(d.id, teeth);
    const upd = (x: DocumentInfo) => (x.id === d.id ? { ...x, teeth: saved } : x);
    setDocs((list) => list.map(upd));
    setViewer((v) => (v ? { ...v, docs: v.docs.map(upd) } : v));
  }

  async function trashDocument(d: DocumentInfo) {
    try {
      await api.deleteDocument(d.id);
      setDocs((x) => x.filter((y) => y.id !== d.id));
      setFeedback({
        tone: "info",
        text: `“${d.originalFilename}” spostato nel cestino.`,
        undo: async () => {
          try {
            await api.restoreDocument(d.id);
            setFeedback(null);
            await load();
          } catch (e) {
            setFeedback({ tone: "danger", text: (e as CommandError).message });
          }
        },
      });
    } catch (e) {
      setFeedback({ tone: "danger", text: (e as CommandError).message });
    }
  }

  async function deletePatient() {
    if (!patient) return;
    setBusy("delete");
    try {
      await api.deletePatient(patient.id);
      props.onBack();
    } catch (e) {
      setConfirmDelete(false);
      setFeedback({ tone: "danger", text: (e as CommandError).message });
    } finally {
      setBusy(null);
    }
  }

  async function restorePatient() {
    if (!patient) return;
    setBusy("restore");
    try {
      await api.restorePatient(patient.id);
      await load();
    } catch (e) {
      setFeedback({ tone: "danger", text: (e as CommandError).message });
    } finally {
      setBusy(null);
    }
  }

  if (loadError) {
    return (
      <section className="patient">
        <button type="button" className="button quiet back" onClick={props.onBack}>
          Torna alla ricerca
        </button>
        <p className="callout danger" role="alert">
          {loadError}
        </p>
      </section>
    );
  }
  if (!patient) return <section className="patient" aria-busy="true" />;

  return (
    <section className="patient">
      <button type="button" className="button quiet back" onClick={props.onBack}>
        Torna alla ricerca
      </button>

      {patient.inTrash && (
        <div className="callout warning">
          <span>Questa scheda è nel cestino insieme ai suoi documenti. Ripristinala per consultarli.</span>
          <button type="button" className="button small" onClick={restorePatient} disabled={busy !== null}>
            Ripristina la scheda
          </button>
        </div>
      )}

      <header className="patient-head">
        <div>
          <h1>
            {patient.lastName} {patient.firstName}
          </h1>
          <p className="patient-sub">
            {formatAge(patient.birthDate)}
            {patient.fiscalCode && <span className="mono-ish"> · {patient.fiscalCode}</span>}
          </p>
          <ClinicalSummaryLine summary={{ ...patient.summary, toTreat: toTreatOf(patient.chart) }} showAllergies={false} />
        </div>
        {!patient.inTrash && (
          <div className="patient-actions">
            <button type="button" className="button" onClick={() => props.onEdit(patient)}>
              Modifica dati
            </button>
            <span className="print-menu-wrap">
              <button type="button" className="button" aria-haspopup="menu" aria-expanded={printMenu} onClick={() => setPrintMenu((m) => !m)}>
                Stampa ▾
              </button>
              {printMenu && (
                <span className="print-menu" role="menu">
                  <button type="button" role="menuitem" onClick={() => startPrint("sheet")}>
                    Scheda del paziente
                  </button>
                  <button type="button" role="menuitem" onClick={() => startPrint("sheet-diary")}>
                    Scheda con il diario clinico
                  </button>
                  <button type="button" role="menuitem" onClick={() => startPrint("consent")}>
                    Consenso informato
                  </button>
                  <button type="button" role="menuitem" onClick={() => startPrint("privacy")}>
                    Informativa privacy
                  </button>
                </span>
              )}
            </span>
            <button
              type="button"
              className="button"
              onClick={exportZip}
              disabled={busy !== null}
              title="Scheda completa (anagrafica, anamnesi, diario clinico) e documenti: per le richieste di accesso o portabilità dei dati"
            >
              {busy === "export" && <span className="spinner" aria-hidden="true" />}
              Esporta in ZIP
            </button>
            <button type="button" className="button quiet danger-text" onClick={() => setConfirmDelete(true)}>
              Sposta nel cestino
            </button>
          </div>
        )}
      </header>

      <AllergyBanner allergies={patient.anamnesis.allergies} />

      {feedback && (
        <div className={`callout ${feedback.tone}`} role="status">
          <div>
            <span>{feedback.text}</span>
            {feedback.items && feedback.items.length > 0 && (
              <ul className="feedback-items">
                {feedback.items.map((it, i) => (
                  <li key={i}>{it}</li>
                ))}
              </ul>
            )}
          </div>
          <span className="row">
            {feedback.undo && (
              <button type="button" className="button small" onClick={feedback.undo}>
                Annulla
              </button>
            )}
            {feedback.action && (
              <button type="button" className="button small primary" onClick={feedback.action.run}>
                {feedback.action.label}
              </button>
            )}
            <button type="button" className="button quiet small" onClick={() => setFeedback(null)}>
              Chiudi
            </button>
          </span>
        </div>
      )}

      <div className="patient-tabs" role="tablist" aria-label="Sezioni della scheda" onKeyDown={tabKeys}>
        {TABS.map((t) => (
          <button
            key={t.id}
            id={`tab-${t.id}`}
            type="button"
            role="tab"
            aria-selected={tab === t.id}
            aria-controls={`panel-${t.id}`}
            tabIndex={tab === t.id ? 0 : -1}
            className={tab === t.id ? "patient-tab on" : "patient-tab"}
            onClick={() => chooseTab(t.id)}
          >
            {t.label}
            {t.id === "documents" && <span className="count">{docs.length}</span>}
          </button>
        ))}
      </div>

      {tab === "overview" && (
        <div className="tab-panel" role="tabpanel" id="panel-overview" aria-labelledby="tab-overview">
          <section className="personal" aria-labelledby="personal-title">
            <h2 id="personal-title">Dati anagrafici</h2>
            <dl className="facts">
              <div>
                <dt>Nascita</dt>
                <dd>
                  {formatDate(patient.birthDate)}, {formatAge(patient.birthDate)}
                </dd>
              </div>
              <div>
                <dt>Luogo di nascita</dt>
                <dd className={patient.birthPlace || patient.birthPlaceCode ? undefined : "unset"}>
                  {patient.birthPlace ?? (patient.birthPlaceCode ? `codice ${patient.birthPlaceCode}` : "non indicato")}
                </dd>
              </div>
              <div>
                <dt>Sesso</dt>
                <dd className={patient.sex ? undefined : "unset"}>
                  {patient.sex === "M" ? "maschio" : patient.sex === "F" ? "femmina" : "non indicato"}
                </dd>
              </div>
              <div>
                <dt>Codice fiscale</dt>
                <dd className={patient.fiscalCode ? "mono-ish" : "unset"}>
                  {patient.fiscalCode ? <CopyValue value={patient.fiscalCode} label="Codice fiscale" /> : "non indicato"}
                </dd>
              </div>
              <div>
                <dt>Cellulare</dt>
                <dd className={patient.phone ? undefined : "unset"}>
                  {patient.phone ? <CopyValue value={patient.phone} label="Cellulare" /> : "non indicato"}
                </dd>
              </div>
              <div>
                <dt>Email</dt>
                <dd className={patient.email ? undefined : "unset"}>
                  {patient.email ? <CopyValue value={patient.email} label="Email" /> : "non indicata"}
                </dd>
              </div>
              <div className="fact-wide">
                <dt>Indirizzo</dt>
                <dd className={patient.address ? undefined : "unset"}>
                  {patient.address ? <CopyValue value={patient.address} label="Indirizzo" /> : "non indicato"}
                </dd>
              </div>
            </dl>
            <p className="record-dates">
              Scheda creata il {formatDateTime(Date.parse(patient.createdAt))}
              {patient.updatedAt && patient.updatedAt !== patient.createdAt && (
                <> · ultima modifica il {formatDateTime(Date.parse(patient.updatedAt))}</>
              )}
            </p>
          </section>
          <AnamnesisPanel
            patientId={patient.id}
            value={patient.anamnesis}
            readOnly={patient.inTrash}
            onSaved={(a) => setPatient((p) => (p ? { ...p, anamnesis: a } : p))}
          />
          <PrivacyPanel
            patient={patient}
            docs={docs}
            readOnly={patient.inTrash}
            onChanged={(privacy) => setPatient((p) => (p ? { ...p, privacy } : p))}
            onPrint={() => void startPrint("privacy")}
            onUploadSigned={() => void uploadSigned("privacy")}
            onOpenDocument={(d) => setViewer({ docs: [d], index: 0 })}
          />
        </div>
      )}

      {tab === "chart" && (
        <div className="tab-panel" role="tabpanel" id="panel-chart" aria-labelledby="tab-chart">
          <Odontogram
            key={patient.id}
            patientId={patient.id}
            chart={patient.chart}
            readOnly={patient.inTrash}
            docs={docs}
            onChartChange={(chart) => setPatient((p) => (p ? { ...p, chart } : p))}
            onOpenDocuments={(list, index) => setViewer({ docs: list, index })}
          />
        </div>
      )}

      {tab === "diary" && (
        <div className="tab-panel" role="tabpanel" id="panel-diary" aria-labelledby="tab-diary">
          <ClinicalDiary
            key={patient.id}
            patientId={patient.id}
            readOnly={patient.inTrash}
            docs={docs}
            onOpenDocuments={(list, index) => setViewer({ docs: list, index })}
            onNotesChange={onNotesChange}
          />
        </div>
      )}

      {tab === "documents" && (
      <div className="tab-panel" role="tabpanel" id="panel-documents" aria-labelledby="tab-documents">
      <section className="documents" aria-labelledby="docs-title">
        <div className="docs-head">
          <h2 id="docs-title" className="visually-hidden">
            Documenti
          </h2>
          {!patient.inTrash && (
            <button type="button" className="button primary" onClick={chooseFiles}>
              Aggiungi documenti
            </button>
          )}
        </div>
        {!patient.inTrash && (
          <p className="hint">Puoi anche trascinare file o cartelle in questa finestra.</p>
        )}
        {docs.length === 0 ? (
          <p className="empty">Nessun documento in questa scheda.</p>
        ) : (
          <>
            <div className="docs-tools">
            <div className="filters" role="radiogroup" aria-label="Categoria">
              {(["Tutti", ...CATEGORY_TAGS] as const)
                .filter((t) => t === "Tutti" || counts.has(t))
                .map((t) => (
                  <button
                    key={t}
                    type="button"
                    role="radio"
                    aria-checked={filter === t}
                    className={filter === t ? "chip on" : "chip"}
                    onClick={() => setFilter(t)}
                  >
                    {t} <span className="count">{t === "Tutti" ? docs.length : counts.get(t)}</span>
                  </button>
                ))}
            </div>
            {docs.length > 1 && (
              <label className="sort-select">
                <span>Ordina per</span>
                <select value={docSort} onChange={(e) => changeDocSort(e.target.value as DocSort)}>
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
                  <button
                    type="button"
                    className="doc-open"
                    onClick={() => setViewer({ docs: shown, index: i })}
                    aria-label={`Apri ${d.originalFilename}`}
                  >
                    <span className="doc-name">{d.originalFilename}</span>
                    <span className="doc-meta">
                      {kindOf(d.mimeType)}, {formatBytes(d.sizeBytes)}, aggiunto il {formatDate(d.createdAt)}
                      {d.teeth.length > 0 && <>, denti {formatTeeth(d.teeth)}</>}
                    </span>
                  </button>
                  {patient.inTrash && (
                    <div className="doc-actions">
                      <TagBadge tag={d.categoryTag} />
                    </div>
                  )}
                  {!patient.inTrash && (
                    <div className="doc-actions">
                      <TagPicker
                        tag={d.categoryTag}
                        label={`Categoria di ${d.originalFilename}`}
                        onChange={(t) => changeCategory(d, t)}
                      />
                      <button
                        type="button"
                        className={d.teeth.length > 0 ? "icon-button has-value" : "icon-button"}
                        onClick={() => setTeethEdit(teethEdit?.id === d.id ? null : { id: d.id, teeth: d.teeth })}
                        aria-expanded={teethEdit?.id === d.id}
                        aria-label={`Denti di ${d.originalFilename}${d.teeth.length > 0 ? `: ${formatTeeth(d.teeth)}` : ""}`}
                        title={d.teeth.length > 0 ? `Denti: ${formatTeeth(d.teeth)}` : "Indica i denti a cui si riferisce"}
                      >
                        <ToothIcon />
                      </button>
                      <button
                        type="button"
                        className="icon-button"
                        onClick={() => void downloadDocument(d)}
                        disabled={busy !== null}
                        aria-label={`Scarica ${d.originalFilename}`}
                        title="Scarica il file"
                      >
                        <DownloadIcon />
                      </button>
                      <button
                        type="button"
                        className="icon-button danger"
                        onClick={() => trashDocument(d)}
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
                        void saveDocTeeth();
                      }}
                    >
                      <TeethField id={`doc-teeth-${d.id}`} value={d.teeth} onChange={(t) => setTeethEdit({ id: d.id, teeth: t })} />
                      <span className="row">
                        <button type="submit" className="button primary small" disabled={teethEdit.teeth === null}>
                          Salva
                        </button>
                        <button type="button" className="button quiet small" onClick={() => setTeethEdit(null)}>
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
      </div>
      )}

      {hovering && (
        <div className="drop-overlay" aria-hidden="true">
          <p>
            Rilascia per aggiungere alla scheda di {patient.lastName} {patient.firstName}
          </p>
        </div>
      )}

      {pendingPaths && (
        <UploadDialog
          patientId={patient.id}
          patientName={`${patient.lastName} ${patient.firstName}`}
          paths={pendingPaths}
          initialTag={filter === "Tutti" ? null : filter}
          onDone={uploaded}
          onCancel={() => setPendingPaths(null)}
        />
      )}

      {printing && (
        <PrintArea job={printJob}>
          {printing.kind === "sheet" ? (
            <PatientSheet studio={studio} patient={patient} notes={printing.notes} docs={docs} />
          ) : (
            <FormSheet studio={studio} title={printing.kind === "consent" ? "Consenso informato" : "Informativa privacy"} text={printing.text} />
          )}
        </PrintArea>
      )}

      {viewer && viewer.docs[viewer.index] && (
        <DocumentViewer
          docs={viewer.docs}
          index={viewer.index}
          onIndex={(index) => setViewer((v) => (v ? { ...v, index } : v))}
          onClose={() => setViewer(null)}
          onDownload={patient.inTrash ? undefined : downloadDocument}
          onSaveTeeth={patient.inTrash ? undefined : saveTeethOf}
        />
      )}

      {confirmDelete && (
        <ConfirmDialog
          title={`Spostare nel cestino la scheda di ${patient.lastName} ${patient.firstName}?`}
          confirmLabel="Sposta nel cestino"
          tone="danger"
          busy={busy === "delete"}
          onConfirm={deletePatient}
          onCancel={() => setConfirmDelete(false)}
        >
          <p>
            {docs.length === 0
              ? "La scheda non ha documenti."
              : docs.length === 1
                ? "Con la scheda va nel cestino anche il suo documento."
                : `Con la scheda vanno nel cestino anche i suoi ${docs.length} documenti.`}{" "}
            Dal cestino si può ripristinare tutto in qualsiasi momento: nulla viene eliminato da solo.
          </p>
        </ConfirmDialog>
      )}
      {savePath.dialog}
    </section>
  );
}
