import { useRef, useState, type FormEvent } from "react";
import { api } from "../api/commands";
import { pickSavePath } from "../api/dialogs";
import type { AuditExportResult, CommandError } from "../api/types";

const MIN_CHARS = 10;

function todayIso() {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

function ChangePassword() {
  const [oldPw, setOldPw] = useState("");
  const [newPw, setNewPw] = useState("");
  const [repeat, setRepeat] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [done, setDone] = useState(false);
  const inFlight = useRef(false);

  async function submit(e: FormEvent) {
    e.preventDefault();
    if (inFlight.current) return;
    setError(null);
    setDone(false);
    if (!oldPw) return setError("Inserisci la password attuale.");
    if ([...newPw].length < MIN_CHARS) return setError(`La nuova password deve avere almeno ${MIN_CHARS} caratteri.`);
    if (newPw !== repeat) return setError("Le due nuove password non coincidono.");
    if (newPw === oldPw) return setError("La nuova password è uguale a quella attuale.");
    inFlight.current = true;
    setBusy(true);
    try {
      await api.changePassword(oldPw, newPw);
      setOldPw("");
      setNewPw("");
      setRepeat("");
      setDone(true);
    } catch (raw) {
      const err = raw as CommandError;
      setError(err.code === "WRONG_PASSWORD" ? "La password attuale non è corretta." : err.message);
      setOldPw("");
    } finally {
      inFlight.current = false;
      setBusy(false);
    }
  }

  return (
    <section className="settings-block" aria-labelledby="pw-title">
      <h2 id="pw-title">Cambia la password</h2>
      <p>
        Dopo il cambio, l'archivio si apre solo con la nuova password. Le copie di sicurezza fatte prima del cambio si
        aprono ancora con la vecchia: conservala finché quelle copie esistono.
      </p>
      <form onSubmit={submit} className="stack narrow" noValidate>
        <div className="field">
          <label htmlFor="pw-old">Password attuale</label>
          <input id="pw-old" type="password" value={oldPw} onChange={(e) => setOldPw(e.target.value)} autoComplete="current-password" readOnly={busy} />
        </div>
        <div className="field">
          <label htmlFor="pw-new">Nuova password</label>
          <input id="pw-new" type="password" value={newPw} onChange={(e) => setNewPw(e.target.value)} autoComplete="new-password" readOnly={busy} />
        </div>
        <div className="field">
          <label htmlFor="pw-repeat">Ripeti la nuova password</label>
          <input id="pw-repeat" type="password" value={repeat} onChange={(e) => setRepeat(e.target.value)} autoComplete="new-password" readOnly={busy} />
        </div>
        <div aria-live="assertive">
          {error && (
            <p className="callout danger" role="alert">
              {error}
            </p>
          )}
          {done && <p className="callout info">Password cambiata. Da ora usa la nuova password per aprire l'archivio.</p>}
        </div>
        <div>
          <button type="submit" className="button primary" disabled={busy} aria-busy={busy}>
            {busy && <span className="spinner" aria-hidden="true" />}
            {busy ? "Cambio in corso…" : "Cambia la password"}
          </button>
        </div>
      </form>
    </section>
  );
}

function AuditExport() {
  const [from, setFrom] = useState("");
  const [to, setTo] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<{ path: string; r: AuditExportResult } | null>(null);

  async function exportCsv() {
    setError(null);
    setResult(null);
    if (from && to && from > to) return setError("La data iniziale è dopo quella finale.");
    const name = `registro-accessi_${from || "inizio"}_${to || todayIso()}.csv`;
    const dest = await pickSavePath(name, "csv", "registro degli accessi");
    if (!dest) return;
    setBusy(true);
    try {
      setResult({ path: dest, r: await api.exportAuditCsv(dest, from || null, to || null) });
    } catch (e) {
      setError((e as CommandError).message);
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="settings-block" aria-labelledby="audit-title">
      <h2 id="audit-title">Registro degli accessi</h2>
      <p>
        Esporta l'elenco delle operazioni (aperture di schede e documenti, modifiche, esportazioni) in un file che si apre
        con Excel. Contiene solo identificativi, non nomi: per un controllo si confrontano con l'archivio. Lascia vuote le
        date per avere tutto il registro.
      </p>
      <div className="date-range">
        <div className="field">
          <label htmlFor="audit-from">Dal</label>
          <input id="audit-from" type="date" value={from} max={to || todayIso()} onChange={(e) => setFrom(e.target.value)} />
        </div>
        <div className="field">
          <label htmlFor="audit-to">Al</label>
          <input id="audit-to" type="date" value={to} min={from || undefined} max={todayIso()} onChange={(e) => setTo(e.target.value)} />
        </div>
      </div>
      <div aria-live="polite">
        {error && (
          <p className="callout danger" role="alert">
            {error}
          </p>
        )}
        {result && (
          <>
            <p className="callout info">
              Esportate {result.r.rows === 1 ? "1 operazione" : `${result.r.rows} operazioni`} in {result.path}.
            </p>
            <p className={`callout ${result.r.auditOk ? "info" : "danger"}`}>
              {result.r.auditOk
                ? "Verifica del registro: integro, nessuna alterazione rilevata."
                : `Verifica del registro: ${(result.r.auditMessage ?? "non integro").replace(/\.$/, "")}.`}
            </p>
          </>
        )}
      </div>
      <button type="button" className="button primary" onClick={exportCsv} disabled={busy}>
        {busy && <span className="spinner" aria-hidden="true" />}
        Esporta il registro…
      </button>
    </section>
  );
}

export function SettingsScreen() {
  return (
    <section className="settings">
      <h1>Impostazioni</h1>
      <ChangePassword />
      <AuditExport />
    </section>
  );
}
