import { useEffect, useState } from "react";
import { pickFiles } from "../api/dialogs";
import { CopyValue } from "../components/CopyValue";
import { AllergyBanner, AnamnesisPanel } from "../components/Anamnesis";
import { ClinicalDiary } from "../components/ClinicalDiary";
import { Odontogram } from "../components/Odontogram";
import { FormSheet, PatientSheet, PrintArea } from "../components/Print";
import { PrivacyPanel } from "../components/PrivacyPanel";
import type { DocumentInfo, Patient, PatientTab, UploadReport } from "../api/types";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { DocumentViewer } from "../components/DocumentViewer";
import { UploadDialog } from "../components/UploadDialog";
import { useFileDrop } from "../components/useFileDrop";
import { ClinicalSummaryLine, toTreatOf } from "../components/ClinicalSummaryLine";
import { formatAge, formatDate, formatDateTime } from "../format";
import { savedPatientTab, savePatientTab, useStudioName } from "../preferences";
import { PrintMenu } from "../components/PrintMenu";
import { confirmDiscard, hasUnsavedChanges } from "../unsaved";
import { DocumentsTab, type DocFilter } from "./patient/DocumentsTab";
import { pendingKey, usePatientActions } from "./patient/usePatientActions";

const TABS: { id: PatientTab; label: string }[] = [
  { id: "overview", label: "Panoramica" },
  { id: "chart", label: "Odontogramma" },
  { id: "diary", label: "Diario clinico" },
  { id: "documents", label: "Documenti" },
];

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
  const studio = useStudioName();
  const p = usePatientActions(props.id, { studio, onDeleted: props.onBack });
  const { patient, docs, feedback, setFeedback, isPending } = p;
  const [filter, setFilter] = useState<DocFilter>("Tutti");
  const [confirmDelete, setConfirmDelete] = useState(false);
  /** Documenti aperti nel visualizzatore, per id: i dati arrivano sempre da `docs` aggiornati. */
  const [viewer, setViewer] = useState<{ ids: string[]; index: number } | null>(null);
  const [tab, setTab] = useState<PatientTab>(savedPatientTab);
  const [pendingPaths, setPendingPaths] = useState<string[] | null>(null);
  const overlayOpen = confirmDelete || viewer !== null || pendingPaths !== null || p.saveDialog !== null;
  const { hovering } = useFileDrop(patient !== null && !patient.inTrash && !overlayOpen, setPendingPaths);
  const viewerDocs = viewer ? viewer.ids.map((id) => docs.find((d) => d.id === id)).filter((d): d is DocumentInfo => !!d) : [];
  const openViewer = (list: DocumentInfo[], index: number) => setViewer({ ids: list.map((d) => d.id), index });

  // Esc torna alla ricerca, se non si sta scrivendo e non c'è una finestra aperta
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement;
      // gestito da un menu o da un editor (che chiamano preventDefault): non è per la scheda
      if (e.key !== "Escape" || e.defaultPrevented || overlayOpen || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName)) return;
      props.onBack();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [overlayOpen, props]);

  /** Cambiare tab smonta quella attuale: con una bozza (visita, anamnesi) si chiede prima. */
  async function chooseTab(t: PatientTab): Promise<boolean> {
    if (t === tab) return true;
    if (!(await confirmDiscard())) return false;
    setTab(t);
    void savePatientTab(t);
    return true;
  }

  async function tabKeys(e: React.KeyboardEvent) {
    const i = TABS.findIndex((t) => t.id === tab);
    const next = e.key === "ArrowRight" ? i + 1 : e.key === "ArrowLeft" ? i - 1 : e.key === "Home" ? 0 : e.key === "End" ? TABS.length - 1 : null;
    if (next === null) return;
    e.preventDefault();
    const t = TABS[(next + TABS.length) % TABS.length].id;
    if (await chooseTab(t)) document.getElementById(`tab-${t}`)?.focus();
  }

  async function chooseFiles() {
    const paths = await pickFiles();
    if (paths.length > 0) setPendingPaths(paths);
  }

  async function uploaded(r: UploadReport) {
    setPendingPaths(null);
    await p.afterUpload(r);
    if (!hasUnsavedChanges()) setTab("documents"); // una bozza aperta in un'altra tab resta lì
  }

  async function deletePatient() {
    if (!(await p.deletePatient())) setConfirmDelete(false);
  }

  if (p.loadError) {
    return (
      <section className="patient">
        <button type="button" className="button quiet back" onClick={props.onBack}>
          Torna alla ricerca
        </button>
        <p className="callout danger" role="alert">
          {p.loadError}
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
          <button type="button" className="button small" onClick={() => void p.restorePatient()} disabled={isPending(pendingKey.restorePatient)}>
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
            <PrintMenu onPrint={(kind) => void p.startPrint(kind)} />
            <button
              type="button"
              className="button"
              onClick={() => void p.exportZip()}
              disabled={isPending(pendingKey.exportZip)}
              title="Scheda completa (anagrafica, anamnesi, diario clinico) e documenti: per le richieste di accesso o portabilità dei dati"
            >
              {isPending(pendingKey.exportZip) && <span className="spinner" aria-hidden="true" />}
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
            onClick={() => void chooseTab(t.id)}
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
            onSaved={(a) => p.setPatient((x) => (x ? { ...x, anamnesis: a } : x))}
          />
          <PrivacyPanel
            patient={patient}
            docs={docs}
            readOnly={patient.inTrash}
            onChanged={(privacy) => p.setPatient((x) => (x ? { ...x, privacy } : x))}
            onPrint={() => void p.startPrint("privacy")}
            onUploadSigned={() => void p.uploadSigned("privacy")}
            onOpenDocument={(d) => openViewer([d], 0)}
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
            onChartChange={(chart) => p.setPatient((x) => (x ? { ...x, chart } : x))}
            onOpenDocuments={openViewer}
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
            onOpenDocuments={openViewer}
            onNotesChange={p.onNotesChange}
          />
        </div>
      )}

      {tab === "documents" && (
        <div className="tab-panel" role="tabpanel" id="panel-documents" aria-labelledby="tab-documents">
          <DocumentsTab
            docs={docs}
            readOnly={patient.inTrash}
            filter={filter}
            onFilterChange={setFilter}
            onAdd={() => void chooseFiles()}
            onOpen={openViewer}
            actions={p}
          />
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

      {p.printing && (
        <PrintArea job={p.printJob}>
          {p.printing.kind === "sheet" ? (
            <PatientSheet studio={studio} patient={patient} notes={p.printing.notes} docs={docs} />
          ) : (
            <FormSheet studio={studio} title={p.printing.kind === "consent" ? "Consenso informato" : "Informativa privacy"} text={p.printing.text} />
          )}
        </PrintArea>
      )}

      {viewer && viewerDocs[viewer.index] && (
        <DocumentViewer
          docs={viewerDocs}
          index={viewer.index}
          onIndex={(index) => setViewer((v) => (v ? { ...v, index } : v))}
          onClose={() => setViewer(null)}
          onDownload={patient.inTrash ? undefined : p.downloadDocument}
          onSaveTeeth={
            patient.inTrash
              ? undefined
              : async (d, teeth) => {
                  await p.saveDocumentTeeth(d, teeth);
                }
          }
        />
      )}

      {confirmDelete && (
        <ConfirmDialog
          title={`Spostare nel cestino la scheda di ${patient.lastName} ${patient.firstName}?`}
          confirmLabel="Sposta nel cestino"
          tone="danger"
          busy={isPending(pendingKey.deletePatient)}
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
      {p.saveDialog}
    </section>
  );
}
