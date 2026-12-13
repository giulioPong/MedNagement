import { useEffect, useState } from "react";
import { errorMessage } from "../../api/client";
import { api } from "../../api/commands";
import type { Preferences } from "../../api/types";
import { ErrorCallout } from "../../components/ErrorCallout";
import { ReportProblemDialog } from "../../components/ReportProblem";
import { useUnsavedChanges } from "../../unsaved";

/**
 * Assistenza: l'email di chi aiuta lo studio con l'app e "Segnala un problema", che prepara
 * l'email con la descrizione, i dati tecnici e i log da allegare.
 */
export function SupportBlock() {
  const [prefs, setPrefs] = useState<Preferences | null>(null);
  const [email, setEmail] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);
  const [reporting, setReporting] = useState(false);
  useUnsavedChanges(
    prefs !== null && email.trim() !== prefs.supportEmail && !busy,
  );

  const load = () =>
    api.getPreferences().then(
      (p) => {
        setPrefs(p);
        setEmail(p.supportEmail);
      },
      (e: unknown) => setError(errorMessage(e)),
    );
  useEffect(() => {
    void load();
  }, []);

  async function save(e: React.FormEvent) {
    e.preventDefault();
    if (!prefs) return;
    setBusy(true);
    setError(null);
    setSaved(false);
    try {
      // le altre preferenze si rileggono: potrebbero essere cambiate in un altro riquadro
      const latest = await api.getPreferences();
      const p = await api.setPreferences({ ...latest, supportEmail: email });
      setPrefs(p);
      setEmail(p.supportEmail);
      setSaved(true);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="settings-block" aria-labelledby="support-title">
      <h2 id="support-title">Assistenza</h2>
      <p>
        Se qualcosa non funziona, "Segnala un problema" prepara un'email per chi
        vi fa assistenza, con la descrizione, i dati tecnici dell'app e i log da
        allegare. Niente parte da solo: l'email la mandi tu.
      </p>
      <div>
        <button
          type="button"
          className="button primary"
          onClick={() => setReporting(true)}
        >
          Segnala un problema…
        </button>
      </div>
      <form className="stack narrow" onSubmit={save} noValidate>
        <div className="field">
          <label htmlFor="support-email">Email dell'assistenza</label>
          <input
            id="support-email"
            type="email"
            inputMode="email"
            autoComplete="off"
            spellCheck={false}
            value={email}
            maxLength={254}
            placeholder="assistenza@esempio.it"
            aria-describedby="support-email-hint"
            disabled={!prefs}
            onChange={(e) => {
              setEmail(e.target.value);
              setSaved(false);
            }}
          />
          <p id="support-email-hint" className="hint">
            A chi arrivano le segnalazioni. Se resta vuota, il destinatario si
            sceglie nell'email.
          </p>
        </div>
        <div aria-live="polite">
          {error && <ErrorCallout message={error} />}
          {saved && <p className="saved-note">Salvata.</p>}
        </div>
        <div>
          <button
            type="submit"
            className="button"
            disabled={busy || !prefs || email.trim() === prefs.supportEmail}
          >
            {busy && <span className="spinner" aria-hidden="true" />}
            Salva l'email
          </button>
        </div>
      </form>
      {reporting && <ReportProblemDialog onClose={() => setReporting(false)} />}
    </section>
  );
}
