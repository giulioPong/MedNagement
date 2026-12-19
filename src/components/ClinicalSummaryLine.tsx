import type { ClinicalSummary, PatientNote, ToothState } from "../api/types";
import { formatShortDay, formatTime } from "../agenda";
import { todayIso } from "../dates";
import { useAgendaOn } from "../preferences";
import { formatTeeth } from "../teeth";

const shortDate = new Intl.DateTimeFormat("it-IT", { day: "numeric", month: "short", year: "numeric" });

/** `2026-03-02` → `2 mar 2026`. */
function short(iso: string): string {
  const [y, m, d] = iso.slice(0, 10).split("-").map(Number);
  return y && m && d ? shortDate.format(new Date(y, m - 1, d)) : iso;
}

/** Denti con lavoro da fare (carie o da estrarre), come `Db::clinical_summary` in Rust. */
export function toTreatOf(chart: ToothState[]): number[] {
  return chart
    .filter((t) => t.conditions.some((c) => c === "carie" || c === "da_estrarre"))
    .map((t) => t.tooth)
    .sort((a, b) => a - b);
}

const newestFirst = (x: PatientNote, y: PatientNote) => y.visitDate.localeCompare(x.visitDate) || y.createdAt.localeCompare(x.createdAt);

/** ISO meno `days` giorni. */
function minusDays(iso: string, days: number): string {
  const [y, m, d] = iso.split("-").map(Number);
  const t = new Date(Date.UTC(y, m - 1, d - days));
  return t.toISOString().slice(0, 10);
}

/**
 * Ultima visita e richiamo dal diario, come `Db::clinical_summary` in Rust. Il richiamo segue
 * la regola della pagina iniziale: l'ultimo indicato, se dopo non ce n'è uno più recente né una
 * visita nei 30 giorni prima della data.
 */
export function lastVisitOf(notes: PatientNote[]): Pick<ClinicalSummary, "lastVisitDate" | "lastVisitReason" | "nextVisit"> {
  const sorted = [...notes].sort(newestFirst);
  const last = sorted[0];
  const i = sorted.findIndex((n) => n.nextVisitDate);
  const withRecall = i >= 0 ? sorted[i] : undefined;
  const done = withRecall && sorted.slice(0, i).some((l) => l.visitDate >= minusDays(withRecall.nextVisitDate!, 30));
  return {
    lastVisitDate: last?.visitDate ?? null,
    lastVisitReason: last?.reason.trim() || null,
    nextVisit: withRecall && !done ? withRecall.nextVisitDate : null,
  };
}

interface Item {
  key: string;
  cls: string;
  /** Nella scheda sta sopra il valore; nell'elenco, dove c'è poco posto, davanti. */
  label: string;
  value: string;
  /** Testo per l'elenco, se "etichetta valore" non suona bene. */
  short?: string;
}

/**
 * Colpo d'occhio sul caso clinico: visite registrate fino a oggi, denti da trattare, ultima
 * visita, richiamo o appuntamento. Nell'elenco (`list`) piccole etichette su una riga; nella scheda
 * (`record`) riquadri da leggere subito, prima le allergie e poi il prossimo appuntamento.
 */
export function ClinicalSummaryLine({ summary: s, variant }: { summary: ClinicalSummary; variant: "list" | "record" }) {
  const agendaOn = useAgendaOn();
  const record = variant === "record";
  const n = s.visits;
  const visits: Item = { key: "n", cls: "cs-count", label: "Visite", value: String(n), short: n === 0 ? "Nessuna visita" : n === 1 ? "1 visita" : `${n} visite` };
  const treat: Item | null = s.toTreat.length > 0 ? { key: "t", cls: "cs-treat", label: "Da trattare", value: formatTeeth(s.toTreat) } : null;
  const last: Item | null = s.lastVisitDate
    ? { key: "v", cls: "cs-visit", label: "Ultima visita", value: `${short(s.lastVisitDate)}${s.lastVisitReason ? ` · ${s.lastVisitReason}` : ""}` }
    : null;
  let next: Item | null = null;
  if (agendaOn && s.nextAppointment) {
    // con un appuntamento fissato il richiamo è già a posto (stessa regola di Rust)
    const { day, startMin } = s.nextAppointment;
    const when = `${short(day)}, ${formatTime(startMin)}`;
    next = { key: "p", cls: "cs-next", label: "Prossimo appuntamento", value: `${formatShortDay(day)} ${when}`, short: `Appuntamento ${when}` };
  } else if (s.nextVisit) {
    const late = s.nextVisit < todayIso();
    next = { key: "r", cls: late ? "cs-recall late" : "cs-recall", label: late ? "Richiamo scaduto" : "Richiamo", value: short(s.nextVisit) };
  }
  const allergies: Item | null = record && s.allergies ? { key: "a", cls: "cs-allergy", label: "Allergie", value: s.allergies } : null;
  const items = (record ? [allergies, next, last, visits, treat] : [visits, treat, last, next]).filter((i) => i !== null);

  if (record) {
    return (
      <dl className="record-summary">
        {items.map((i) => (
          <div key={i.key} className={`cs-item ${i.cls}`}>
            <dt>{i.label}</dt>
            <dd>{i.value}</dd>
          </div>
        ))}
      </dl>
    );
  }
  return (
    <span className="clinical-summary">
      {items.map((i) => {
        const text = i.short ?? `${i.label}${i.key === "t" ? ":" : ""} ${i.value}`;
        return (
          <span key={i.key} className={`cs-item ${i.cls}`} title={text}>
            {text}
          </span>
        );
      })}
    </span>
  );
}
