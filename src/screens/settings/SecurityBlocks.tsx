import { errorMessage } from "../../api/client";
import { useEffect, useState } from "react";
import { api } from "../../api/commands";
import { IDLE_TIMEOUT_CHOICES, PHONE_IDLE_CHOICES, type FontScale, type Preferences, type Theme } from "../../api/types";
import { applyAnimations, applyFontScale, applyTheme, preferencesChanged } from "../../preferences";
import { useUnsavedChanges } from "../../unsaved";
import { ErrorCallout } from "../../components/ErrorCallout";

/** Scelte del blocco: dopo N minuti (e sempre con Win+L e sospensione), oppure mai per
 * inattività, con o senza blocco a Win+L e sospensione. */
const LOCK_CHOICES = [
  ...IDLE_TIMEOUT_CHOICES.filter((m) => m > 0).map((m) => ({ idle: m, session: true, label: `${m} minuti` })),
  { idle: 0, session: true, label: "Mai (solo con standby)" },
  { idle: 0, session: false, label: "Mai" },
];

function phoneIdleLabel(m: number): string {
  return m === 0 ? "Nessun limite" : m === 60 ? "1 ora" : `${m} minuti`;
}

function lockSaved(idle: number, session: boolean): string {
  if (idle > 0) return `Blocco dopo ${idle} minuti di inattività.`;
  return session ? "Nessun blocco per inattività: resta il blocco con standby." : "L'archivio si blocca solo a mano o allo spegnimento.";
}

/** Timeout di inattività, dimensione del testo e sfondo: si salvano appena cambiano. */
export function PreferencesBlock() {
  const [prefs, setPrefs] = useState<Preferences | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState<string | null>(null);

  const load = () => api.getPreferences().then(setPrefs, (e: unknown) => setError(errorMessage(e)));
  const retry = () => {
    setError(null);
    void load();
  };
  useEffect(() => {
    void load();
  }, []);

  function apply(p: Preferences) {
    applyFontScale(p.fontScale);
    applyTheme(p.theme);
    applyAnimations(p.animations);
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
      setError(errorMessage(e));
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
                L'archivio resta aperto finché non lo blocchi tu, il computer va in sospensione o si spegne.
              </p>
            )}
            {prefs.idleTimeoutMinutes === 0 && !prefs.lockOnSessionEvents && (
              <p className="callout danger idle-never">
                L'archivio resta aperto anche dopo la sospensione: si chiude solo con "Blocca archivio" o allo
                spegnimento del computer. 
              </p>
            )}
          </fieldset>
          <fieldset className="choice-group">
            <legend>Collegamento con il telefono</legend>
            <p className="hint">
              Per "Dal telefono" nella scheda del paziente: senza foto o file per questo tempo, il collegamento si chiude.
              Si chiude comunque con "Disconnetti" e quando l'archivio si blocca.
            </p>
            <div className="choices">
              {PHONE_IDLE_CHOICES.map((m) => (
                <label key={m} className={`choice${prefs.phoneIdleMinutes === m ? " selected" : ""}`}>
                  <input
                    type="radio"
                    name="phone-idle"
                    checked={prefs.phoneIdleMinutes === m}
                    onChange={() =>
                      save(
                        { ...prefs, phoneIdleMinutes: m },
                        m === 0
                          ? "Il collegamento con il telefono resta aperto finché non lo chiudi."
                          : `Il collegamento con il telefono si chiude dopo ${phoneIdleLabel(m)} senza invii.`,
                      )
                    }
                  />
                  {phoneIdleLabel(m)}
                </label>
              ))}
            </div>
            {prefs.phoneIdleMinutes === 0 && prefs.idleTimeoutMinutes > 0 && (
              <p className="hint">
                L'archivio si blocca comunque dopo {prefs.idleTimeoutMinutes} minuti senza usare il computer (le foto
                dal telefono non contano), e con lui si chiude il collegamento.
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
                  ["light", "Chiaro"],
                  ["dark", "Scuro"],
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
          <fieldset className="choice-group">
            <legend>Animazioni</legend>
            <div className="choices">
              {(
                [
                  [true, "Attive"],
                  [false, "Disattivate"],
                ] as [boolean, string][]
              ).map(([v, label]) => (
                <label key={label} className={`choice${prefs.animations === v ? " selected" : ""}`}>
                  <input
                    type="radio"
                    name="animations"
                    value={v ? "on" : "off"}
                    checked={prefs.animations === v}
                    onChange={() => save({ ...prefs, animations: v }, `Animazioni ${label.toLowerCase()}.`)}
                  />
                  {label}
                </label>
              ))}
            </div>
          </fieldset>
        </div>
      )}
      <div aria-live="polite">
        {error && <ErrorCallout message={error} onRetry={!prefs ? retry : undefined} />}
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
  useUnsavedChanges(prefs !== null && name !== prefs.studioName && !busy);

  const load = () =>
    api.getPreferences().then(
      (p) => {
        setPrefs(p);
        setName(p.studioName);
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
      setError(errorMessage(err));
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
            disabled={!prefs} // finché non arriva il nome salvato, che sovrascriverebbe quanto scritto
            onChange={(e) => {
              setName(e.target.value);
              setSaved(false);
            }}
          />
        </div>
        <div aria-live="polite">
          {error && <ErrorCallout message={error} onRetry={!prefs ? retry : undefined} />}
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
