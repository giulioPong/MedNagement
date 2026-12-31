import { errorMessage } from "../api/client";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { api } from "../api/commands";
import { pickFolder, pickZipFile } from "../api/dialogs";
import type { RestoreReport } from "../api/types";

/** Resoconto di una copia aperta: quante schede e documenti, e se è tutto a posto. */
export function RestoreSummary({ r }: { r: RestoreReport }) {
  const ok = r.auditOk && r.missingFiles === 0 && r.corruptedFiles === 0;
  return (
    <div className={`callout ${ok ? "info" : "warning"}`}>
      <div>
        <strong>{ok ? "La copia si apre correttamente." : "La copia si apre, ma non è integra."}</strong> Contiene {r.patients === 1 ? "1 scheda" : `${r.patients} schede`} e{" "}
        {r.documents === 1 ? "1 documento" : `${r.documents} documenti`}.
        {r.missingFiles > 0 && (
          <p className="detail">
            Attenzione: {r.missingFiles === 1 ? "1 documento non ha" : `${r.missingFiles} documenti non hanno`} il file nella
            copia.
          </p>
        )}
        {r.corruptedFiles > 0 && (
          <p className="detail">
            Attenzione: {r.corruptedFiles === 1 ? "1 documento della copia è danneggiato e non si apre" : `${r.corruptedFiles} documenti della copia sono danneggiati e non si aprono`}.
          </p>
        )}
        {!r.auditOk && <p className="detail">Attenzione: il registro degli accessi della copia non risulta integro.</p>}
      </div>
    </div>
  );
}

/**
 * Ripristino dalla schermata della password: la cartella del backup notturno o uno ZIP
 * completo dell'archivio. Si controlla la copia con la sua password, poi la si mette al posto
 * dell'archivio attuale (che resta da parte, non viene cancellato) e si apre.
 */
export function RestoreDialog(props: {
  /** C'è già un archivio su questo computer (verrà messo da parte). */
  hasArchive: boolean;
  onRestored: (password: string) => Promise<void>;
  onClose: () => void;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const [source, setSource] = useState<string | null>(null);
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState<"verify" | "restore" | "open" | null>(null);
  const [checked, setChecked] = useState<RestoreReport | null>(null);
  /** Confermato che l'archivio attuale va sostituito; ricontrollare la copia lo richiede di nuovo. */
  const [confirmed, setConfirmed] = useState(false);
  const replacing = checked !== null && props.hasArchive;
  const [done, setDone] = useState<RestoreReport | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const d = ref.current;
    if (d && !d.open) d.showModal();
    return () => d?.close();
  }, []);

  async function choose(kind: "folder" | "zip") {
    const p = kind === "folder" ? await pickFolder("Scegli la cartella del backup (o il disco)") : await pickZipFile("Scegli lo ZIP dell'archivio");
    if (p) {
      setSource(p);
      setChecked(null);
      setError(null);
    }
  }

  async function run(action: "verify" | "restore") {
    if (!source || !password || busy) return;
    setBusy(action);
    setError(null);
    try {
      if (action === "verify") {
        setConfirmed(false);
        setChecked(await api.verifyBackup(source, password));
      }
      else setDone(await api.restoreBackup(source, password));
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(null);
    }
  }

  async function open() {
    setBusy("open");
    setError(null);
    try {
      await props.onRestored(password);
    } catch (e) {
      setError(errorMessage(e));
      setBusy(null);
    }
  }

  function submit(e: FormEvent) {
    e.preventDefault();
    void run(checked ? "restore" : "verify");
  }

  return (
    <dialog
      ref={ref}
      className="dialog restore-dialog"
      aria-labelledby="restore-title"
      onCancel={(e) => {
        e.preventDefault();
        if (!busy && !done) props.onClose();
      }}
    >
      <h2 id="restore-title">Ripristina da una copia</h2>
      {done ? (
        <>
          <RestoreSummary r={done} />
          <p>
            Archivio ripristinato.
            {done.setAside && (
              <>
                {" "}
                Quello che c'era prima non è stato cancellato: è nella cartella dei dati, in <code>{done.setAside}</code>.
              </>
            )}
          </p>
          {error && (
            <p className="callout danger" role="alert">
              {error}
            </p>
          )}
          <div className="dialog-actions">
            <button type="button" className="button primary" onClick={open} disabled={busy !== null} autoFocus>
              {busy === "open" && <span className="spinner" aria-hidden="true" />}
              Apri l'archivio ripristinato
            </button>
          </div>
        </>
      ) : (
        <form onSubmit={submit} noValidate>
          <p>
            Scegli la cartella del backup notturno (anche solo il disco esterno: la cartella MedNagement-backup si trova da
            sola) oppure lo ZIP salvato dalle Impostazioni o prima di disinstallare.
          </p>
          <div className="row">
            <button type="button" className="button" onClick={() => choose("folder")} disabled={busy !== null}>
              Scegli la cartella…
            </button>
            <button type="button" className="button" onClick={() => choose("zip")} disabled={busy !== null}>
              Scegli un file ZIP…
            </button>
          </div>
          {source && (
            <p className="restore-source">
              Copia scelta: <strong>{source}</strong>
            </p>
          )}
          <div className="field">
            <label htmlFor="restore-pw">Password dell'archivio copiato</label>
            <input
              id="restore-pw"
              type="password"
              autoComplete="off"
              value={password}
              onChange={(e) => {
                setPassword(e.target.value);
                setChecked(null);
              }}
              disabled={busy !== null}
            />
            <p className="hint">Quella che l'archivio aveva quando è stata fatta la copia.</p>
          </div>
          {checked && <RestoreSummary r={checked} />}
          {checked && !props.hasArchive && <p className="hint">La copia diventerà l'archivio di questo computer.</p>}
          {replacing && (
            <>
              <p className="callout warning">
                L'archivio attuale di questo computer verrà sostituito dalla copia: quello che è stato scritto dopo la copia non si
                vedrà più. Non viene cancellato: resta da parte nella cartella dei dati.
              </p>
              <label className="confirm-check">
                <input type="checkbox" checked={confirmed} onChange={(e) => setConfirmed(e.target.checked)} disabled={busy !== null} />
                <span>Ho capito: sostituisci l'archivio attuale</span>
              </label>
            </>
          )}
          {error && (
            <p className="callout danger" role="alert">
              {error}
            </p>
          )}
          {busy && (
            <p className="hint" aria-live="polite">
              <span className="spinner" aria-hidden="true" /> {busy === "verify" ? "Apertura della copia…" : "Ripristino in corso…"} Con
              molti documenti può volerci qualche minuto.
            </p>
          )}
          <div className="dialog-actions">
            <button type="button" className="button" onClick={props.onClose} disabled={busy !== null}>
              Annulla
            </button>
            <button type="submit" className={checked && props.hasArchive ? "button danger" : "button primary"} disabled={!source || !password || busy !== null || (replacing && !confirmed)}>
              {checked ? (props.hasArchive ? "Sostituisci l'archivio con la copia" : "Ripristina la copia") : "Controlla la copia"}
            </button>
          </div>
        </form>
      )}
    </dialog>
  );
}
