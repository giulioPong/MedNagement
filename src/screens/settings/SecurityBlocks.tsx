import { useEffect, useState } from "react";
import { api } from "../../api/commands";
import { IDLE_TIMEOUT_CHOICES, type CommandError, type FontScale, type Preferences, type Theme } from "../../api/types";
import { applyFontScale, applyTheme, preferencesChanged } from "../../preferences";

/** Scelte del blocco: dopo N minuti (e sempre con Win+L e sospensione), oppure mai per
 * inattività, con o senza blocco a Win+L e sospensione. */
const LOCK_CHOICES = [
  ...IDLE_TIMEOUT_CHOICES.filter((m) => m > 0).map((m) => ({ idle: m, session: true, label: `${m} minuti` })),
  { idle: 0, session: true, label: "Mai (si blocca con Win+L)" },
  { idle: 0, session: false, label: "Mai (solo allo spegnimento)" },
];

function lockSaved(idle: number, session: boolean): string {
  if (idle > 0) return `Blocco dopo ${idle} minuti di inattività.`;
  return session ? "Nessun blocco per inattività: resta il blocco con Win+L." : "L'archivio si blocca solo a mano o allo spegnimento.";
}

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
              {LOCK_CHOICES.map((c) => {
                // con un tempo impostato Win+L blocca sempre: la scelta "senza Win+L" c'è solo con "Mai"
                const selected = prefs.idleTimeoutMinutes === c.idle && (c.idle > 0 || prefs.lockOnSessionEvents === c.session);
                return (
                  <label key={c.label} className={`choice${selected ? " selected" : ""}`}>
                    <input
                      type="radio"
                      name="idle"
                      checked={selected}
                      onChange={() =>
                        save({ ...prefs, idleTimeoutMinutes: c.idle, lockOnSessionEvents: c.session }, lockSaved(c.idle, c.session))
                      }
                    />
                    {c.label}
                  </label>
                );
              })}
            </div>
            {prefs.idleTimeoutMinutes === 0 && prefs.lockOnSessionEvents && (
              <p className="callout warning idle-never">
                L'archivio resta aperto finché non lo blocchi tu, premi Win+L, il computer va in sospensione o si spegne.
                Chiunque passi davanti al computer può vedere le schede dei pazienti.
              </p>
            )}
            {prefs.idleTimeoutMinutes === 0 && !prefs.lockOnSessionEvents && (
              <p className="callout danger idle-never">
                L'archivio resta aperto anche dopo Win+L e la sospensione: si chiude solo con "Blocca archivio" o allo
                spegnimento del computer. Chi accede a Windows con questo utente vede le schede dei pazienti senza password.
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
