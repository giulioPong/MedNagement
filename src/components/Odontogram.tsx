import { errorMessage } from "../api/client";
import { useEffect, useMemo, useState } from "react";
import { api } from "../api/commands";
import { TOOTH_CONDITIONS, type DocumentInfo, type PatientNote, type ToothCondition, type ToothState } from "../api/types";
import { formatDate } from "../format";
import { ErrorCallout } from "./ErrorCallout";
import { CONDITION_LABELS, CONDITION_SHORT, DECIDUOUS, isDeciduous, PERMANENT } from "../teeth";

function ToothButton(props: { n: number; conditions: ToothCondition[]; selected: boolean; linked: boolean; onClick: () => void }) {
  const c = props.conditions;
  // nessuna condizione non vuol dire "sano": vuol dire che non è stato segnato nulla
  const label = c.length ? c.map((x) => CONDITION_LABELS[x]).join(", ") : "nessuna condizione registrata";
  const classes = ["tooth", ...c.map((x) => `t-${x}`)];
  if (props.selected) classes.push("selected");
  if (c.includes("mancante")) classes.push("missing");
  return (
    <button type="button" className={classes.join(" ")} onClick={props.onClick} aria-pressed={props.selected} aria-label={`Dente ${props.n}: ${label}`} title={`${props.n}: ${label}`}>
      <span className="tooth-n">{props.n}</span>
      <span className="tooth-marks" aria-hidden="true">
        {c.filter((x) => x !== "mancante").map((x) => (
          <span key={x} className={`mark t-${x}`}>
            {CONDITION_SHORT[x]}
          </span>
        ))}
      </span>
      {props.linked && <span className="tooth-linked" aria-hidden="true" />}
    </button>
  );
}

/**
 * Odontogramma (FDI) visto di fronte al paziente: arcata superiore sopra, inferiore sotto,
 * destra del paziente a sinistra. Un clic sul dente apre le sue condizioni (si salvano
 * subito) e le visite e i documenti che lo riguardano.
 */
export function Odontogram(props: {
  patientId: string;
  chart: ToothState[];
  readOnly: boolean;
  docs: DocumentInfo[];
  onChartChange: (chart: ToothState[]) => void;
  onOpenDocuments: (docs: DocumentInfo[], index: number) => void;
}) {
  const [selected, setSelected] = useState<number | null>(null);
  /** Visite per i collegamenti ai denti; `null` finché non arrivano. */
  const [notes, setNotes] = useState<PatientNote[] | null>(null);
  const [notesError, setNotesError] = useState<string | null>(null);
  const [notesAttempt, setNotesAttempt] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const byTooth = useMemo(() => new Map(props.chart.map((t) => [t.tooth, t.conditions])), [props.chart]);
  const [deciduous, setDeciduous] = useState(() => props.chart.some((t) => isDeciduous(t.tooth)));

  useEffect(() => {
    let current = true;
    api.listNotes(props.patientId).then(
      (n) => {
        if (!current) return;
        setNotes(n);
        setNotesError(null);
      },
      (e: unknown) => current && setNotesError(errorMessage(e)),
    );
    return () => {
      current = false;
    };
  }, [props.patientId, notesAttempt]);

  const linkedTeeth = useMemo(() => {
    const s = new Set<number>();
    notes?.forEach((n) => n.teeth.forEach((t) => s.add(t)));
    props.docs.forEach((d) => d.teeth.forEach((t) => s.add(t)));
    return s;
  }, [notes, props.docs]);

  async function toggle(tooth: number, cond: ToothCondition) {
    // mentre salva le caselle restano attive (disattivarle toglieva il fuoco della tastiera), ma
    // un secondo cambio aspetta: partirebbe dallo stato di prima
    if (busy) return;
    const current = byTooth.get(tooth) ?? [];
    const next = current.includes(cond) ? current.filter((c) => c !== cond) : [...current, cond];
    setBusy(true);
    setError(null);
    try {
      const saved = await api.setTooth(props.patientId, tooth, next);
      const rest = props.chart.filter((t) => t.tooth !== tooth);
      props.onChartChange(saved.length ? [...rest, { tooth, conditions: saved }].sort((a, b) => a.tooth - b.tooth) : rest);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  const row = (teeth: number[], cls: string) => (
    <div className={`arch-row ${cls}`}>
      {teeth.map((n) => (
        <span key={n} className="tooth-slot">
          <ToothButton
            n={n}
            conditions={byTooth.get(n) ?? []}
            selected={selected === n}
            linked={linkedTeeth.has(n)}
            onClick={() => setSelected(selected === n ? null : n)}
          />
        </span>
      ))}
    </div>
  );

  const sel = selected;
  const selVisits = sel === null || notes === null ? [] : notes.filter((n) => n.teeth.includes(sel));
  const selDocs = sel === null ? [] : props.docs.filter((d) => d.teeth.includes(sel));

  return (
    <section className="odontogram" aria-labelledby="odonto-title">
      <div className="section-head">
        <h2 id="odonto-title">Odontogramma</h2>
        <label className="check-inline">
          <input type="checkbox" checked={deciduous} onChange={(e) => setDeciduous(e.target.checked)} />
          Mostra i denti da latte
        </label>
      </div>
      <div className="arches" role="group" aria-label="Denti, visti di fronte al paziente">
        <div className="arches-inner">
          <p className="arch-side">
            <span>Destra del paziente</span>
            <span>Sinistra del paziente</span>
          </p>
          {row(PERMANENT.upper, "upper")}
          {deciduous && row(DECIDUOUS.upper, "upper deciduous")}
          <div className="arch-gap" />
          {deciduous && row(DECIDUOUS.lower, "lower deciduous")}
          {row(PERMANENT.lower, "lower")}
        </div>
      </div>
      <ul className="tooth-legend" aria-label="Legenda">
        {TOOTH_CONDITIONS.map((c) => (
          <li key={c}>
            <span className={`mark t-${c}`}>{CONDITION_SHORT[c]}</span> {CONDITION_LABELS[c]}
          </li>
        ))}
        <li className="legend-linked">
          <span className="tooth-linked legend" /> visite o documenti collegati al dente
        </li>
      </ul>
      {error && (
        <p className="callout danger" role="alert">
          {error}
        </p>
      )}

      {sel !== null && (
        <div className="tooth-panel" aria-live="polite">
          <h3>Dente {sel}</h3>
          <fieldset className="tooth-conditions" disabled={props.readOnly} aria-busy={busy}>
            <legend>Condizioni {props.readOnly ? "" : "(si salvano subito)"}</legend>
            {TOOTH_CONDITIONS.map((c) => {
              const on = (byTooth.get(sel) ?? []).includes(c);
              return (
                <label key={c} className={on ? "chip on" : "chip"}>
                  <input type="checkbox" checked={on} onChange={() => toggle(sel, c)} />
                  <span className={`mark t-${c}`}>{CONDITION_SHORT[c]}</span> {CONDITION_LABELS[c]}
                </label>
              );
            })}
          </fieldset>
          <div className="tooth-links">
            <h4>Visite</h4>
            {notesError !== null ? (
              <ErrorCallout
                message={`Le visite non si sono caricate: ${notesError}`}
                onRetry={() => {
                  setNotesError(null);
                  setNotesAttempt((n) => n + 1);
                }}
              />
            ) : notes === null ? (
              <p className="hint">Caricamento delle visite…</p>
            ) : selVisits.length === 0 ? (
              <p className="hint">Nessuna visita indica questo dente.</p>
            ) : (
              <ul>
                {selVisits.map((n) => (
                  <li key={n.id}>
                    <strong>{formatDate(n.visitDate)}</strong>
                    {n.reason && ` · ${n.reason}`}
                    {n.body && <span className="hint"> — {n.body.length > 120 ? `${n.body.slice(0, 120)}…` : n.body}</span>}
                  </li>
                ))}
              </ul>
            )}
            <h4>Documenti</h4>
            {selDocs.length === 0 ? (
              <p className="hint">Nessun documento indica questo dente.</p>
            ) : (
              <div className="visit-extra">
                {selDocs.map((d, i) => (
                  <button key={d.id} type="button" className="linked-doc" onClick={() => props.onOpenDocuments(selDocs, i)}>
                    {d.originalFilename}
                  </button>
                ))}
              </div>
            )}
          </div>
        </div>
      )}
      {sel === null && <p className="hint">Clicca un dente per indicarne lo stato e vedere visite e documenti che lo riguardano.</p>}
    </section>
  );
}
