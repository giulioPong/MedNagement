import { errorMessage } from "../../api/client";
import { useEffect, useState, type FormEvent } from "react";
import { api } from "../../api/commands";
import type { TrashSettings } from "../../api/types";
import { ErrorCallout } from "../../components/ErrorCallout";

/** Come `TRASH_RETENTION_CHOICES` in Rust. */
const RETENTION_CHOICES = [30, 60, 90, 180, 365] as const;

const retentionLabel = (d: number) => (d === 365 ? "1 anno" : `${d} giorni`);

/**
 * Cestino: svuotamento automatico (di serie mai) e password per eliminare definitivamente
 * (di serie sì). Cambiarli chiede la password dell'archivio: sono le uniche impostazioni che
 * permettono di perdere documenti clinici.
 */
export function TrashSettingsBlock() {
  const [saved, setSaved] = useState<TrashSettings | null>(null);
  const [retention, setRetention] = useState<number | null>(null);
  const [requirePassword, setRequirePassword] = useState(true);
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = () =>
    api.getTrashSettings().then(
      (s) => {
        setSaved(s);
        setRetention(s.retentionDays);
        setRequirePassword(s.requirePassword);
      },
      (e: unknown) => setError(errorMessage(e)),
    );
  const retry = () => {
    setError(null);
    void load();
  };
  useEffect(() => {
    void load();
  }, []);

  const changed = saved !== null && (saved.retentionDays !== retention || saved.requirePassword !== requirePassword);

  async function save(e: FormEvent) {
    e.preventDefault();
    if (!changed || !password || busy) return;
    setBusy(true);
    setError(null);
    setMessage(null);
    try {
      const s = await api.setTrashSettings(password, retention, requirePassword);
      setSaved(s);
      setPassword("");
      setMessage("Impostazioni del cestino salvate.");
    } catch (err) {
      setError(errorMessage(err));
      setPassword("");
    } finally {
      setBusy(false);
    }
  }

  if (!saved && !error) return null;
  return (
    <section className="settings-block" aria-labelledby="trash-settings-title">
      <h2 id="trash-settings-title">Cestino</h2>
      <form className="trash-settings" onSubmit={save} noValidate>
        <fieldset className="choice-group">
          <legend>Svuota il cestino da solo dopo</legend>
          <p className="hint">Quello che resta nel cestino più a lungo viene eliminato all'apertura dell'archivio.</p>
          <div className="choices">
            {[null, ...RETENTION_CHOICES].map((d) => (
              <label key={d ?? "mai"} className={`choice${retention === d ? " selected" : ""}`}>
                <input type="radio" name="retention" checked={retention === d} onChange={() => setRetention(d)} disabled={busy} />
                {d === null ? "Mai" : retentionLabel(d)}
              </label>
            ))}
          </div>
          {retention !== null && (
            <p className="callout warning">
              Schede e documenti nel cestino da più di {retentionLabel(retention)} verranno eliminati definitivamente, senza
              chiedere. La documentazione clinica va conservata per almeno 10 anni: sposta nel cestino solo ciò che è stato
              caricato per errore o è un doppione.
            </p>
          )}
        </fieldset>

        <fieldset className="choice-group">
          <legend>Eliminazione definitiva</legend>
          <label className="check-inline">
            <input type="checkbox" checked={requirePassword} onChange={(e) => setRequirePassword(e.target.checked)} disabled={busy} />
            Chiedi la password dell'archivio per eliminare definitivamente dal cestino
          </label>
          {!requirePassword && (
            <p className="callout warning">
              Senza password basta confermare: chiunque usi il computer con l'archivio aperto può eliminare documenti per
              sempre.
            </p>
          )}
        </fieldset>

        {changed && (
          <div className="trash-confirm">
            <div className="field">
              <label htmlFor="trash-pw">Password dell'archivio, per confermare le modifiche</label>
              <input id="trash-pw" type="password" autoComplete="current-password" value={password} onChange={(e) => setPassword(e.target.value)} disabled={busy} />
            </div>
            <div className="row">
              <button type="submit" className="button primary" disabled={!password || busy}>
                Salva
              </button>
              <button
                type="button"
                className="button quiet"
                disabled={busy}
                onClick={() => {
                  setRetention(saved?.retentionDays ?? null);
                  setRequirePassword(saved?.requirePassword ?? true);
                  setPassword("");
                  setError(null);
                }}
              >
                Annulla
              </button>
            </div>
          </div>
        )}
        <div aria-live="polite">
          {message && <p className="callout info">{message}</p>}
          {error && <ErrorCallout message={error} onRetry={!saved ? retry : undefined} />}
        </div>
      </form>
    </section>
  );
}
