import { errorMessage } from "../../api/client";
import { useEffect, useState } from "react";
import { api } from "../../api/commands";
import type { PrintTemplates } from "../../api/types";
import { DEFAULT_CONSENT, DEFAULT_PRIVACY, PLACEHOLDERS } from "../../printTemplates";
import { useUnsavedChanges } from "../../unsaved";
import { ErrorCallout } from "../../components/ErrorCallout";

const FORMS: { key: keyof PrintTemplates; title: string; fallback: string }[] = [
  { key: "consent", title: "Consenso informato", fallback: DEFAULT_CONSENT },
  { key: "privacy", title: "Informativa privacy", fallback: DEFAULT_PRIVACY },
];

/** Testi dei moduli che la scheda del paziente stampa già compilati. */
export function TemplatesBlock() {
  const [saved, setSaved] = useState<PrintTemplates | null>(null);
  const [draft, setDraft] = useState<Record<keyof PrintTemplates, string>>({ consent: "", privacy: "" });
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  // testi modificati e non salvati: uscire dalle Impostazioni chiede prima
  // (a meno di spazi: al salvataggio il testo di serie con uno spazio in più diventa `null`)
  const differs = (text: string, stored: string | null, fallback: string) => text.trim() !== (stored ?? fallback).trim();
  const dirty =
    saved !== null && (differs(draft.consent, saved.consent, DEFAULT_CONSENT) || differs(draft.privacy, saved.privacy, DEFAULT_PRIVACY));
  useUnsavedChanges(dirty && !busy);

  const load = () =>
    api.getPrintTemplates().then(
      (t) => {
        setSaved(t);
        setDraft({ consent: t.consent ?? DEFAULT_CONSENT, privacy: t.privacy ?? DEFAULT_PRIVACY });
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

  async function save() {
    setBusy(true);
    setError(null);
    setMessage(null);
    try {
      // uguale al testo di serie = nessuna personalizzazione (segue gli aggiornamenti dell'app)
      const t = await api.setPrintTemplates({
        consent: draft.consent.trim() === DEFAULT_CONSENT.trim() ? null : draft.consent,
        privacy: draft.privacy.trim() === DEFAULT_PRIVACY.trim() ? null : draft.privacy,
      });
      setSaved(t);
      setMessage("Modelli salvati.");
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  if (!saved && !error) return null;
  return (
    <section className="settings-block" aria-labelledby="templates-title">
      <h2 id="templates-title">Moduli da stampare</h2>
      <p>
        Dalla scheda del paziente, "Stampa", si ottengono consenso informato e informativa privacy già compilati, da far
        firmare e poi caricare con un clic.
      </p>
      <p className="callout warning">
        I testi di serie sono modelli di esempio: completali con i dati dello studio (le parti tra parentesi quadre) e
        falli verificare dal tuo consulente o dall'Ordine prima di usarli.
      </p>
      <details className="placeholders">
        <summary>Quali dati vengono inseriti da soli</summary>
        <p className="hint">
          Al momento della stampa vengono sostituiti:{" "}
          {PLACEHOLDERS.map(([k, v], i) => (
            <span key={k}>
              <code>{k}</code> {v}
              {i < PLACEHOLDERS.length - 1 ? ", " : "."}
            </span>
          ))}
        </p>
      </details>
      {FORMS.map((f) => (
        <div className="field template-field" key={f.key}>
          <div className="section-head">
            <label htmlFor={`tpl-${f.key}`}>{f.title}</label>
            <button type="button" className="button quiet small" onClick={() => setDraft({ ...draft, [f.key]: f.fallback })} disabled={busy}>
              Ripristina il testo di serie
            </button>
          </div>
          <textarea
            id={`tpl-${f.key}`}
            rows={9}
            maxLength={20000}
            value={draft[f.key]}
            onChange={(e) => setDraft({ ...draft, [f.key]: e.target.value })}
            disabled={busy}
          />
        </div>
      ))}
      <div aria-live="polite">
        {message && <p className="callout info">{message}</p>}
        {error && <ErrorCallout message={error} onRetry={!saved ? retry : undefined} />}
      </div>
      <button type="button" className="button primary" onClick={save} disabled={busy}>
        Salva i modelli
      </button>
    </section>
  );
}
