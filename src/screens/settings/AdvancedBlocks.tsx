import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import { errorMessage, toCommandError, on } from "../../api/client";
import { api, EVENTS } from "../../api/commands";
import {
  CATEGORY_TAGS,
  type CategoryTag,
  type IntegrityReport,
  type PatientHit,
  type QuarantinedFile,
  type SystemInfo,
} from "../../api/types";
import { useSafeSavePath } from "../../components/useSafeSavePath";
import { todayIso } from "../../dates";
import { formatBytes, formatDate, formatDateTime } from "../../format";
import { ErrorCallout } from "../../components/ErrorCallout";

const PROBLEM_TEXT: Record<IntegrityReport["problems"][number]["problem"], string> = {
  missing: "file mancante",
  corrupted: "file danneggiato",
  mismatch: "contenuto diverso da quello registrato",
};

/** Verifica completa: decifra tutto e confronta con il database. */
export function VerifyArchiveBlock({ onOpenPatient }: { onOpenPatient: (id: string) => void }) {
  const [busy, setBusy] = useState(false);
  const [progress, setProgress] = useState<{
    done: number;
    total: number;
  } | null>(null);
  const [report, setReport] = useState<IntegrityReport | null>(null);
  const [error, setError] = useState<string | null>(null);

  async function run() {
    setBusy(true);
    setError(null);
    setReport(null);
    setProgress(null);
    const off = await on<{ done: number; total: number }>(EVENTS.verifyProgress, setProgress);
    try {
      setReport(await api.verifyArchive());
    } catch (e) {
      const err = toCommandError(e);
      setError(err.code === "LOCKED" ? "Verifica interrotta: l'archivio è stato bloccato." : err.message);
    } finally {
      off();
      setBusy(false);
    }
  }

  const pct = progress && progress.total > 0 ? Math.round((progress.done / progress.total) * 100) : 0;
  return (
    <section className="settings-block" aria-labelledby="verify-title">
      <h3 id="verify-title">Verifica completa dell'archivio</h3>
      <p>
        Apre uno per uno tutti i documenti e controlla che siano integri e uguali a quando sono stati caricati. Con
        molti documenti può richiedere diversi minuti; si può continuare a lavorare intanto. Utile dopo un ripristino da
        backup o ogni qualche mese.
      </p>
      {busy && (
        <div className="verify-progress">
          <progress max={progress?.total || 1} value={progress?.done ?? 0} aria-label="Avanzamento della verifica" />
          <span>{progress ? `${progress.done} di ${progress.total} documenti (${pct}%)` : "Avvio…"}</span>
        </div>
      )}
      <div aria-live="polite">
        {error && (
          <p className="callout danger" role="alert">
            {error}
          </p>
        )}
        {report &&
          (report.problems.length === 0 ? (
            <p className="status-badge ok">
              <span aria-hidden="true">✓</span> Tutti i {report.checked.toLocaleString("it-IT")} documenti sono integri
              ({formatBytes(report.bytes)} verificati).
            </p>
          ) : (
            <div className="callout danger" role="alert">
              <div>
                <strong>
                  {report.problems.length === 1
                    ? "1 documento ha un problema"
                    : `${report.problems.length} documenti hanno un problema`}{" "}
                  su {report.checked.toLocaleString("it-IT")}.
                </strong>{" "}
                Vanno recuperati dal backup.
                <ul className="problem-list">
                  {report.problems.map((p) => (
                    <li key={p.documentId}>
                      <span>
                        <strong>{p.filename}</strong> di {p.patientName}
                        {p.inTrash && " (nel cestino)"}: {PROBLEM_TEXT[p.problem]}
                      </span>
                      {!p.inTrash && (
                        <button type="button" className="button small" onClick={() => onOpenPatient(p.patientId)}>
                          Apri la scheda
                        </button>
                      )}
                    </li>
                  ))}
                </ul>
              </div>
            </div>
          ))}
        {report && report.quarantined > 0 && (
          <p className="callout warning">
            In quarantena ci sono {report.quarantined === 1 ? "1 file" : `${report.quarantined} file`} senza scheda:
            vedi sotto.
          </p>
        )}
      </div>
      <button type="button" className="button" onClick={run} disabled={busy}>
        {busy && <span className="spinner" aria-hidden="true" />}
        {busy ? "Verifica in corso…" : "Avvia la verifica"}
      </button>
    </section>
  );
}

/** Anteprima in memoria di un file in quarantena. */
function QuarantinePreview({ file, onClose }: { file: QuarantinedFile; onClose: () => void }) {
  const ref = useRef<HTMLDialogElement>(null);
  const [url, setUrl] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const d = ref.current;
    if (d && !d.open) d.showModal();
    return () => d?.close();
  }, []);

  useEffect(() => {
    let live = true;
    let created: string | null = null;
    api.openQuarantined(file.name).then(
      (buf) => {
        const bytes = new Uint8Array(buf);
        // TIFF e DICOM arrivano già come PNG; il PDF si riconosce dall'intestazione
        const isPdf = bytes[0] === 0x25 && bytes[1] === 0x50 && bytes[2] === 0x44 && bytes[3] === 0x46;
        const blob = new Blob([bytes], {
          type: isPdf ? "application/pdf" : "image/png",
        });
        bytes.fill(0);
        if (!live) return;
        created = URL.createObjectURL(blob);
        setUrl(created);
      },
      (e: unknown) => live && setError(errorMessage(e)),
    );
    return () => {
      live = false;
      if (created) URL.revokeObjectURL(created);
    };
  }, [file.name]);

  return (
    <dialog
      ref={ref}
      className="dialog quarantine-preview"
      aria-label="Anteprima del file in quarantena"
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
    >
      <div className="dialog-body">
        {error && (
          <p className="callout danger" role="alert">
            {error}
          </p>
        )}
        {!url && !error && (
          <p aria-busy="true">
            <span className="spinner" aria-hidden="true" /> Apertura…
          </p>
        )}
        {url && file.kind === "pdf" && <iframe className="pdf-frame small" src={url} title="Anteprima" />}
        {url && file.kind !== "pdf" && (
          <img className="quarantine-img" src={url} alt="Anteprima del file in quarantena" />
        )}
      </div>
      <div className="dialog-actions">
        <button type="button" className="button" onClick={onClose} autoFocus>
          Chiudi
        </button>
      </div>
    </dialog>
  );
}

/** Rimette un file in quarantena nella scheda di un paziente. */
function AssignForm({
  file,
  onDone,
  onCancel,
}: {
  file: QuarantinedFile;
  onDone: (msg: string) => void;
  onCancel: () => void;
}) {
  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<PatientHit[]>([]);
  const [patient, setPatient] = useState<PatientHit | null>(null);
  const [name, setName] = useState(`Recuperato ${todayIso()}`);
  const [category, setCategory] = useState<CategoryTag>(file.kind === "pdf" ? "Consenso" : "Altro");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (patient || query.trim().length < 2) {
      setHits([]);
      return;
    }
    const t = setTimeout(() => {
      api.searchPatients(query, 8).then(setHits, () => setHits([]));
    }, 200);
    return () => clearTimeout(t);
  }, [query, patient]);

  async function submit(e: FormEvent) {
    e.preventDefault();
    if (!patient) return setError("Scegli il paziente.");
    setBusy(true);
    setError(null);
    try {
      await api.restoreQuarantined(file.name, patient.id, name, category);
      onDone(`Documento rimesso nella scheda di ${patient.lastName} ${patient.firstName}.`);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <form className="assign-form stack" onSubmit={submit} noValidate>
      <div className="field">
        <label htmlFor="assign-patient">Paziente</label>
        {patient ? (
          <p className="assign-chosen">
            <strong>
              {patient.lastName} {patient.firstName}
            </strong>
            {`, nascita ${formatDate(patient.birthDate)} `}
            <button type="button" className="button quiet small" onClick={() => setPatient(null)}>
              Cambia
            </button>
          </p>
        ) : (
          <>
            <input
              id="assign-patient"
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Cognome, nome o codice fiscale"
              autoComplete="off"
              autoFocus
            />
            {hits.length > 0 && (
              <ul className="assign-hits">
                {hits.map((h) => (
                  <li key={h.id}>
                    <button type="button" className="button quiet" onClick={() => setPatient(h)}>
                      {h.lastName} {h.firstName}, nascita {formatDate(h.birthDate)}
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </>
        )}
      </div>
      <div className="field">
        <label htmlFor="assign-name">Nome del documento</label>
        <input id="assign-name" type="text" value={name} onChange={(e) => setName(e.target.value)} />
        {file.kind && <p className="hint">L'estensione .{file.kind} si aggiunge da sola.</p>}
      </div>
      <div className="field">
        <label htmlFor="assign-cat">Categoria</label>
        <select id="assign-cat" value={category} onChange={(e) => setCategory(e.target.value as CategoryTag)}>
          {CATEGORY_TAGS.map((c) => (
            <option key={c}>{c}</option>
          ))}
        </select>
      </div>
      {error && (
        <p className="callout danger" role="alert">
          {error}
        </p>
      )}
      <div className="row">
        <button type="submit" className="button primary" disabled={busy || !patient}>
          {busy && <span className="spinner" aria-hidden="true" />}
          Rimetti nella scheda
        </button>
        <button type="button" className="button quiet" onClick={onCancel} disabled={busy}>
          Annulla
        </button>
      </div>
    </form>
  );
}

/** File `.enc` rimasti senza scheda (tipico dopo il ripristino di un database più vecchio dei file). */
export function QuarantineBlock() {
  const [files, setFiles] = useState<QuarantinedFile[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [preview, setPreview] = useState<QuarantinedFile | null>(null);
  const [assign, setAssign] = useState<string | null>(null);

  const load = useCallback(() => {
    api.listQuarantine().then(setFiles, (e: unknown) => setError(errorMessage(e)));
  }, []);
  useEffect(load, [load]);
  const retry = () => {
    setError(null);
    load();
  };

  return (
    <section className="settings-block" aria-labelledby="quarantine-title">
      <h3 id="quarantine-title">File in quarantena</h3>
      <p>
        Documenti cifrati rimasti senza scheda, per esempio dopo aver ripristinato un backup del database più vecchio
        dei file. Non vengono mai cancellati: guardali e rimettili nella scheda giusta.
      </p>
      <div aria-live="polite">
        {error && <ErrorCallout message={error} onRetry={!files ? retry : undefined} />}
        {message && <p className="callout info">{message}</p>}
      </div>
      {files && files.length === 0 && <p className="status-badge ok">Nessun file in quarantena.</p>}
      {files && files.length > 0 && (
        <ul className="trash-list">
          {files.map((f) => (
            <li key={f.name} className="quarantine-item">
              <div className="trash-item">
                <div>
                  <span className="trash-name">
                    {f.kind ? `File ${f.kind.toUpperCase()}` : "File di tipo sconosciuto"}
                    {!f.readable && " (non leggibile con questo archivio)"}
                  </span>
                  <span className="trash-meta">
                    {formatBytes(f.encryptedBytes)}
                    {f.modifiedMs && `, in quarantena dal ${formatDateTime(f.modifiedMs)}`}
                  </span>
                </div>
                {f.readable && assign !== f.name && (
                  <span className="row">
                    <button type="button" className="button" onClick={() => setPreview(f)}>
                      Anteprima
                    </button>
                    <button
                      type="button"
                      className="button primary"
                      onClick={() => {
                        setMessage(null);
                        setAssign(f.name);
                      }}
                    >
                      Assegna a un paziente…
                    </button>
                  </span>
                )}
              </div>
              {assign === f.name && (
                <AssignForm
                  file={f}
                  onCancel={() => setAssign(null)}
                  onDone={(msg) => {
                    setAssign(null);
                    setMessage(msg);
                    load();
                  }}
                />
              )}
            </li>
          ))}
        </ul>
      )}
      {preview && <QuarantinePreview file={preview} onClose={() => setPreview(null)} />}
    </section>
  );
}

/** ZIP dei log diagnostici (senza dati dei pazienti) per l'assistenza. */
export function ExportLogsBlock() {
  const savePath = useSafeSavePath();
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  async function run() {
    setError(null);
    setResult(null);
    const dest = await savePath.pick(`log-mednagement_${todayIso()}.zip`, "zip", "log per l'assistenza");
    if (!dest) return;
    setBusy(true);
    try {
      const n = await api.exportLogs(dest);
      setResult(
        n === 0 ? `Non ci sono ancora log: creato un file vuoto in ${dest}.` : `Log salvati in ${dest} (${n} file).`,
      );
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="settings-block" aria-labelledby="logs-title">
      <h3 id="logs-title">Log per l'assistenza</h3>
      <p>
        Il registro tecnico dell'app (errori, durate delle operazioni) degli ultimi 30 giorni. Non contiene nomi, dati
        dei pazienti né percorsi: si può mandare a chi fa assistenza.
      </p>
      <div aria-live="polite">
        {error && (
          <p className="callout danger" role="alert">
            {error}
          </p>
        )}
        {result && <p className="callout info">{result}</p>}
      </div>
      <button type="button" className="button" onClick={run} disabled={busy}>
        {busy && <span className="spinner" aria-hidden="true" />}
        Esporta i log…
      </button>
      {savePath.dialog}
    </section>
  );
}

/** Testo di una licenza in una finestra, solo lettura. */
function LicenseDialog({ which, onClose }: { which: "license" | "notices"; onClose: () => void }) {
  const ref = useRef<HTMLDialogElement>(null);
  const [text, setText] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const d = ref.current;
    if (d && !d.open) d.showModal();
    return () => d?.close();
  }, []);
  useEffect(() => {
    api.readLicense(which).then(setText, (e: unknown) => setError(errorMessage(e)));
  }, [which]);

  const title = which === "license" ? "Licenza di MedNagement" : "Licenze di terze parti";
  return (
    <dialog
      ref={ref}
      className="dialog license-dialog"
      aria-labelledby="license-title"
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
    >
      <h2 id="license-title">{title}</h2>
      <div className="dialog-body">
        {error && (
          <p className="callout danger" role="alert">
            {error}
          </p>
        )}
        {!text && !error && (
          <p aria-busy="true">
            <span className="spinner" aria-hidden="true" /> Apertura…
          </p>
        )}
        {text && (
          <pre className="license-text" tabIndex={0}>
            {text}
          </pre>
        )}
      </div>
      <div className="dialog-actions">
        <button type="button" className="button" onClick={onClose} autoFocus>
          Chiudi
        </button>
      </div>
    </dialog>
  );
}

export function SystemInfoBlock() {
  const [info, setInfo] = useState<SystemInfo | null>(null);
  const [license, setLicense] = useState<"license" | "notices" | null>(null);
  useEffect(() => {
    api.systemInfo().then(setInfo, () => setInfo(null));
  }, []);
  if (!info) return null;
  return (
    <section className="settings-block" aria-labelledby="info-title">
      <h3 id="info-title">Informazioni</h3>
      <dl className="info-list">
        <dt>Versione dell'app</dt>
        <dd>{info.appVersion}</dd>
        <dt>Versione dell'archivio</dt>
        <dd>{info.schemaVersion}</dd>
        <dt>Cartella dei dati</dt>
        <dd className="path">{info.dataDir}</dd>
        <dt>Licenza</dt>
        <dd>Apache 2.0</dd>
      </dl>
      <div className="row">
        <button type="button" className="button" onClick={() => setLicense("license")}>
          Licenza di MedNagement
        </button>
        <button type="button" className="button" onClick={() => setLicense("notices")}>
          Licenze di terze parti
        </button>
      </div>
      {license && <LicenseDialog which={license} onClose={() => setLicense(null)} />}
    </section>
  );
}
