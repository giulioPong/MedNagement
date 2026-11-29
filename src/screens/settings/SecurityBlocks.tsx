import { useEffect, useState } from "react";
import { api } from "../../api/commands";
import { IDLE_TIMEOUT_CHOICES, type CommandError, type FontScale, type Preferences, type Theme } from "../../api/types";
import { applyFontScale, applyTheme } from "../../preferences";

const idleLabel = (m: number) => (m === 0 ? "Mai" : `${m} minuti`);

/** Timeout di inattività, dimensione del testo e sfondo: si salvano appena cambiano. */
export function PreferencesBlock() {
  const [prefs, setPrefs] = useState<Preferences | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState<string | null>(null);

  useEffect(() => {
    api.getPreferences().then(setPrefs, (e: CommandError) => setError(e.message));
  }, []);

  function apply(p: Preferences) {
    applyFontScale(p.fontScale);
    applyTheme(p.theme);
  }

  async function save(next: Preferences, what: string) {
    const prev = prefs;
    setPrefs(next);
    setError(null);
    setSaved(null);
    apply(next);
    try {
      setPrefs(await api.setPreferences(next));
      setSaved(what);
    } catch (e) {
      setPrefs(prev);
      if (prev) apply(prev);
      setError((e as CommandError).message);
    }
  }

  return (
    <section className="settings-block" aria-labelledby="prefs-title">
      <h2 id="prefs-title">Blocco automatico, testo e sfondo</h2>
      {prefs && (
        <div className="prefs-grid">
          <fieldset className="choice-group">
            <legend>Blocca l'archivio dopo</legend>
            <p className="hint">
              Senza movimento di mouse o tastiera per questo tempo, l'archivio si chiude e serve di nuovo la password.
            </p>
            <div className="choices">
              {IDLE_TIMEOUT_CHOICES.map((m) => (
                <label key={m} className={`choice${prefs.idleTimeoutMinutes === m ? " selected" : ""}`}>
                  <input
                    type="radio"
                    name="idle"
                    value={m}
                    checked={prefs.idleTimeoutMinutes === m}
                    onChange={() =>
                      save(
                        { ...prefs, idleTimeoutMinutes: m },
                        m === 0 ? "Nessun blocco per inattività." : `Blocco dopo ${m} minuti di inattività.`,
                      )
                    }
                  />
                  {idleLabel(m)}
                </label>
              ))}
            </div>
            {prefs.idleTimeoutMinutes === 0 && (
              <p className="callout warning idle-never">
                L'archivio resta aperto finché non lo blocchi tu, premi Win+L, il computer va in sospensione o si spegne.
                Chiunque passi davanti al computer può vedere le schede dei pazienti.
              </p>
            )}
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
          <fieldset className="choice-group">
            <legend>Sfondo</legend>
            <div className="choices">
              {(
                [
                  ["dark", "Scuro"],
                  ["light", "Chiaro"],
                ] as [Theme, string][]
              ).map(([v, label]) => (
                <label key={v} className={`choice${prefs.theme === v ? " selected" : ""}`}>
                  <input
                    type="radio"
                    name="theme"
                    value={v}
                    checked={prefs.theme === v}
                    onChange={() => save({ ...prefs, theme: v }, `Sfondo ${label.toLowerCase()}.`)}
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
