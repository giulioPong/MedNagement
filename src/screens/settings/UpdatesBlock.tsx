import { useEffect, useState } from "react";
import { errorMessage, on } from "../../api/client";
import { api, EVENTS } from "../../api/commands";
import type { Preferences, UpdateInfo } from "../../api/types";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { formatBytes, formatDate } from "../../format";
import { updatePreferences } from "../../preferences";

type Check =
  | { state: "idle" }
  | { state: "checking" }
  | { state: "none" }
  | { state: "available"; info: UpdateInfo }
  | { state: "error"; message: string };

/**
 * Aggiornamenti: controllo a mano, opzione per il controllo dopo lo sblocco, installazione
 * solo su clic. L'installazione chiude l'archivio (come un blocco) e riapre l'app aggiornata.
 */
export function UpdatesBlock() {
  const [check, setCheck] = useState<Check>({ state: "idle" });
  const [prefs, setPrefs] = useState<Preferences | null>(null);
  const [confirm, setConfirm] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null);
  const [installError, setInstallError] = useState<string | null>(null);

  useEffect(() => {
    api.getPreferences().then(setPrefs, () => setPrefs(null));
  }, []);

  async function runCheck() {
    setCheck({ state: "checking" });
    setInstallError(null);
    try {
      const info = await api.checkUpdate();
      setCheck(info ? { state: "available", info } : { state: "none" });
    } catch (e) {
      setCheck({ state: "error", message: errorMessage(e) });
    }
  }

  async function toggleAuto(value: boolean) {
    if (!prefs) return;
    const prev = prefs;
    setPrefs({ ...prefs, checkUpdatesOnStart: value });
    try {
      setPrefs(await updatePreferences({ checkUpdatesOnStart: value }));
    } catch {
      setPrefs(prev);
    }
  }

  async function install() {
    setConfirm(false);
    setInstalling(true);
    setInstallError(null);
    setProgress(null);
    const off = await on<{ done: number; total: number }>(EVENTS.updateProgress, setProgress);
    try {
      // se va a buon fine l'app si chiude qui e si riapre aggiornata
      await api.installUpdate();
    } catch (e) {
      setInstallError(errorMessage(e));
    } finally {
      off();
      setInstalling(false);
    }
  }

  const available = check.state === "available" ? check.info : null;
  return (
    <section className="settings-block" aria-labelledby="updates-title">
      <h2 id="updates-title">Aggiornamenti</h2>
      <p>
        Le versioni nuove si scaricano da internet e si installano solo quando premi il pulsante. Ogni aggiornamento è
        firmato: se la firma non corrisponde viene scartato.
      </p>
      <div aria-live="polite">
        {check.state === "none" && (
          <p className="status-badge ok">
            <span aria-hidden="true">✓</span> MedNagement è aggiornato.
          </p>
        )}
        {check.state === "error" && <p className="callout info">{check.message}</p>}
        {available && (
          <div className="callout info update-card">
            <div>
              <strong>
                È disponibile la versione {available.version}
                {available.date && ` del ${formatDate(available.date)}`}
              </strong>{" "}
              (ora c'è la {available.currentVersion}).
              {available.notes && <p className="update-notes">{available.notes}</p>}
            </div>
          </div>
        )}
        {installing && (
          <div className="verify-progress">
            <progress max={progress?.total || 1} value={progress?.done ?? 0} aria-label="Download dell'aggiornamento" />
            <span>
              {progress && progress.total > 0
                ? `Download: ${formatBytes(progress.done)} di ${formatBytes(progress.total)}`
                : "Download in corso…"}
            </span>
          </div>
        )}
        {installError && (
          <p className="callout danger" role="alert">
            {installError}
          </p>
        )}
      </div>
      <div className="row">
        {available ? (
          <button type="button" className="button primary" onClick={() => setConfirm(true)} disabled={installing}>
            {installing && <span className="spinner" aria-hidden="true" />}
            {installing ? "Aggiornamento in corso…" : `Installa la versione ${available.version}…`}
          </button>
        ) : null}
        <button type="button" className="button" onClick={runCheck} disabled={check.state === "checking" || installing}>
          {check.state === "checking" && <span className="spinner" aria-hidden="true" />}
          Controlla gli aggiornamenti
        </button>
      </div>
      {prefs && (
        <label className="confirm-check">
          <input type="checkbox" checked={prefs.checkUpdatesOnStart} onChange={(e) => toggleAuto(e.target.checked)} />
          Controlla da solo dopo l'apertura dell'archivio (avvisa soltanto, non installa nulla)
        </label>
      )}
      {confirm && available && (
        <ConfirmDialog
          title={`Installare la versione ${available.version}?`}
          confirmLabel="Installa e riavvia"
          tone="primary"
          onConfirm={install}
          onCancel={() => setConfirm(false)}
        >
          <p>
            MedNagement scarica l'aggiornamento, chiude l'archivio salvandone una copia e si riapre aggiornato dopo
            circa un minuto. Per rientrare servirà la password.
          </p>
          <p>Chiudi prima eventuali documenti aperti e non spegnere il computer durante l'installazione.</p>
        </ConfirmDialog>
      )}
    </section>
  );
}
