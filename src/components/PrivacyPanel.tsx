import { errorMessage } from "../api/client";
import { useState } from "react";
import { api } from "../api/commands";
import type { DocumentInfo, Patient, Privacy } from "../api/types";
import { todayIso } from "../dates";
import { formatDate, patientIdentity } from "../format";
import { ConfirmDialog } from "./ConfirmDialog";
import { DateField } from "./DateField";
import { PanelTitle } from "./PanelTitle";

/**
 * Informativa privacy firmata: data e documento (la scansione del modulo). In un controllo
 * GDPR va dimostrata per ogni paziente. Stampa del modulo già compilato e caricamento della
 * copia firmata con un clic; si può anche registrare solo la data (modulo cartaceo altrove).
 */
export function PrivacyPanel(props: {
  patient: Patient;
  docs: DocumentInfo[];
  readOnly: boolean;
  onChanged: (p: Privacy) => void;
  onPrint: () => void;
  onUploadSigned: () => void;
  onOpenDocument: (d: DocumentInfo) => void;
}) {
  const pr = props.patient.privacy;
  const [dateOnly, setDateOnly] = useState<string | null | "">(null);
  const [busy, setBusy] = useState(false);
  /** "Togli" chiede conferma: in un controllo GDPR la firma va dimostrata. */
  const [confirmRemove, setConfirmRemove] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const doc = pr.documentId ? props.docs.find((d) => d.id === pr.documentId) : undefined;

  async function save(signedOn: string | null, documentId: string | null) {
    setBusy(true);
    setError(null);
    try {
      props.onChanged(await api.setPrivacy(props.patient.id, signedOn, documentId));
      setDateOnly(null);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
      setConfirmRemove(false);
    }
  }

  return (
    <section className="panel privacy-panel" aria-labelledby="privacy-title">
      <PanelTitle id="privacy-title" icon="privacy">
        Informativa privacy
      </PanelTitle>
      {pr.signedOn ? (
        <p className="status-badge ok">
          <span aria-hidden="true">✓</span> Firmata il {formatDate(pr.signedOn)}
          {doc && (
            <>
              {" · "}
              <button type="button" className="linked-doc" onClick={() => props.onOpenDocument(doc)}>
                {doc.originalFilename}
              </button>
            </>
          )}
          {!doc && <span className="hint"> (modulo firmato non caricato)</span>}
        </p>
      ) : (
        <p className="callout warning">Non registrata: stampa l'informativa, falla firmare e caricala qui.</p>
      )}

      {!props.readOnly && dateOnly === null && (
        <>
          <div className="row">
            <button type="button" className={pr.signedOn ? "button" : "button primary"} onClick={props.onUploadSigned} disabled={busy}>
              Carica l'informativa firmata
            </button>
            <button type="button" className="button" onClick={props.onPrint} disabled={busy}>
              Stampa l'informativa
            </button>
          </div>
          <div className="row privacy-more">
            <button type="button" className="button quiet small" onClick={() => setDateOnly(pr.signedOn ?? todayIso())} disabled={busy}>
              {pr.signedOn ? "Cambia la data" : "Registra solo la data"}
            </button>
            {pr.signedOn && (
              <button type="button" className="button quiet small danger-text" onClick={() => setConfirmRemove(true)} disabled={busy}>
                Togli
              </button>
            )}
          </div>
        </>
      )}
      {dateOnly !== null && (
        <div className="privacy-date">
          <DateField id="privacy-date" label="Data della firma" value={dateOnly ?? ""} onChange={setDateOnly} />
          <div className="row">
            <button
              type="button"
              className="button primary"
              disabled={busy || !dateOnly}
              onClick={() => dateOnly && save(dateOnly, pr.documentId)}
            >
              Salva
            </button>
            <button type="button" className="button quiet" onClick={() => setDateOnly(null)} disabled={busy}>
              Annulla
            </button>
          </div>
        </div>
      )}
      {error && (
        <p className="callout danger" role="alert">
          {error}
        </p>
      )}
      {confirmRemove && pr.signedOn && (
        <ConfirmDialog
          title="Togliere l'informativa firmata?"
          confirmLabel="Togli l'informativa"
          tone="danger"
          busy={busy}
          onConfirm={() => void save(null, null)}
          onCancel={() => setConfirmRemove(false)}
        >
          <p>
            La scheda di <strong>{patientIdentity(props.patient)}</strong> risulterà senza informativa privacy firmata (era
            registrata il {formatDate(pr.signedOn)}).
          </p>
          {doc && <p>Il documento “{doc.originalFilename}” resta tra i documenti del paziente.</p>}
        </ConfirmDialog>
      )}
    </section>
  );
}
