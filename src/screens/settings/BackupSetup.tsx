import { useEffect, useState, type FormEvent } from "react";
import { api } from "../../api/commands";
import { pickFolder } from "../../api/dialogs";
import type { BackupConfig, CommandError, RestoreReport } from "../../api/types";
import { RestoreSummary } from "../../components/RestoreDialog";

/**
 * Configurazione del backup notturno: cartella (meglio un disco esterno), ora, "Esegui
 * adesso", verifica che la copia si riapra, disattivazione. L'attività pianificata la crea
 * Rust; se a quell'ora il computer è spento, il backup parte alla riaccensione.
 */
export function BackupSetup({ onBackupDone }: { onBackupDone: () => void }) {
  const [cfg, setCfg] = useState<BackupConfig | null>(null);
  const [editing, setEditing] = useState(false);
  const [folder, setFolder] = useState<string | null>(null);
  const [time, setTime] = useState("20:00");
  const [busy, setBusy] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [verifyPw, setVerifyPw] = useState("");
  const [verifying, setVerifying] = useState(false);
  const [verified, setVerified] = useState<RestoreReport | null>(null);

  const load = () => api.backupConfig().then(setCfg, (e: CommandError) => setError(e.message));
  useEffect(() => {
    void load();
  }, []);

  async function act(label: string, f: () => Promise<string | void>) {
    setBusy(label);
    setError(null);
    setMessage(null);
    try {
      const m = await f();
      if (m) setMessage(m);
      await load();
      onBackupDone();
    } catch (e) {
      setError((e as CommandError).message);
      await load();
      onBackupDone();
    } finally {
      setBusy(null);
    }
  }

  function startEdit() {
    setFolder(cfg?.folder ?? null);
    setTime(cfg?.time ?? "20:00");
    setEditing(true);
    setMessage(null);
    setError(null);
  }

  function save(e: FormEvent) {
    e.preventDefault();
    if (!folder) return setError("Scegli la cartella del backup.");
    void act("Primo backup in corso…", async () => {
      await api.configureBackup(folder, time);
      setEditing(false);
      return "Backup configurato e primo backup completato.";
    });
  }

  async function verify(e: FormEvent) {
    e.preventDefault();
    if (!cfg?.folder || !verifyPw) return;
    setBusy("Verifica della copia…");
    setError(null);
    setVerified(null);
    try {
      setVerified(await api.verifyBackup(cfg.folder, verifyPw));
      setVerifyPw("");
      setVerifying(false);
    } catch (err) {
      setError((err as CommandError).message);
    } finally {
      setBusy(null);
    }
  }

  if (!cfg) return null;
  return (
    <div className="backup-setup">
      {!editing && !cfg.folder && (
        <div className="callout warning">
          <div>
            <strong>Il backup notturno non è configurato.</strong> Senza una copia su un altro disco, un guasto o un furto del
            computer fa perdere l'archivio.
          </div>
        </div>
      )}
      {!editing && cfg.folder && (
        <>
          <p>
            Ogni giorno alle <strong>{cfg.time}</strong>, copia completa (schede, documenti e chiavi, tutto cifrato) in{" "}
            <strong className="path">{cfg.folder}</strong>.
          </p>
          {!cfg.taskActive && (
            <p className="callout danger" role="alert">
              L'attività pianificata di Windows non c'è più: premi "Cambia cartella o ora" e salva per ricrearla.
            </p>
          )}
          {!cfg.folderAvailable && (
            <p className="callout warning">Adesso la cartella del backup non è raggiungibile: il disco esterno è collegato?</p>
          )}
          {cfg.sameDisk && (
            <p className="callout warning">
              La cartella è sullo stesso disco dei dati: non protegge da un guasto del disco o del computer. Meglio un disco
              esterno.
            </p>
          )}
        </>
      )}

      {editing ? (
        <form className="backup-form" onSubmit={save} noValidate>
          <div className="field">
            <span className="label-like">Cartella del backup</span>
            <div className="row">
              <button type="button" className="button" onClick={async () => setFolder((await pickFolder("Scegli dove salvare il backup")) ?? folder)} disabled={busy !== null}>
                Scegli la cartella…
              </button>
              {folder && <strong className="path">{folder}</strong>}
            </div>
            <p className="hint">Meglio un disco esterno sempre collegato. Dentro verrà creata la cartella MedNagement-backup.</p>
          </div>
          <div className="field">
            <label htmlFor="backup-time">Ora del backup</label>
            <input id="backup-time" type="time" step={60} value={time} onChange={(e) => setTime(e.target.value)} disabled={busy !== null} />
            <p className="hint">Se a quell'ora il computer è spento, il backup parte appena si riaccende.</p>
          </div>
          <div className="row">
            <button type="submit" className="button primary" disabled={!folder || busy !== null}>
              {busy && <span className="spinner" aria-hidden="true" />}
              Salva e fai il primo backup
            </button>
            <button type="button" className="button quiet" onClick={() => setEditing(false)} disabled={busy !== null}>
              Annulla
            </button>
          </div>
        </form>
      ) : (
        <div className="row">
          {cfg.folder && (
            <button type="button" className="button primary" onClick={() => act("Backup in corso…", async () => void (await api.runBackupNow()))} disabled={busy !== null}>
              Esegui backup adesso
            </button>
          )}
          <button type="button" className={cfg.folder ? "button" : "button primary"} onClick={startEdit} disabled={busy !== null}>
            {cfg.folder ? "Cambia cartella o ora" : "Configura backup"}
          </button>
          {cfg.folder && (
            <button type="button" className="button" onClick={() => setVerifying((v) => !v)} disabled={busy !== null} aria-expanded={verifying}>
              Verifica che si riapra
            </button>
          )}
          {cfg.folder && (
            <button
              type="button"
              className="button quiet danger-text"
              onClick={() => act("Disattivazione…", async () => (await api.disableBackup(), "Backup notturno disattivato. Le copie già fatte restano sul disco."))}
              disabled={busy !== null}
            >
              Disattiva
            </button>
          )}
        </div>
      )}

      {verifying && cfg.folder && (
        <form className="backup-verify" onSubmit={verify} noValidate>
          <div className="field">
            <label htmlFor="verify-pw">Password dell'archivio</label>
            <input id="verify-pw" type="password" autoComplete="current-password" value={verifyPw} onChange={(e) => setVerifyPw(e.target.value)} disabled={busy !== null} />
            <p className="hint">La copia si apre in una cartella di prova, come farebbe un ripristino: l'archivio in uso non si tocca.</p>
          </div>
          <button type="submit" className="button" disabled={!verifyPw || busy !== null}>
            Riapri la copia
          </button>
        </form>
      )}

      <div aria-live="polite">
        {busy && (
          <p className="hint">
            <span className="spinner" aria-hidden="true" /> {busy}
          </p>
        )}
        {message && <p className="callout info">{message}</p>}
        {verified && <RestoreSummary r={verified} />}
        {error && (
          <p className="callout danger" role="alert">
            {error}
          </p>
        )}
      </div>
    </div>
  );
}
