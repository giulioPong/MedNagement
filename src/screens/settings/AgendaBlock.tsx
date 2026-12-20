import { type FormEvent, useEffect, useState } from "react";
import { errorMessage } from "../../api/client";
import { api } from "../../api/commands";
import type { OpeningHours } from "../../api/types";
import { ErrorCallout } from "../../components/ErrorCallout";
import { TimeField } from "../../components/TimeField";
import { preferencesChanged } from "../../preferences";
import { useUnsavedChanges } from "../../unsaved";

type Draft = { open: number | null; close: number | null; hasBreak: boolean; breakStart: number | null; breakEnd: number | null };

const draftOf = (h: OpeningHours): Draft => ({
  open: h.open, close: h.close, hasBreak: h.breakStart !== null, breakStart: h.breakStart ?? 13 * 60, breakEnd: h.breakEnd ?? 14 * 60,
});

/** Gli stessi controlli li rifà Rust. */
function toHours(d: Draft): OpeningHours | string {
  if (d.open === null || d.close === null) return "Controlla gli orari: scrivili come 09:30.";
  if (d.close <= d.open) return "La chiusura deve essere dopo l'apertura.";
  if (!d.hasBreak) return { open: d.open, close: d.close, breakStart: null, breakEnd: null };
  if (d.breakStart === null || d.breakEnd === null) return "Controlla gli orari: scrivili come 09:30.";
  if (!(d.open < d.breakStart && d.breakStart < d.breakEnd && d.breakEnd < d.close)) return "La pausa deve stare tra l'apertura e la chiusura.";
  return { open: d.open, close: d.close, breakStart: d.breakStart, breakEnd: d.breakEnd };
}

/** Agenda attiva o no e, se è attiva, l'orario dello studio: serve a calcolare gli spazi liberi. */
export function AgendaBlock() {
  const [on, setOn] = useState(true);
  const [saved, setSaved] = useState<Draft | null>(null);
  const [draft, setDraft] = useState<Draft | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [done, setDone] = useState(false);
  const dirty = draft !== null && JSON.stringify(draft) !== JSON.stringify(saved);
  useUnsavedChanges(dirty && !busy);

  const load = () =>
    api.getPreferences().then(
      (p) => {
        setOn(p.agenda);
        setSaved(draftOf(p.openingHours));
        setDraft(draftOf(p.openingHours));
      },
      (e: unknown) => setError(errorMessage(e)),
    );
  useEffect(() => {
    void load();
  }, []);

  const set = (patch: Partial<Draft>) => {
    setDraft((d) => d && { ...d, ...patch });
    setDone(false);
  };

  async function toggle(agenda: boolean) {
    setDone(false);
    setError(null);
    setOn(agenda);
    try {
      preferencesChanged(await api.setPreferences({ ...(await api.getPreferences()), agenda }));
      setDraft(saved); // un orario scritto a metà non resta in sospeso con il modulo nascosto
      setDone(true);
    } catch (err) {
      setOn(!agenda);
      setError(errorMessage(err));
    }
  }

  async function save(e: FormEvent) {
    e.preventDefault();
    if (!draft) return;
    const openingHours = toHours(draft);
    setDone(false);
    if (typeof openingHours === "string") return setError(openingHours);
    setBusy(true);
    setError(null);
    try {
      // le altre preferenze si rileggono: potrebbero essere cambiate in un altro riquadro
      const p = await api.setPreferences({ ...(await api.getPreferences()), openingHours });
      preferencesChanged(p);
      setSaved(draft);
      setDone(true);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="settings-block" aria-labelledby="agenda-title">
      <h2 id="agenda-title">Agenda</h2>
      <p>
        Se non la usi puoi disattivarla: sparisce dal menu, dalla pagina iniziale, dalle schede dei pazienti e dal telefono.
        Gli appuntamenti già scritti non si cancellano, e tornano riattivandola.
      </p>
      {draft && (
        <div className="choices" role="radiogroup" aria-label="Agenda">
          {[true, false].map((v) => (
            <label key={String(v)} className={`choice${on === v ? " selected" : ""}`}>
              <input type="radio" name="agenda" checked={on === v} onChange={() => void toggle(v)} />
              {v ? "Attiva" : "Disattivata"}
            </label>
          ))}
        </div>
      )}
      {!on && (
        <p className="hint">
          Chi ha già un appuntamento fissato resta fuori dai richiami da fare fino a quel giorno. Poi ricompare, se non ha
          fatto la visita.
        </p>
      )}
      {draft && on && (
        <form className="stack narrow agenda-hours" onSubmit={save} noValidate>
          <h3>Orario dello studio</h3>
          <p className="hint">Serve a calcolare gli spazi liberi. Fuori orario si può comunque fissare un appuntamento.</p>
          <div className="time-pair">
            <TimeField id="hours-open" label="Apertura" value={draft.open ?? 0} onChange={(open) => set({ open })} />
            <TimeField id="hours-close" label="Chiusura" value={draft.close ?? 0} onChange={(close) => set({ close })} />
          </div>
          <label className="check-line">
            <input type="checkbox" checked={draft.hasBreak} onChange={(e) => set({ hasBreak: e.target.checked })} />
            Pausa
          </label>
          {draft.hasBreak && (
            <div className="time-pair">
              <TimeField id="hours-break-start" label="Inizio pausa" value={draft.breakStart ?? 13 * 60} onChange={(breakStart) => set({ breakStart })} />
              <TimeField id="hours-break-end" label="Fine pausa" value={draft.breakEnd ?? 14 * 60} onChange={(breakEnd) => set({ breakEnd })} />
            </div>
          )}
          <div>
            <button type="submit" className="button primary" disabled={busy || !dirty}>
              {busy && <span className="spinner" aria-hidden="true" />}
              Salva l'orario
            </button>
          </div>
        </form>
      )}
      <div aria-live="polite">
        {error && (
          <ErrorCallout
            message={error}
            onRetry={
              draft
                ? undefined
                : () => {
                    setError(null);
                    void load();
                  }
            }
          />
        )}
        {done && <p className="saved-note">Salvato.</p>}
      </div>
    </section>
  );
}
