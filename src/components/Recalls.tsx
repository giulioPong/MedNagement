import { useEffect, useState } from "react";
import { api } from "../api/commands";
import type { Recall } from "../api/types";
import { todayIso } from "../dates";
import { formatAge, formatDate } from "../format";
import { recallWhen } from "./ClinicalDiary";

/**
 * Richiami in scadenza nella pagina iniziale: dal diario clinico, quelli scaduti da poco o in
 * arrivo entro un mese. Niente calendario: un elenco da scorrere, un clic apre la scheda.
 * Se non ce ne sono (o non si riesce a leggerli) non mostra nulla.
 */
export function Recalls(props: { onOpen: (patientId: string) => void }) {
  const [recalls, setRecalls] = useState<Recall[]>([]);
  const today = todayIso();

  useEffect(() => {
    let current = true;
    api.listRecalls().then(
      (r) => current && setRecalls(r),
      () => current && setRecalls([]),
    );
    return () => {
      current = false;
    };
  }, []);

  if (recalls.length === 0) return null;
  const overdue = recalls.filter((r) => r.nextVisitDate < today).length;
  return (
    <section className="recalls" aria-labelledby="recalls-title">
      <h2 id="recalls-title">
        Richiami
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
                {r.lastName} {r.firstName}
                <span className="recall-age"> · {formatAge(r.birthDate)}</span>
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
