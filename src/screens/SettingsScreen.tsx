import { errorMessage, toCommandError } from "../api/client";
import { useRef, useState, type FormEvent } from "react";
import { api } from "../api/commands";
import { useSafeSavePath } from "../components/useSafeSavePath";
import type { AuditExportResult } from "../api/types";
import { DateField } from "../components/DateField";
import { todayIso } from "../dates";
import { useSession } from "../session/SessionContext";
import { ExportLogsBlock, QuarantineBlock, SystemInfoBlock, VerifyArchiveBlock } from "./settings/AdvancedBlocks";
import { AgendaBlock } from "./settings/AgendaBlock";
import { PreferencesBlock, StudioBlock } from "./settings/SecurityBlocks";
import { AuditStatusBlock, BackupStatusBlock } from "./settings/StatusBlocks";
import { UninstallBlock } from "./settings/UninstallBlock";
import { TemplatesBlock } from "./settings/TemplatesBlock";
import { PasswordStrength } from "../components/PasswordStrength";
import { TrashSettingsBlock } from "./settings/TrashSettingsBlock";
import { KeyRotationBlock } from "./settings/KeyRotationBlock";
import { UpdatesBlock } from "./settings/UpdatesBlock";
import { SupportBlock } from "./settings/SupportBlock";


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
    if (!newPw) return setError("Scrivi la nuova password.");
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
      const err = toCommandError(raw);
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
          <PasswordStrength password={newPw} />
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
  // ISO; "" = non indicata (tutto il registro da/fino a), null = testo non valido
  const [from, setFrom] = useState<string | null>("");
  const [to, setTo] = useState<string | null>("");
  const [showDateErrors, setShowDateErrors] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<{ path: string; r: AuditExportResult } | null>(null);
  const savePath = useSafeSavePath();

  async function exportCsv() {
    setError(null);
    setResult(null);
    if (from === null || to === null) {
      setShowDateErrors(true);
      return setError("Controlla le date: scrivile come gg/mm/aaaa, oppure lasciale vuote.");
    }
    if (from && to && from > to) return setError("La data iniziale è dopo quella finale.");
    const name = `registro-accessi_${from || "inizio"}_${to || todayIso()}.csv`;
    const dest = await savePath.pick(name, "csv", "registro degli accessi");
    if (!dest) return;
    setBusy(true);
    try {
      setResult({ path: dest, r: await api.exportAuditCsv(dest, from || null, to || null) });
    } catch (e) {
      setError(errorMessage(e));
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
      <AuditStatusBlock />
      <div className="date-range">
        <DateField id="audit-from" label="Dal" value="" onChange={setFrom} optional showError={showDateErrors} />
        <DateField id="audit-to" label="Al" value="" onChange={setTo} optional showError={showDateErrors} />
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
      {savePath.dialog}
    </section>
  );
}

function RecoveryKey() {
  const { hasRecovery, showRecoveryKey } = useSession();
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function regenerate(e: FormEvent) {
    e.preventDefault();
    if (busy) return;
    setError(null);
    if (!password) return setError("Inserisci la password attuale.");
    setBusy(true);
    try {
      const key = await api.regenerateRecoveryKey(password);
      setPassword("");
      showRecoveryKey(key); // foglio di emergenza, da confermare prima di proseguire
    } catch (raw) {
      setError(errorMessage(raw));
      setPassword("");
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="settings-block" aria-labelledby="rk-title">
      <h2 id="rk-title">Chiave di recupero</h2>
      {hasRecovery ? (
        <p>
          C'è una chiave di recupero: serve a rientrare se dimentichi la password. Generane una nuova se hai perso il foglio
          o se qualcun altro può averlo visto: quella vecchia smette di funzionare quando confermi la nuova.
        </p>
      ) : (
        <p className="callout warning">
          Questo archivio non ha ancora una chiave di recupero. Senza, se dimentichi la password i dati non si possono più
          aprire. Creala adesso e stampala.
        </p>
      )}
      <form onSubmit={regenerate} className="stack narrow" noValidate>
        <div className="field">
          <label htmlFor="rk-password">Password attuale</label>
          <input id="rk-password" type="password" value={password} onChange={(e) => setPassword(e.target.value)} autoComplete="current-password" readOnly={busy} />
        </div>
        {error && (
          <p className="callout danger" role="alert">
            {error}
          </p>
        )}
        <div>
          <button type="submit" className="button primary" disabled={busy} aria-busy={busy}>
            {busy && <span className="spinner" aria-hidden="true" />}
            {hasRecovery ? "Genera una nuova chiave" : "Crea la chiave di recupero"}
          </button>
        </div>
      </form>
    </section>
  );
}

/** Porta nell'archivio le cartelle dei pazienti già presenti sul computer. */
function ImportBlock({ onImport }: { onImport: () => void }) {
  return (
    <section className="settings-block" aria-labelledby="import-title">
      <h2 id="import-title">Importa un archivio esistente</h2>
      <p>
        Porta in MedNagement le cartelle dei pazienti che hai già sul computer o su un disco, con i loro documenti. Prima
        di scrivere qualcosa mostra cosa verrà importato; ripeterla sulla stessa cartella non crea doppioni.
      </p>
      <button type="button" className="button" onClick={onImport}>
        Importa un archivio…
      </button>
    </section>
  );
}

/** Indice della pagina, nell'ordine in cui le sezioni compaiono: id del titolo ed etichetta. */
const SECTIONS: { id: string; label: string }[] = [
  { id: "backup-title", label: "Backup" },
  { id: "studio-title", label: "Studio" },
  { id: "agenda-title", label: "Agenda" },
  { id: "pw-title", label: "Password" },
  { id: "rk-title", label: "Chiave di recupero" },
  { id: "kr-title", label: "Password scoperta da altri" },
  { id: "prefs-title", label: "Blocco e aspetto" },
  { id: "trash-settings-title", label: "Cestino" },
  { id: "templates-title", label: "Moduli da stampare" },
  { id: "audit-title", label: "Registro degli accessi" },
  { id: "updates-title", label: "Aggiornamenti" },
  { id: "support-title", label: "Assistenza" },
  { id: "import-title", label: "Importa un archivio" },
  { id: "advanced-title", label: "Avanzate" },
  { id: "uninstall-title", label: "Disinstalla" },
];

/** Porta alla sezione (aprendo "Avanzate" se serve) e ci sposta il focus, per chi usa la tastiera. */
function goTo(id: string) {
  const el = document.getElementById(id);
  if (!el) return;
  const details = el.closest("details");
  if (details && !details.open) details.open = true;
  el.setAttribute("tabindex", "-1");
  el.scrollIntoView({ block: "start" });
  el.focus({ preventScroll: true });
}

/**
 * Impostazioni: un riquadro per argomento e, a lato (sopra, nella finestra stretta), l'indice
 * per arrivarci con un clic senza scorrere tutta la pagina.
 */
export function SettingsScreen({ onOpenPatient, onImport }: { onOpenPatient: (id: string) => void; onImport: () => void }) {
  return (
    <section className="settings">
      <h1>Impostazioni</h1>
      <div className="settings-layout">
        <nav className="settings-nav" aria-label="Sezioni delle impostazioni">
          <ul>
            {SECTIONS.map((s) => (
              <li key={s.id}>
                <button type="button" onClick={() => goTo(s.id)}>
                  {s.label}
                </button>
              </li>
            ))}
          </ul>
        </nav>
        <div className="settings-body">
          <BackupStatusBlock />
          <StudioBlock />
          <AgendaBlock />
          <ChangePassword />
          <RecoveryKey />
          <KeyRotationBlock />
          <PreferencesBlock />
          <TrashSettingsBlock />
          <TemplatesBlock />
          <AuditExport />
          <UpdatesBlock />
          <SupportBlock />
          <ImportBlock onImport={onImport} />
          <details className="advanced settings-block">
            <summary>
              <h2 id="advanced-title">Avanzate</h2>
              <span className="hint">Verifica dell'archivio, quarantena, log per l'assistenza</span>
            </summary>
            <VerifyArchiveBlock onOpenPatient={onOpenPatient} />
            <QuarantineBlock />
            <ExportLogsBlock />
            <SystemInfoBlock />
          </details>
          <UninstallBlock />
        </div>
      </div>
    </section>
  );
}
