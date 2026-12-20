import { type ReactNode, useEffect, useState } from "react";
import { errorMessage } from "../api/client";
import { api } from "../api/commands";
import { ErrorCallout } from "../components/ErrorCallout";
import type { MonthCount, StatsReport } from "../api/types";
import { Recalls } from "../components/Recalls";
import { TodayCard } from "../components/TodayCard";
import { formatBytes, plural } from "../format";
import { useStudioName } from "../preferences";

const monthShort = new Intl.DateTimeFormat("it-IT", { month: "short" });
const monthLong = new Intl.DateTimeFormat("it-IT", { month: "long", year: "numeric" });
const monthOnly = new Intl.DateTimeFormat("it-IT", { month: "long" });
const fullDate = new Intl.DateTimeFormat("it-IT", { weekday: "long", day: "numeric", month: "long", year: "numeric" });
const numberFmt = new Intl.NumberFormat("it-IT");

/** `2026-03` → data locale del primo del mese. */
function monthDate(ym: string): Date {
  const [y, m] = ym.split("-").map(Number);
  return new Date(y, (m || 1) - 1, 1);
}

/** Etichetta sotto la barra: `mar`. In 12 mesi consecutivi ogni mese compare una volta sola. */
export function monthLabel(ym: string): string {
  return monthShort.format(monthDate(ym)).replace(".", "");
}

/** `2026-03` → `marzo 2026`. */
export function monthName(ym: string): string {
  return monthLong.format(monthDate(ym));
}

/** Periodo della serie: `gennaio – dicembre 2026`, o `marzo 2025 – febbraio 2026`. */
export function periodOf(series: MonthCount[]): string {
  if (series.length === 0) return "";
  const first = series[0].month;
  const last = series[series.length - 1].month;
  const from = first.slice(0, 4) === last.slice(0, 4) ? monthName(first).replace(/ \d{4}$/, "") : monthName(first);
  return `${from} – ${monthName(last)}`;
}

/** Saluto secondo l'ora: buongiorno fino alle 13, buon pomeriggio fino alle 18, poi buonasera. */
export function greeting(now: Date): string {
  const h = now.getHours();
  return h < 13 ? "Buongiorno" : h < 18 ? "Buon pomeriggio" : "Buonasera";
}

/**
 * Grafico a barre mensile, senza librerie: barre in CSS con i colori del tema, il mese in corso
 * pieno e gli altri più tenui. Il grafico è nascosto ai lettori di schermo, che leggono la
 * tabella con gli stessi valori.
 */
function MonthlyBars({ id, title, series, unit, tall }: { id: string; title: string; series: MonthCount[]; unit: [string, string]; tall?: boolean }) {
  const max = Math.max(1, ...series.map((m) => m.count));
  const total = series.reduce((s, m) => s + m.count, 0);
  const last = series.length - 1;
  return (
    <section className={tall ? "panel stats-chart tall" : "panel stats-chart"} aria-labelledby={`${id}-title`}>
      <h2 id={`${id}-title`}>{title}</h2>
      <p className="stats-chart-total">
        {periodOf(series)}: <strong>{plural(total, ...unit)}</strong>
      </p>
      <div className="bars" aria-hidden="true">
        {series.map((m, i) => (
          <div className={i === last ? "bar-col current" : "bar-col"} key={m.month} title={`${monthName(m.month)}: ${plural(m.count, ...unit)}`}>
            <span className="bar-value">{m.count > 0 ? numberFmt.format(m.count) : ""}</span>
            <span className="bar-track">
              <span className={m.count > 0 ? "bar" : "bar empty"} style={{ height: `${(m.count / max) * 100}%` }} />
            </span>
            <span className="bar-label">{monthLabel(m.month)}</span>
          </div>
        ))}
      </div>
      <table className="visually-hidden">
        <caption>{title}, ultimi 12 mesi</caption>
        <thead>
          <tr>
            <th scope="col">Mese</th>
            <th scope="col">{unit[1][0].toUpperCase() + unit[1].slice(1)}</th>
          </tr>
        </thead>
        <tbody>
          {series.map((m) => (
            <tr key={m.month}>
              <th scope="row">{monthName(m.month)}</th>
              <td>{m.count}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}

/** Icone a tratto, 24×24, nel colore del testo. Decorative: il significato è nell'etichetta. */
const ICONS: Record<string, ReactNode> = {
  patients: (
    <>
      <circle cx="9" cy="8" r="3.5" />
      <path d="M2.5 20c0-3.6 2.9-6.5 6.5-6.5s6.5 2.9 6.5 6.5" />
      <path d="M16 4.8a3.5 3.5 0 0 1 0 6.4M18 13.8c2.1.9 3.5 3 3.5 5.7" />
    </>
  ),
  visits: (
    <>
      <rect x="3" y="4.5" width="18" height="16" rx="2.5" />
      <path d="M3 9.5h18M8 2.5v4M16 2.5v4M8.5 15l2.5 2.5 4.5-5" />
    </>
  ),
  newPatient: (
    <>
      <circle cx="10" cy="8" r="3.5" />
      <path d="M3.5 20c0-3.6 2.9-6.5 6.5-6.5 1.4 0 2.7.4 3.7 1.2M19 14v6M16 17h6" />
    </>
  ),
  recalls: (
    <>
      <path d="M6 16.5V11a6 6 0 0 1 12 0v5.5l1.5 2H4.5z" />
      <path d="M10 21a2.2 2.2 0 0 0 4 0" />
    </>
  ),
  search: (
    <>
      <circle cx="11" cy="11" r="6.5" />
      <path d="M16 16l4.5 4.5" />
    </>
  ),
  plus: <path d="M12 5v14M5 12h14" />,
};

function Icon({ name }: { name: keyof typeof ICONS }) {
  return (
    <svg className="icon" viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      {ICONS[name]}
    </svg>
  );
}

/** Riquadro del colpo d'occhio: icona, numero grande, cosa conta e un confronto sotto. */
function Figure({ icon, value, label, detail, tone }: { icon: string; value: number; label: string; detail?: string; tone?: "warn" }) {
  return (
    <li className={tone ? `figure ${tone}` : "figure"}>
      <span className="figure-icon">
        <Icon name={icon} />
      </span>
      <span className="figure-text">
        <span className="figure-value">{numberFmt.format(value)}</span> <span className="figure-label">{label}</span>
        {detail && <span className="figure-detail">{detail}</span>}
      </span>
    </li>
  );
}

/** Riquadro con titolo e righe etichetta → valore. */
function Card({ id, title, rows, children }: { id: string; title: string; rows: [string, string][]; children?: ReactNode }) {
  return (
    <section className="panel stats-card" aria-labelledby={id}>
      <h2 id={id}>{title}</h2>
      <dl className="stats-rows">
        {rows.map(([label, value]) => (
          <div key={label}>
            <dt>{label}</dt>
            <dd>{value}</dd>
          </div>
        ))}
      </dl>
      {children}
    </section>
  );
}

/** "Spazio e backup": archivio e cestino rispetto allo spazio libero sul disco del backup. */
function SpaceCard({ s }: { s: StatsReport }) {
  const used = s.archiveBytes + s.trashBytes;
  const free = s.backupFreeBytes;
  const rows: [string, string][] = [
    ["Archivio", formatBytes(s.archiveBytes)],
    ["Cestino", formatBytes(s.trashBytes)],
    ["Libero sul disco del backup", free === null ? "—" : formatBytes(free)],
  ];
  let note;
  if (!s.backupConfigured) {
    note = <p className="stats-detail">Il backup notturno non è attivo: attivalo in Impostazioni per vedere quanto spazio resta sul disco del backup.</p>;
  } else if (free === null) {
    note = <p className="stats-detail">Il disco del backup non è raggiungibile: collegalo per vedere quanto spazio resta.</p>;
  } else {
    const share = used + free > 0 ? (used / (used + free)) * 100 : 0;
    note = (
      <>
        <div
          className="space-meter"
          role="img"
          aria-label={`L'archivio occupa ${formatBytes(used)} con il cestino, sul disco del backup restano ${formatBytes(free)}`}
        >
          <span className="space-used" style={{ width: `${Math.max(share, used > 0 ? 1 : 0)}%` }} />
        </div>
        {free < used && (
          <p className="callout warning">Sul disco del backup c'è meno spazio libero di quanto occupa l'archivio: valuta un disco più grande.</p>
        )}
      </>
    );
  }
  return (
    <Card id="stats-space" title="Spazio e backup" rows={rows}>
      {note}
    </Card>
  );
}

/**
 * Pagina iniziale del programma: saluto, azioni più usate, il colpo d'occhio sul mese, i
 * richiami da fare, la giornata e l'andamento degli ultimi 12 mesi. Tutto calcolato in locale:
 * nulla esce dallo studio.
 */
export function StatsScreen(props: { onSearch?: () => void; onNew?: () => void; onOpenPatient?: (id: string) => void; onAgenda?: () => void }) {
  const [stats, setStats] = useState<StatsReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  /** Cresce a ogni "Riprova". */
  const [attempt, setAttempt] = useState(0);
  const studioName = useStudioName();
  const [now] = useState(() => new Date());

  useEffect(() => {
    let alive = true;
    api.getStats().then(
      (s) => alive && setStats(s),
      (e) => alive && setError(errorMessage(e)),
    );
    return () => {
      alive = false;
    };
  }, [attempt]);

  const header = (
    <header className="dash-head">
      <div>
        <h1>{studioName ? `${greeting(now)}, ${studioName}` : greeting(now)}</h1>
        <p className="dash-date">{fullDate.format(now)}</p>
      </div>
      {(props.onSearch || props.onNew) && (
        <div className="dash-actions">
          {props.onSearch && (
            <button type="button" className="button dash-search" onClick={props.onSearch}>
              <Icon name="search" />
              Cerca un paziente
              <kbd>Ctrl+F</kbd>
            </button>
          )}
          {props.onNew && (
            <button type="button" className="button primary" onClick={props.onNew}>
              <Icon name="plus" />
              Nuovo paziente
            </button>
          )}
        </div>
      )}
    </header>
  );

  if (!stats) {
    return (
      <section className="dashboard" aria-busy={error === null}>
        {header}
        {error ? (
          <ErrorCallout
            message={error}
            onRetry={() => {
              setError(null);
              setAttempt((n) => n + 1);
            }}
          />
        ) : (
          <p role="status">
            <span className="spinner" aria-hidden="true" /> Calcolo dei numeri dell'archivio…
          </p>
        )}
      </section>
    );
  }

  const n = (v: number) => numberFmt.format(v);
  const visits = stats.visitsByMonth;
  const fresh = stats.newPatientsByMonth;
  const thisMonth = visits.length ? monthOnly.format(monthDate(visits[visits.length - 1].month)) : "";
  const prevMonth = visits.length > 1 ? monthOnly.format(monthDate(visits[visits.length - 2].month)) : "";
  const at = (s: MonthCount[], back: number) => s[s.length - 1 - back]?.count ?? 0;
  const freshYear = fresh.reduce((t, m) => t + m.count, 0);

  return (
    <section className="dashboard">
      {header}
      {props.onAgenda && <TodayCard onAgenda={props.onAgenda} onOpenPatient={props.onOpenPatient} />}

      <h2 className="visually-hidden">In breve</h2>
      <ul className="figures">
        <Figure
          icon="patients"
          value={stats.activePatients}
          label={stats.activePatients === 1 ? "paziente in archivio" : "pazienti in archivio"}
          detail={stats.trashedPatients > 0 ? `${n(stats.trashedPatients)} nel cestino` : "nessuno nel cestino"}
        />
        <Figure
          icon="visits"
          value={at(visits, 0)}
          label={`${at(visits, 0) === 1 ? "visita" : "visite"} a ${thisMonth}`}
          detail={prevMonth ? `${n(at(visits, 1))} a ${prevMonth}` : undefined}
        />
        <Figure
          icon="newPatient"
          value={at(fresh, 0)}
          label={`${at(fresh, 0) === 1 ? "scheda nuova" : "schede nuove"} a ${thisMonth}`}
          detail={`${n(freshYear)} in 12 mesi`}
        />
        <Figure
          icon="recalls"
          value={stats.pendingRecalls}
          label={stats.pendingRecalls === 1 ? "richiamo da fare" : "richiami da fare"}
          detail="scaduti da poco o entro 30 giorni"
          tone={stats.pendingRecalls > 0 ? "warn" : undefined}
        />
      </ul>

      <div className="dash-grid">
        <div className="dash-main">
          <MonthlyBars id="stats-visits" title="Visite al mese" series={visits} unit={["visita", "visite"]} tall />
          <MonthlyBars id="stats-new" title="Nuovi pazienti al mese" series={fresh} unit={["scheda nuova", "schede nuove"]} />
        </div>
        <aside className="dash-side" aria-label="Richiami e archivio">
          {props.onOpenPatient && <Recalls onOpen={props.onOpenPatient} emptyText="Nessun richiamo scaduto da poco o in arrivo entro 30 giorni." />}
          <Card
            id="stats-archive"
            title="Archivio"
            rows={[
              ["Pazienti attivi", n(stats.activePatients)],
              ["Pazienti nel cestino", n(stats.trashedPatients)],
              ["Documenti attivi", n(stats.activeDocuments)],
              ["Documenti nel cestino", n(stats.trashedDocuments)],
            ]}
          />
          <SpaceCard s={stats} />
        </aside>
      </div>
    </section>
  );
}
