import { useEffect, useState } from "react";
import { api } from "../../api/commands";
import { IDLE_TIMEOUT_CHOICES, type CommandError, type FontScale, type Preferences, type Theme } from "../../api/types";
import { applyFontScale, applyTheme, preferencesChanged } from "../../preferences";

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
      const savedPrefs = await api.setPreferences(next);
      setPrefs(savedPrefs);
      preferencesChanged(savedPrefs);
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

/** Nome dello studio: compare nella schermata della password e nella barra in alto. */
export function StudioBlock() {
  const [prefs, setPrefs] = useState<Preferences | null>(null);
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);

  useEffect(() => {
    api.getPreferences().then(
      (p) => {
        setPrefs(p);
        setName(p.studioName);
      },
      (e: CommandError) => setError(e.message),
    );
  }, []);

  async function save(e: React.FormEvent) {
    e.preventDefault();
    if (!prefs) return;
    setBusy(true);
    setError(null);
    setSaved(false);
    try {
      // le altre preferenze si rileggono: potrebbero essere cambiate nell'altro riquadro
      const latest = await api.getPreferences();
      const p = await api.setPreferences({ ...latest, studioName: name });
      setPrefs(p);
      setName(p.studioName);
      preferencesChanged(p);
      setSaved(true);
    } catch (err) {
      setError((err as CommandError).message);
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="settings-block" aria-labelledby="studio-title">
      <h2 id="studio-title">Studio</h2>
      <p>Il nome dello studio compare nella schermata della password e in alto, accanto a MedNagement.</p>
      <form className="stack narrow" onSubmit={save} noValidate>
        <div className="field">
          <label htmlFor="studio-name">Nome dello studio</label>
          <input
            id="studio-name"
            type="text"
            value={name}
            maxLength={80}
            placeholder="Studio Dentistico Rossi"
            onChange={(e) => {
              setName(e.target.value);
              setSaved(false);
            }}
          />
        </div>
        <div aria-live="polite">
          {error && (
            <p className="callout danger" role="alert">
              {error}
            </p>
          )}
          {saved && <p className="saved-note">Salvato.</p>}
        </div>
        <div>
          <button type="submit" className="button primary" disabled={busy || !prefs || name === prefs.studioName}>
            {busy && <span className="spinner" aria-hidden="true" />}
            Salva il nome
          </button>
        </div>
      </form>
    </section>
  );
}
