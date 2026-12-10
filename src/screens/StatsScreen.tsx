import { type ReactNode, useEffect, useState } from "react";
import { errorMessage } from "../api/client";
import { api } from "../api/commands";
import type { MonthCount, StatsReport } from "../api/types";
import { formatBytes } from "../format";

const monthShort = new Intl.DateTimeFormat("it-IT", { month: "short" });
const monthLong = new Intl.DateTimeFormat("it-IT", { month: "long", year: "numeric" });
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

function plural(n: number, one: string, many: string) {
  return `${numberFmt.format(n)} ${n === 1 ? one : many}`;
}

/**
 * Grafico a barre mensile, senza librerie: barre in CSS con i colori del tema. Il grafico è
 * nascosto ai lettori di schermo, che leggono la tabella con gli stessi valori.
 */
function MonthlyBars({ id, title, series, unit }: { id: string; title: string; series: MonthCount[]; unit: [string, string] }) {
  const max = Math.max(1, ...series.map((m) => m.count));
  const total = series.reduce((s, m) => s + m.count, 0);
  return (
    <section className="stats-chart" aria-labelledby={`${id}-title`}>
      <h2 id={`${id}-title`}>{title}</h2>
      <p className="stats-chart-total">
        {periodOf(series)}: <strong>{plural(total, ...unit)}</strong>
      </p>
      <div className="bars" aria-hidden="true">
        {series.map((m) => (
          <div className="bar-col" key={m.month} title={`${monthName(m.month)}: ${plural(m.count, ...unit)}`}>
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

/** Scheda numerica in alto: titolo e righe etichetta → valore. */
function Card({ id, title, rows, children }: { id: string; title: string; rows: [string, string][]; children?: ReactNode }) {
  return (
    <section className="stats-card" aria-labelledby={id}>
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
 * Statistiche dell'archivio: totali, spazio occupato e andamento mensile di schede nuove e
 * visite. Solo conteggi, calcolati in locale: nulla esce dallo studio.
 */
export function StatsScreen() {
  const [stats, setStats] = useState<StatsReport | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    api.getStats().then(
      (s) => alive && setStats(s),
      (e) => alive && setError(errorMessage(e)),
    );
    return () => {
      alive = false;
    };
  }, []);

  if (!stats) {
    return (
      <section className="stats" aria-busy={error === null}>
        <h1>Statistiche</h1>
        {error ? (
          <p className="callout danger" role="alert">
            {error}
          </p>
        ) : (
          <p role="status">
            <span className="spinner" aria-hidden="true" /> Calcolo delle statistiche…
          </p>
        )}
      </section>
    );
  }

  const n = (v: number) => numberFmt.format(v);
  return (
    <section className="stats">
      <h1>Statistiche</h1>
      <p className="lead">Conteggi dell'archivio, calcolati su questo computer.</p>

      <div className="stats-cards">
        <SpaceCard s={stats} />
        <Card
          id="stats-patients"
          title="Pazienti"
          rows={[
            ["Attivi", n(stats.activePatients)],
            ["Nel cestino", n(stats.trashedPatients)],
          ]}
        />
        <Card
          id="stats-docs"
          title="Documenti e richiami"
          rows={[
            ["Documenti attivi", n(stats.activeDocuments)],
            ["Documenti nel cestino", n(stats.trashedDocuments)],
            ["Richiami da fare", n(stats.pendingRecalls)],
          ]}
        >
          <p className="stats-detail">Richiami scaduti da poco o in arrivo entro 30 giorni, come nella pagina iniziale.</p>
        </Card>
      </div>

      <div className="stats-charts">
        <MonthlyBars id="stats-new" title="Nuovi pazienti al mese" series={stats.newPatientsByMonth} unit={["scheda nuova", "schede nuove"]} />
        <MonthlyBars id="stats-visits" title="Visite al mese" series={stats.visitsByMonth} unit={["visita", "visite"]} />
      </div>
      <p className="stats-note">Le visite sono le annotazioni del diario con un motivo; telefonate e appunti senza motivo non contano.</p>
    </section>
  );
}
