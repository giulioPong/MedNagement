import { useEffect, useRef, useState } from "react";
import { errorMessage, on } from "../api/client";
import { api, EVENTS } from "../api/commands";
import { pickFolder } from "../api/dialogs";
import type { ImportIssue, ImportPreview, ImportReport, Progress } from "../api/types";
import { formatBytes, formatDate } from "../format";

type Step = { kind: "start" } | { kind: "preview"; root: string; preview: ImportPreview } | { kind: "running"; root: string } | { kind: "done"; root: string; report: ImportReport };

function IssueList({ items, empty }: { items: ImportIssue[]; empty?: string }) {
  if (items.length === 0) return empty ? <p className="hint">{empty}</p> : null;
  return (
    <ul className="issue-list">
      {items.map((i, n) => (
        <li key={n}>
          <span className="issue-where">
            {i.folder || "(cartella scelta)"}
            {i.file && ` / ${i.file}`}
          </span>
          <span>{i.message}</span>
        </li>
      ))}
    </ul>
  );
}

/**
 * Importazione dello storico: cartelle di pazienti già presenti sul PC. Prima un'anteprima
 * che non scrive nulla, poi l'import; rilanciarlo non crea doppioni (i file già presenti
 * vengono riconosciuti dal contenuto), quindi dopo aver sistemato i nomi si può rifare.
 */
export function ImportWizard({ onOpenPatient, onBack }: { onOpenPatient: (id: string) => void; onBack: () => void }) {
  const [step, setStep] = useState<Step>({ kind: "start" });
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [progress, setProgress] = useState<Progress | null>(null);
  const runningRef = useRef<HTMLDialogElement>(null);

  // pannello modale nativo durante l'import: niente Tab verso la pagina sotto, niente Esc
  useEffect(() => {
    const d = runningRef.current;
    if (step.kind !== "running" || !d) return;
    if (!d.open) d.showModal();
    return () => d.close();
  }, [step.kind]);

  async function preview(root: string) {
    setBusy(true);
    setError(null);
    try {
      setStep({ kind: "preview", root, preview: await api.previewImport(root) });
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  async function choose() {
    const root = await pickFolder("Scegli la cartella con le cartelle dei pazienti");
    if (root) await preview(root);
  }

  async function run(root: string) {
    setError(null);
    setProgress(null);
    setStep({ kind: "running", root });
    const unlisten = await on<Progress>(EVENTS.importProgress, setProgress);
    try {
      setStep({ kind: "done", root, report: await api.importDirectory(root) });
    } catch (e) {
      setError(errorMessage(e));
      setStep({ kind: "start" });
    } finally {
      unlisten();
    }
  }

  return (
    <section className="import">
      <button type="button" className="button quiet back" onClick={onBack} disabled={busy}>
        Torna alle impostazioni
      </button>
      <h1>Importa l'archivio esistente</h1>

      {error && (
        <p className="callout danger" role="alert">
          {error}
        </p>
      )}

      {step.kind === "start" && (
        <>
          <p className="lead">
            Porta nell'archivio le cartelle dei pazienti che hai già sul computer. Ogni paziente deve avere una cartella
            con cognome, nome e data di nascita separati da un trattino basso; il codice fiscale in fondo è facoltativo.
          </p>
          <pre className="folder-example" aria-label="Esempio di cartelle">
{`Archivio vecchio/
  Rossi_Mario_1958-03-14/
    Panoramica/      panoramica 2024.jpg
    Endorale/        36.png
    lettera.pdf                       (fuori dalle categorie: Altro)
  De Luca_Maria Grazia_02-11-1972_DLCMGR72S42F839K/`}
          </pre>
          <ul className="rules">
            <li>Data come 1958-03-14, 14-03-1958 oppure 14.03.1958.</li>
            <li>
              Le sottocartelle con il nome di una categoria (Panoramica, Endorale, Scan 3D, Foto, Documenti cartacei, Consenso, Preventivo, Certificato, Referto, Altro) danno la
              categoria ai file; tutto il resto va in “Altro” e si può cambiare dopo dalla scheda.
            </li>
            <li>Se un paziente esiste già, i file vengono aggiunti alla sua scheda.</li>
            <li>Prima vedrai un'anteprima: finché non confermi non viene importato nulla.</li>
          </ul>
          <button type="button" className="button primary large-inline" onClick={choose} disabled={busy}>
            {busy && <span className="spinner" aria-hidden="true" />}
            Scegli la cartella…
          </button>
        </>
      )}

      {step.kind === "preview" && <PreviewStep step={step} busy={busy} onReload={() => preview(step.root)} onChoose={choose} onRun={() => run(step.root)} />}

      {step.kind === "running" && (
        <dialog
          className="import-running"
          aria-labelledby="import-running-title"
          tabIndex={-1}
          ref={runningRef}
          onCancel={(e) => e.preventDefault()}
        >
          <div className="import-running-panel" aria-busy="true">
            <h2 id="import-running-title">Importazione in corso</h2>
            <p>Non chiudere l'applicazione. I file vengono cifrati uno alla volta.</p>
            <progress value={progress?.done ?? 0} max={progress?.total || 1} />
            <p aria-live="polite">{progress ? `${progress.done} di ${progress.total} file` : "Preparazione…"}</p>
          </div>
        </dialog>
      )}

      {step.kind === "done" && (
        <ReportStep
          report={step.report}
          onAgain={() => preview(step.root)}
          onNew={() => setStep({ kind: "start" })}
          onOpenPatient={onOpenPatient}
        />
      )}
    </section>
  );
}

function PreviewStep(props: {
  step: { root: string; preview: ImportPreview };
  busy: boolean;
  onReload: () => void;
  onChoose: () => void;
  onRun: () => void;
}) {
  const p = props.step.preview;
  const created = p.patients.filter((x) => !x.existingId).length;
  const existing = p.patients.length - created;
  return (
    <>
      <p className="lead">
        Anteprima di <span className="path">{props.step.root}</span>. Non è stato ancora importato nulla.
      </p>
      <dl className="summary">
        <div>
          <dt>Nuove schede</dt>
          <dd>{created}</dd>
        </div>
        <div>
          <dt>Schede già presenti</dt>
          <dd>{existing}</dd>
        </div>
        <div>
          <dt>File</dt>
          <dd>{p.totalFiles}</dd>
        </div>
        <div>
          <dt>Dimensione</dt>
          <dd>{formatBytes(p.totalBytes)}</dd>
        </div>
      </dl>

      {p.problems.length > 0 && (
        <section className="callout warning problems" aria-labelledby="problems-title">
          <div>
            <h2 id="problems-title">
              {p.problems.length === 1 ? "1 elemento verrà saltato" : `${p.problems.length} elementi verranno saltati`}
            </h2>
            <p>
              Puoi correggere i nomi delle cartelle in Esplora file e poi premere “Ricarica l'anteprima”, oppure importare
              comunque il resto.
            </p>
            <IssueList items={p.problems} />
          </div>
        </section>
      )}

      {p.patients.length > 0 && (
        <table className="import-table">
          <caption className="visually-hidden">Pazienti trovati</caption>
          <thead>
            <tr>
              <th scope="col">Paziente</th>
              <th scope="col">Nascita</th>
              <th scope="col">Scheda</th>
              <th scope="col" className="num">
                File
              </th>
              <th scope="col" className="num">
                Dimensione
              </th>
            </tr>
          </thead>
          <tbody>
            {p.patients.map((x) => (
              <tr key={x.folder}>
                <td>
                  <strong>
                    {x.lastName} {x.firstName}
                  </strong>
                  {x.fiscalCode && <span className="mono-ish sub"> {x.fiscalCode.toUpperCase()}</span>}
                </td>
                <td>{formatDate(x.birthDate)}</td>
                <td>{x.existingId ? "già presente" : "nuova"}</td>
                <td className="num">{x.files}</td>
                <td className="num">{formatBytes(x.bytes)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}

      <div className="row wizard-actions">
        <button type="button" className="button primary" onClick={props.onRun} disabled={props.busy || p.totalFiles === 0 && created === 0}>
          {p.totalFiles === 1 ? "Importa 1 file" : `Importa ${p.totalFiles} file`}
          {created > 0 && ` e crea ${created === 1 ? "1 scheda" : `${created} schede`}`}
        </button>
        <button type="button" className="button" onClick={props.onReload} disabled={props.busy}>
          {props.busy && <span className="spinner" aria-hidden="true" />}
          Ricarica l'anteprima
        </button>
        <button type="button" className="button quiet" onClick={props.onChoose} disabled={props.busy}>
          Scegli un'altra cartella
        </button>
      </div>
    </>
  );
}

function ReportStep(props: { report: ImportReport; onAgain: () => void; onNew: () => void; onOpenPatient: (id: string) => void }) {
  const r = props.report;
  const locked = r.failed.some((f) => f.code === "LOCKED");
  return (
    <>
      <p className={`callout ${r.failed.length > 0 ? "warning" : "info"}`} role="status">
        Importazione terminata: {r.uploaded === 1 ? "1 file importato" : `${r.uploaded} file importati`},{" "}
        {r.patientsCreated === 1 ? "1 scheda creata" : `${r.patientsCreated} schede create`},{" "}
        {r.patientsMatched === 1 ? "1 scheda già presente aggiornata" : `${r.patientsMatched} schede già presenti aggiornate`}.
      </p>
      {locked && (
        <p className="callout warning">
          L'archivio si è bloccato durante l'importazione: rilanciala, i file già importati verranno saltati.
        </p>
      )}

      <section aria-labelledby="dup-title">
        <h2 id="dup-title">Già presenti, saltati ({r.duplicates.length})</h2>
        <IssueList items={r.duplicates} empty="Nessun doppione." />
      </section>
      <section aria-labelledby="fail-title">
        <h2 id="fail-title">Non importati ({r.failed.length})</h2>
        <IssueList items={r.failed} empty="Nessun errore." />
      </section>

      <div className="row wizard-actions">
        <button type="button" className="button primary" onClick={props.onAgain}>
          Ricontrolla la stessa cartella
        </button>
        <button type="button" className="button" onClick={props.onNew}>
          Importa un'altra cartella
        </button>
      </div>
    </>
  );
}
