import { useEffect, useState } from "react";
import { api } from "../api/commands";
import { pickFiles } from "../api/dialogs";
import { addDays, firstFree, formatDay, formatTime, SEARCH_DAYS } from "../agenda";
import { AnamnesisPanel } from "../components/Anamnesis";
import { ClinicalDiary } from "../components/ClinicalDiary";
import { Odontogram } from "../components/Odontogram";
import { FormSheet, PatientSheet, PrintArea } from "../components/Print";
import { PrivacyPanel } from "../components/PrivacyPanel";
import type { DocumentInfo, Patient, PatientTab, TrashSettings, UploadReport } from "../api/types";
import { AppointmentDialog, newDraft, type AppointmentDraft } from "../components/AppointmentDialog";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { DocumentViewer } from "../components/DocumentViewer";
import { UploadDialog } from "../components/UploadDialog";
import { useFileDrop } from "../components/useFileDrop";
import { PatientBar } from "../components/AllergyNote";
import { ClinicalSummaryLine, toTreatOf } from "../components/ClinicalSummaryLine";
import { todayIso } from "../dates";
import { formatBirth, patientIdentity } from "../format";
import { savedPatientTab, savePatientTab, useAgendaOn, useStudioName } from "../preferences";
import { PrintMenu } from "../components/PrintMenu";
import { trashNote } from "../trash";
import { confirmDiscard, hasUnsavedChanges } from "../unsaved";
import { usePhone, usePhoneArrivals } from "../session/PhoneContext";
import { ErrorCallout } from "../components/ErrorCallout";
import { DocumentsTab, type DocFilter } from "./patient/DocumentsTab";
import { ContactData, FeedbackCallout, PersonalData } from "./patient/PatientParts";
import { pendingKey, usePatientActions } from "./patient/usePatientActions";

const TABS: { id: PatientTab; label: string }[] = [
  { id: "overview", label: "Panoramica" },
  { id: "chart", label: "Odontogramma" },
  { id: "diary", label: "Diario clinico" },
  { id: "documents", label: "Documenti" },
];

/**
 * Scheda del paziente: intestazione fissa (nome, azioni, allergie) e quattro tab: Panoramica
 * (riquadri di anamnesi, informativa privacy, contatti e dati anagrafici), Odontogramma, Diario
 * clinico (visite) e Documenti.
 * Si riapre sull'ultima tab usata. "Stampa" prepara scheda e moduli da firmare.
 * Aprirla registra VIEW_PATIENT (una volta ogni 5 minuti per paziente, lo decide Rust).
 */
export function PatientScreen(props: {
  id: string;
  onBack: () => void;
  onEdit: (p: Patient) => void;
}) {
  const studio = useStudioName();
  const agendaOn = useAgendaOn();
  const p = usePatientActions(props.id, { studio, onDeleted: props.onBack });
  const { patient, docs, feedback, setFeedback, isPending } = p;
  const [filter, setFilter] = useState<DocFilter>("Tutti");
  const [confirmDelete, setConfirmDelete] = useState(false);
  /** Riletto a ogni apertura della conferma: lo svuotamento automatico può essere cambiato. */
  const [trashSettings, setTrashSettings] = useState<TrashSettings | null>(null);
  useEffect(() => {
    if (!confirmDelete) return;
    setTrashSettings(null);
    let open = true;
    api.getTrashSettings().then(
      (s) => open && setTrashSettings(s),
      () => {}, // resta la frase prudente
    );
    return () => {
      open = false;
    };
  }, [confirmDelete]);
  /** Appuntamento da fissare; "finding" mentre si cerca il primo spazio libero. */
  const [appointment, setAppointment] = useState<AppointmentDraft | "finding" | null>(null);

  /** Il dialogo parte dal primo spazio libero di oggi o dei giorni dopo, mai da un'ora passata. */
  async function newAppointment() {
    if (!patient || appointment !== null) return;
    setAppointment("finding");
    const today = todayIso();
    const now = new Date();
    let at: { day: string; startMin: number } | null = null;
    let open = 9 * 60;
    try {
      const hours = (await api.getPreferences()).openingHours;
      open = hours.open;
      const days = Array.from({ length: SEARCH_DAYS }, (_, i) => addDays(today, i));
      const lists = await Promise.all(days.map((day) => api.listAppointments(day)));
      at = firstFree(days.map((day, i) => ({ day, list: lists[i] })), hours, today, now);
    } catch {
      // agenda non leggibile: si propone domani all'apertura, e l'ora si cambia nel dialogo
    }
    at ??= { day: addDays(today, 1), startMin: open };
    setAppointment(newDraft(at.day, at.startMin, { patient: { id: patient.id, name: patientIdentity(patient) } }));
  }
  /** Documenti aperti nel visualizzatore, per id: i dati arrivano sempre da `docs` aggiornati. */
  const [viewer, setViewer] = useState<{ ids: string[]; index: number } | null>(null);
  const [tab, setTab] = useState<PatientTab>(savedPatientTab);
  const [pendingPaths, setPendingPaths] = useState<string[] | null>(null);
  /** Cambia quando dal telefono arriva una nota: il diario rilegge le visite, senza toccare una bozza aperta. */
  const [diaryVersion, setDiaryVersion] = useState(0);
  const { dialogOpen: phoneOpen, refreshPatient } = usePhone();
  usePhoneArrivals(
    props.id,
    () => void p.reloadDocs(),
    () => {
      void p.reloadPatient();
      setDiaryVersion((n) => n + 1);
    },
  );
  const overlayOpen = confirmDelete || appointment !== null || viewer !== null || pendingPaths !== null || phoneOpen || p.saveDialog !== null;
  const { hovering } = useFileDrop(patient !== null && !patient.inTrash && !overlayOpen, setPendingPaths);
  const viewerDocs = viewer ? viewer.ids.map((id) => docs.find((d) => d.id === id)).filter((d): d is DocumentInfo => !!d) : [];
  const openViewer = (list: DocumentInfo[], index: number) => setViewer({ ids: list.map((d) => d.id), index });

  // Esc torna alla ricerca, se non si sta scrivendo e non c'è una finestra aperta
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement;
      // gestito da un menu o da un editor (che chiamano preventDefault): non è per la scheda
      if (e.key !== "Escape" || e.defaultPrevented || overlayOpen || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName)) return;
      // anche le finestre aperte dai pannelli (conferme del diario, dell'informativa): Esc chiude
      // quelle, non la scheda
      if (t.closest("dialog[open]") || document.querySelector("dialog[open]")) return;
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
        <ErrorCallout message={p.loadError} onRetry={p.retryLoad} />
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
          <button type="button" className="button small" onClick={() => void p.restorePatient().then(refreshPatient)} disabled={isPending(pendingKey.restorePatient)}>
            Ripristina la scheda
          </button>
        </div>
      )}

      <PatientBar title={`${patient.lastName} ${patient.firstName}`} birth={formatBirth(patient.birthDate)} allergies={patient.anamnesis.allergies} />

      <header className="patient-head">
        <div>
          {patient.fiscalCode && <p className="patient-sub mono-ish">{patient.fiscalCode}</p>}
          <ClinicalSummaryLine
            summary={{
              ...patient.summary,
              // i denti seguono le modifiche fatte nella scheda, senza ricaricarla
              toTreat: toTreatOf(patient.chart),
            }}
            variant="record"
          />
        </div>
        {!patient.inTrash && (
          <div className="patient-actions">
            {agendaOn && (
              <button type="button" className="button" onClick={() => void newAppointment()} disabled={appointment === "finding"} aria-busy={appointment === "finding"}>
                Fissa appuntamento
              </button>
            )}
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

      {feedback && <FeedbackCallout feedback={feedback} onClose={() => setFeedback(null)} />}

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
            // il contatore attaccato al nome si leggerebbe "Documenti0"
            aria-label={t.id === "documents" ? `${t.label}, ${docs.length === 1 ? "1 documento" : `${docs.length} documenti`}` : undefined}
          >
            {t.label}
            {t.id === "documents" && <span className="count">{docs.length}</span>}
          </button>
        ))}
      </div>

      {tab === "overview" && (
        <div className="tab-panel" role="tabpanel" id="panel-overview" aria-labelledby="tab-overview">
          <div className="overview-grid">
            <div className="overview-col">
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
            <div className="overview-col">
              <ContactData patient={patient} />
              <PersonalData patient={patient} />
            </div>
          </div>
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
            version={diaryVersion}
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
            Rilascia per aggiungere alla scheda di {patientIdentity(patient)}
          </p>
        </div>
      )}

      {pendingPaths && (
        <UploadDialog
          patientId={patient.id}
          patientName={patientIdentity(patient)}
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
          patient={{ name: `${patient.lastName} ${patient.firstName}`, birthDate: patient.birthDate, allergies: patient.anamnesis.allergies }}
          docs={viewerDocs}
          index={viewer.index}
          onIndex={(index) => setViewer((v) => (v ? { ...v, index } : v))}
          onClose={() => setViewer(null)}
          onDownload={patient.inTrash ? undefined : p.downloadDocument}
          onBeforePrint={patient.inTrash ? undefined : (d) => api.recordDocumentPrint(d.id)}
          onRotate={patient.inTrash ? undefined : p.saveDocumentRotation}
          onSaveTeeth={
            patient.inTrash
              ? undefined
              : async (d, teeth) => {
                  await p.saveDocumentTeeth(d, teeth);
                }
          }
        />
      )}

      {appointment !== null && appointment !== "finding" && (
        <AppointmentDialog
          initial={appointment}
          onSaved={(a) => {
            setAppointment(null);
            setFeedback({ tone: "info", text: `Appuntamento fissato: ${formatDay(a.day)}, ore ${formatTime(a.startMin)}.` });
            void p.reloadPatient(); // riassunto: appuntamento al posto del richiamo
          }}
          onClose={() => setAppointment(null)}
        />
      )}

      {confirmDelete && (
        <ConfirmDialog
          title={`Spostare nel cestino la scheda di ${patientIdentity(patient)}?`}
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
            {trashNote(trashSettings)}
          </p>
        </ConfirmDialog>
      )}
      {p.saveDialog}
    </section>
  );
}
