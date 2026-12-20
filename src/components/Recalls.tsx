import { useEffect, useState } from "react";
import { errorMessage } from "../api/client";
import { api } from "../api/commands";
import type { Recall } from "../api/types";
import { todayIso } from "../dates";
import { formatDate } from "../format";
import { recallWhen } from "./ClinicalDiary";
import { ErrorCallout } from "./ErrorCallout";
import { PatientIdentity } from "./PatientIdentity";

/**
 * Richiami in scadenza nella pagina iniziale: dal diario clinico, quelli scaduti da poco o in
 * arrivo entro un mese. Niente calendario: un elenco da scorrere, un clic apre la scheda.
 * Se non ce ne sono non mostra nulla, o `emptyText` se c'è; se non si riesce a leggerli lo dice, con "Riprova".
 */
export function Recalls(props: { onOpen: (patientId: string) => void; emptyText?: string }) {
  const [recalls, setRecalls] = useState<Recall[] | null>(null); // null: non ancora letti
  const [error, setError] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);
  const today = todayIso();

  useEffect(() => {
    let current = true;
    api.listRecalls().then(
      (r) => {
        if (!current) return;
        setRecalls(r);
        setError(null);
      },
      (e: unknown) => current && setError(errorMessage(e)),
    );
    return () => {
      current = false;
    };
  }, [attempt]);

  if (error)
    return (
      <section className="recalls" aria-labelledby="recalls-title">
        <h2 id="recalls-title">Richiami</h2>
        <ErrorCallout message={`Richiami non disponibili: ${error}`} onRetry={() => setAttempt((n) => n + 1)} />
      </section>
    );
  if (recalls === null) return null; // niente "Nessun richiamo" prima di averli letti
  if (recalls.length === 0)
    return props.emptyText ? (
      <section className="recalls" aria-labelledby="recalls-title">
        <h2 id="recalls-title">Richiami</h2>
        <p className="recalls-empty">{props.emptyText}</p>
      </section>
    ) : null;
  const overdue = recalls.filter((r) => r.nextVisitDate < today).length;
  return (
    <section className="recalls" aria-labelledby="recalls-title">
      <h2 id="recalls-title">
        Richiami
        {/* separatore per i lettori di schermo, che altrimenti leggono "Richiami1 scaduto" */}
        <span className="visually-hidden">:</span>{" "}
        <span className="recalls-count">
          {overdue > 0 ? `${overdue} scadut${overdue === 1 ? "o" : "i"}, ` : ""}
          {recalls.length - overdue} in arrivo
        </span>
      </h2>
      <ul className="recall-list">
        {recalls.map((r) => (
          <li key={r.patientId}>
            <button type="button" className="recall" onClick={() => props.onOpen(r.patientId)}>
              <span className="recall-name">
                <PatientIdentity name={`${r.lastName} ${r.firstName}`} birthDate={r.birthDate} />
              </span>
              {r.reason && <span className="recall-reason">{r.reason}</span>}
              <span className={r.nextVisitDate < today ? "recall-chip overdue" : "recall-chip"}>
                {formatDate(r.nextVisitDate)} · {recallWhen(r.nextVisitDate, today)}
              </span>
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}
