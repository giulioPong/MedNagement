import { useEffect, useState } from "react";
import { api } from "../../api/commands";
import { IDLE_TIMEOUT_CHOICES, type CommandError, type FontScale, type Preferences } from "../../api/types";
import { applyFontScale } from "../../preferences";

/** Timeout di inattività e dimensione del testo: si salvano appena cambiano. */
export function PreferencesBlock() {
  const [prefs, setPrefs] = useState<Preferences | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState<string | null>(null);

  useEffect(() => {
    api.getPreferences().then(setPrefs, (e: CommandError) => setError(e.message));
  }, []);

  async function save(next: Preferences, what: string) {
    const prev = prefs;
    setPrefs(next);
    setError(null);
    setSaved(null);
    applyFontScale(next.fontScale);
    try {
      setPrefs(await api.setPreferences(next));
      setSaved(what);
    } catch (e) {
      setPrefs(prev);
      if (prev) applyFontScale(prev.fontScale);
      setError((e as CommandError).message);
    }
  }

  return (
    <section className="settings-block" aria-labelledby="prefs-title">
      <h2 id="prefs-title">Blocco automatico e testo</h2>
      {prefs && (
        <div className="prefs-grid">
          <fieldset className="choice-group">
            <legend>Blocca l'archivio dopo</legend>
            <p className="hint">
              Senza mouse né tastiera per questo tempo, l'archivio si chiude e serve di nuovo la password. Si blocca
              anche subito con Win+L, cambiando utente o quando il computer va in sospensione.
            </p>
            <div className="choices">
              {IDLE_TIMEOUT_CHOICES.map((m) => (
                <label key={m} className={`choice${prefs.idleTimeoutMinutes === m ? " selected" : ""}`}>
                  <input
                    type="radio"
                    name="idle"
                    value={m}
                    checked={prefs.idleTimeoutMinutes === m}
                    onChange={() => save({ ...prefs, idleTimeoutMinutes: m }, `Blocco dopo ${m} minuti di inattività.`)}
                  />
                  {m} minuti
                </label>
              ))}
            </div>
          </fieldset>
          <fieldset className="choice-group">
            <legend>Dimensione del testo</legend>
            <div className="choices">
              {(
                [
                  ["normal", "Normale"],
                  ["large", "Grande"],
                ] as [FontScale, string][]
              ).map(([v, label]) => (
                <label key={v} className={`choice${prefs.fontScale === v ? " selected" : ""}`}>
                  <input
                    type="radio"
                    name="font"
                    value={v}
                    checked={prefs.fontScale === v}
                    onChange={() => save({ ...prefs, fontScale: v }, `Testo ${label.toLowerCase()}.`)}
                  />
                  {label}
                </label>
              ))}
            </div>
          </fieldset>
        </div>
      )}
      <div aria-live="polite">
        {error && (
          <p className="callout danger" role="alert">
            {error}
          </p>
        )}
        {saved && <p className="saved-note">Salvato: {saved}</p>}
      </div>
    </section>
  );
}
