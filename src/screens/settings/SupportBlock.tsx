import { useState } from "react";
import { ReportProblemDialog } from "../../components/ReportProblem";

/**
 * Assistenza: "Segnala un problema" prepara l'email per l'assistenza di MedNagement, con la
 * descrizione, i dati tecnici e i log da allegare. Il destinatario è fisso (`SUPPORT_EMAIL` in
 * Rust) e non si cambia dall'app.
 */
export function SupportBlock() {
  const [reporting, setReporting] = useState(false);

  return (
    <section className="settings-block" aria-labelledby="support-title">
      <h2 id="support-title">Assistenza</h2>
      <p>
        Se qualcosa non funziona, "Segnala un problema" prepara un'email per l'assistenza di MedNagement, con la
        descrizione, i dati tecnici dell'app e i log da allegare. Niente parte da solo: l'email la mandi tu.
      </p>
      <div className="support-report">
        <button type="button" className="button primary" onClick={() => setReporting(true)}>
          Segnala un problema…
        </button>
      </div>
      {reporting && <ReportProblemDialog onClose={() => setReporting(false)} />}
    </section>
  );
}
