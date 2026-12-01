import { useState, type FormEvent } from "react";
import { api } from "../../api/commands";
import type { CommandError } from "../../api/types";
import { useSafeSavePath } from "../../components/useSafeSavePath";
import { todayIso } from "../../dates";
import { formatBytes } from "../../format";

type Choice = "keep" | "zip" | "delete";

const CHOICES: { id: Choice; title: string; text: string }[] = [
  {
    id: "keep",
    title: "Conserva l'archivio su questo computer",
    text: "Si toglie solo il programma. Schede e documenti restano cifrati nella cartella dei dati: reinstallando MedNagement si ritrova tutto.",
  },
  {
    id: "zip",
    title: "Salva una copia in un file ZIP, poi eliminalo dal computer",
    text: "Lo ZIP contiene l'intero archivio, ancora cifrato: si riapre solo con la password o la chiave di recupero. Dentro c'è un file LEGGIMI con le istruzioni per rimetterlo in uso.",
  },
  {
    id: "delete",
    title: "Elimina l'archivio senza copia",
    text: "Schede, anamnesi, diario clinico, documenti e registro degli accessi vengono cancellati per sempre.",
  },
];

const CONFIRM_WORD = "ELIMINA";

/**
 * Disinstallazione dalle Impostazioni: si sceglie cosa fare dell'archivio, poi l'app si chiude
 * e parte il disinstallatore di Windows. Eliminare l'archivio chiede la password e, senza
 * copia, anche di scrivere ELIMINA.
 */
export function UninstallBlock() {
  const savePath = useSafeSavePath();
  const [open, setOpen] = useState(false);
  const [choice, setChoice] = useState<Choice>("keep");
  const [password, setPassword] = useState("");
  const [confirm, setConfirm] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const needsPassword = choice !== "keep";
  const ready = (!needsPassword || password.length > 0) && (choice !== "delete" || confirm.trim().toUpperCase() === CONFIRM_WORD);

  async function run(e: FormEvent) {
    e.preventDefault();
    if (!ready || busy) return;
    setError(null);
    try {
      if (choice === "zip") {
        const dest = await savePath.pick(`MedNagement-archivio_${todayIso()}.zip`, "zip", "copia dell'archivio");
        if (!dest) return;
        setBusy("Copia dell'archivio in corso…");
        const r = await api.exportArchiveZip(password, dest);
        setBusy(`Copia salvata in ${dest} (${formatBytes(r.bytes)}). Chiusura di MedNagement…`);
      } else {
        setBusy("Chiusura di MedNagement…");
      }
      await api.uninstallApp(choice !== "keep", needsPassword ? password : null);
    } catch (err) {
      setError((err as CommandError).message);
      setBusy(null);
    }
  }

  return (
    <section className="settings-block uninstall" aria-labelledby="uninstall-title">
      <h2 id="uninstall-title">Disinstalla MedNagement</h2>
      {!open ? (
        <>
          <p>Toglie il programma da questo computer. Prima si sceglie cosa fare dell'archivio dei pazienti.</p>
          <button type="button" className="button" onClick={() => setOpen(true)}>
            Disinstalla…
          </button>
        </>
      ) : (
        <form onSubmit={run} className="uninstall-form">
          <fieldset className="uninstall-choices" disabled={busy !== null}>
            <legend>Cosa fare dell'archivio dei pazienti?</legend>
            {CHOICES.map((c) => (
              <label key={c.id} className={`uninstall-choice${choice === c.id ? " selected" : ""}${c.id === "delete" ? " danger" : ""}`}>
                <input type="radio" name="uninstall" checked={choice === c.id} onChange={() => setChoice(c.id)} />
                <span>
                  <strong>{c.title}</strong>
                  <span className="hint">{c.text}</span>
                </span>
              </label>
            ))}
          </fieldset>

          {choice !== "keep" && (
            <p className="callout warning">
              La documentazione clinica va conservata per anni (almeno 10): elimina l'archivio dal computer solo se ne hai
              una copia o se non serve più. La cartella del backup notturno (MedNagement-backup) non viene toccata:
              se non serve più, cancellala a mano.
            </p>
          )}
          {needsPassword && (
            <div className="field">
              <label htmlFor="un-pw">Password dell'archivio</label>
              <input id="un-pw" type="password" autoComplete="current-password" value={password} onChange={(e) => setPassword(e.target.value)} disabled={busy !== null} />
            </div>
          )}
          {choice === "delete" && (
            <div className="field">
              <label htmlFor="un-confirm">
                Per confermare scrivi <strong>{CONFIRM_WORD}</strong>
              </label>
              <input id="un-confirm" type="text" autoComplete="off" value={confirm} onChange={(e) => setConfirm(e.target.value)} disabled={busy !== null} />
            </div>
          )}

          <p className="hint">
            MedNagement si chiude e si apre il disinstallatore di Windows: conferma lì. Se lo annulli, alla prossima apertura
            l'archivio è ancora al suo posto.
          </p>
          <div aria-live="polite">
            {error && (
              <p className="callout danger" role="alert">
                {error}
              </p>
            )}
            {busy && (
              <p className="callout info">
                <span className="spinner" aria-hidden="true" /> {busy}
              </p>
            )}
          </div>
          <div className="row">
            <button type="submit" className={choice === "keep" ? "button primary" : "button danger"} disabled={!ready || busy !== null}>
              {choice === "keep" ? "Disinstalla e conserva l'archivio" : choice === "zip" ? "Salva lo ZIP e disinstalla" : "Elimina tutto e disinstalla"}
            </button>
            <button
              type="button"
              className="button quiet"
              disabled={busy !== null}
              onClick={() => {
                setOpen(false);
                setPassword("");
                setConfirm("");
                setError(null);
              }}
            >
              Annulla
            </button>
          </div>
        </form>
      )}
      {savePath.dialog}
    </section>
  );
}
