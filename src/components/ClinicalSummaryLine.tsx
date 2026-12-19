import type { ClinicalSummary, PatientNote, ToothState } from "../api/types";
import { formatTime } from "../agenda";
import { todayIso } from "../dates";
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

/**
 * Colpo d'occhio sul caso clinico: visite registrate fino a oggi, denti da trattare, ultima
 * visita, richiamo o appuntamento. Sotto il nome nella scheda (`record`) prima di tutto le allergie.
 */
export function ClinicalSummaryLine({ summary: s, variant }: { summary: ClinicalSummary; variant: "list" | "record" }) {
  const today = todayIso();
  const items: { key: string; cls: string; text: string; title?: string }[] = [];
  if (variant === "record" && s.allergies) items.push({ key: "a", cls: "cs-allergy", text: `Allergie: ${s.allergies}` });
  const n = s.visits;
  items.push({ key: "n", cls: "cs-count", text: n === 0 ? "Nessuna visita" : n === 1 ? "1 visita" : `${n} visite`, title: "Annotazioni del diario clinico" });
  if (s.toTreat.length > 0) items.push({ key: "t", cls: "cs-treat", text: `Da trattare: ${formatTeeth(s.toTreat)}`, title: "Denti con carie o da estrarre" });
  if (s.lastVisitDate) {
    const reason = s.lastVisitReason ? ` · ${s.lastVisitReason}` : "";
    items.push({ key: "v", cls: "cs-visit", text: `Ultima visita ${short(s.lastVisitDate)}${reason}`, title: `Ultima visita ${short(s.lastVisitDate)}${reason}` });
  }
  if (s.nextAppointment) {
    // con un appuntamento fissato il richiamo è già a posto (stessa regola di Rust)
    items.push({ key: "p", cls: "cs-recall", text: `Appuntamento ${short(s.nextAppointment.day)}, ${formatTime(s.nextAppointment.startMin)}` });
  } else if (s.nextVisit) {
    const late = s.nextVisit < today;
    items.push({ key: "r", cls: late ? "cs-recall late" : "cs-recall", text: `${late ? "Richiamo scaduto" : "Richiamo"} ${short(s.nextVisit)}` });
  }
  if (items.length === 0) return null;
  return (
    <span className="clinical-summary">
      {items.map((i) => (
        <span key={i.key} className={`cs-item ${i.cls}`} title={i.title}>
          {i.text}
        </span>
      ))}
    </span>
  );
}
