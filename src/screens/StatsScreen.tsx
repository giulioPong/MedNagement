import { useEffect, useState } from "react";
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

/** Spazio dell'archivio rispetto allo spazio libero sul disco del backup. */
function Space({ s }: { s: StatsReport }) {
  const used = s.archiveBytes + s.trashBytes;
  const archive = (
    <>
      L'archivio occupa <strong>{formatBytes(s.archiveBytes)}</strong>
      {s.trashBytes > 0 && <> (più {formatBytes(s.trashBytes)} nel cestino)</>}
    </>
  );
  if (!s.backupConfigured) {
    return (
      <p>
        {archive}. Il backup notturno non è attivo: attivalo in Impostazioni per vedere quanto spazio resta sul disco del backup.
      </p>
    );
  }
  if (s.backupFreeBytes === null) {
    return (
      <p>
        {archive}. Il disco del backup non è raggiungibile: collegalo per vedere quanto spazio resta.
      </p>
    );
  }
  const free = s.backupFreeBytes;
  const share = used + free > 0 ? (used / (used + free)) * 100 : 0;
  return (
    <>
      <p>
        {archive}, sul disco del backup restano <strong>{formatBytes(free)}</strong>.
      </p>
      <div
        className="space-meter"
        role="img"
        aria-label={`Archivio ${formatBytes(used)}, spazio libero sul disco del backup ${formatBytes(free)}`}
      >
        <span className="space-used" style={{ width: `${Math.max(share, used > 0 ? 1 : 0)}%` }} />
      </div>
      <p className="space-legend" aria-hidden="true">
        <span>
          <span className="swatch used" /> Archivio e cestino
        </span>
        <span>
          <span className="swatch free" /> Libero sul disco del backup
        </span>
      </p>
      {free < used && (
        <p className="callout warning">
          Sul disco del backup c'è meno spazio libero di quanto occupa l'archivio: valuta un disco più grande.
        </p>
      )}
    </>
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

  const totals: { label: string; value: number; detail?: string }[] = [
    { label: "Pazienti", value: stats.activePatients, detail: stats.trashedPatients > 0 ? `${plural(stats.trashedPatients, "scheda", "schede")} nel cestino` : undefined },
    { label: "Documenti", value: stats.activeDocuments, detail: stats.trashedDocuments > 0 ? `${plural(stats.trashedDocuments, "documento", "documenti")} nel cestino` : undefined },
    { label: "Richiami da fare", value: stats.pendingRecalls, detail: "scaduti da poco o entro 30 giorni" },
  ];

  return (
    <section className="stats">
      <h1>Statistiche</h1>
      <p className="lead">Conteggi dell'archivio, calcolati su questo computer.</p>

      <dl className="stats-totals">
        {totals.map((t) => (
          <div key={t.label} className="stats-card">
            <dt>{t.label}</dt>
            <dd className="stats-number">{numberFmt.format(t.value)}</dd>
            {t.detail && <dd className="stats-detail">{t.detail}</dd>}
          </div>
        ))}
      </dl>

      <section className="stats-space" aria-labelledby="stats-space-title">
        <h2 id="stats-space-title">Spazio</h2>
        <Space s={stats} />
      </section>

      <div className="stats-charts">
        <MonthlyBars id="stats-new" title="Pazienti nuovi" series={stats.newPatientsByMonth} unit={["scheda nuova", "schede nuove"]} />
        <MonthlyBars id="stats-visits" title="Visite" series={stats.visitsByMonth} unit={["visita", "visite"]} />
      </div>
      <p className="stats-note">Le visite sono le annotazioni del diario con un motivo; telefonate e appunti senza motivo non contano.</p>
    </section>
  );
}
