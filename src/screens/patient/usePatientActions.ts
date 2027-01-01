import { useCallback, useEffect, useRef, useState } from "react";
import { errorMessage } from "../../api/client";
import { api } from "../../api/commands";
import { pickFiles } from "../../api/dialogs";
import type { CategoryTag, DocumentInfo, Patient, PatientNote, UploadReport } from "../../api/types";
import { lastVisitOf } from "../../components/ClinicalSummaryLine";
import type { PrintKind } from "../../components/PrintMenu";
import { useSafeSavePath } from "../../components/useSafeSavePath";
import { todayIso } from "../../dates";
import { formatBytes, formatDate } from "../../format";
import { DEFAULT_CONSENT, DEFAULT_PRIVACY, fillTemplate } from "../../printTemplates";

export type Feedback = {
  tone: "info" | "warning" | "danger";
  text: string;
  items?: string[];
  undo?: () => void;
  /** Pulsante in più (es. "Carica il modulo firmato" dopo la stampa). */
  action?: { label: string; run: () => void };
};

/** Cosa si sta stampando. */
export type Printing =
  | { kind: "sheet"; notes: PatientNote[] | null }
  | { kind: "consent" | "privacy"; text: string };

/**
 * Chiavi delle operazioni in corso: la stessa azione non parte due volte (doppio clic), ma
 * azioni indipendenti restano libere (scaricare un documento mentre se ne sposta un altro).
 */
export const pendingKey = {
  exportZip: "export-zip",
  print: "print",
  uploadSigned: "upload-signed",
  deletePatient: "delete-patient",
  restorePatient: "restore-patient",
  download: (id: string) => `download:${id}`,
  trash: (id: string) => `trash:${id}`,
  restoreDoc: (id: string) => `restore-doc:${id}`,
  category: (id: string) => `cat:${id}`,
  teeth: (id: string) => `teeth:${id}`,
};

const uploadedText = (r: UploadReport) => {
  const ok = r.uploaded.length === 1 ? "Aggiunto 1 documento" : `Aggiunti ${r.uploaded.length} documenti`;
  if (r.failed.length === 0) return `${ok}.`;
  return `${ok}; ${r.failed.length} non ${r.failed.length === 1 ? "è stato aggiunto" : "sono stati aggiunti"}:`;
};

/**
 * Dati della scheda (paziente e documenti) e le azioni della schermata, con esito ed errori
 * in `feedback`. Visite, anamnesi, odontogramma e informativa hanno i loro comandi nei
 * rispettivi componenti; qui arrivano solo i loro risultati (`setPatient`).
 */
export function usePatientActions(id: string, opts: { studio: string; onDeleted: () => void }) {
  const [patient, setPatient] = useState<Patient | null>(null);
  const [docs, setDocs] = useState<DocumentInfo[]>([]);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [feedback, setFeedback] = useState<Feedback | null>(null);
  const [printing, setPrinting] = useState<Printing | null>(null);
  const [printJob, setPrintJob] = useState(0);
  const savePath = useSafeSavePath();

  const inFlight = useRef(new Set<string>());
  const [pending, setPending] = useState<ReadonlySet<string>>(() => new Set());
  const isPending = useCallback((key: string) => pending.has(key), [pending]);

  /** Esegue `fn` solo se la stessa operazione non è già in corso; `undefined` se scartata. */
  const once = useCallback(async <T>(key: string, fn: () => Promise<T>): Promise<T | undefined> => {
    if (inFlight.current.has(key)) return undefined;
    inFlight.current.add(key);
    setPending(new Set(inFlight.current));
    try {
      return await fn();
    } finally {
      inFlight.current.delete(key);
      setPending(new Set(inFlight.current));
    }
  }, []);

  const fail = (e: unknown) => setFeedback({ tone: "danger", text: errorMessage(e) });

  /** La scheda si è vista almeno una volta: da lì in poi un aggiornamento non riuscito non la toglie. */
  const shown = useRef(false);

  /**
   * Carica scheda e documenti; `false` se non è riuscito. Al primo caricamento l'errore prende il
   * posto della scheda; dopo, la scheda resta com'era (con le bozze aperte) e lo si dice.
   */
  const load = useCallback(async (): Promise<boolean> => {
    try {
      const [p, d] = await Promise.all([api.getPatient(id), api.listDocuments(id)]);
      setPatient(p);
      setDocs(d);
      setLoadError(null);
      shown.current = true;
      return true;
    } catch (e) {
      if (!shown.current) {
        setLoadError(errorMessage(e));
        return false;
      }
      setFeedback({
        tone: "warning",
        text: `La scheda non si è aggiornata (${errorMessage(e)}): quello che vedi potrebbe non essere aggiornato.`,
        action: { label: "Aggiorna la scheda", run: () => void load() },
      });
      return false;
    }
  }, [id]);

  useEffect(() => {
    void load();
  }, [load]);

  /** Solo l'elenco dei documenti (es. arrivato un file dal telefono): niente nuovo VIEW_PATIENT. */
  const reloadDocs = useCallback(async () => {
    try {
      setDocs(await api.listDocuments(id));
    } catch (e) {
      setFeedback({ tone: "danger", text: errorMessage(e) });
    }
  }, [id]);

  /** Dati della scheda cambiati altrove (dal telefono: nome, recapiti, anamnesi, visite). */
  const reloadPatient = useCallback(async () => {
    try {
      setPatient(await api.getPatient(id));
    } catch (e) {
      setFeedback({ tone: "danger", text: errorMessage(e) });
    }
  }, [id]);

  /** "Riprova" dopo un caricamento non riuscito: di nuovo lo stato di caricamento, poi i dati. */
  const retryLoad = useCallback(() => {
    setLoadError(null);
    void load();
  }, [load]);

  // ultima visita e richiamo nell'intestazione seguono le modifiche del diario
  const onNotesChange = useCallback(
    (notes: PatientNote[]) => setPatient((p) => (p ? { ...p, summary: { ...p.summary, ...lastVisitOf(notes), visits: notes.length } } : p)),
    [],
  );

  /** Segna firmata oggi l'informativa con quel documento; `null` se riuscito, altrimenti l'errore. */
  async function registerPrivacy(patientId: string, documentId: string): Promise<string | null> {
    try {
      const privacy = await api.setPrivacy(patientId, todayIso(), documentId);
      setPatient((p) => (p ? { ...p, privacy } : p));
      return null;
    } catch (e) {
      return errorMessage(e);
    }
  }

  /** Di nuovo solo la registrazione: il modulo è già tra i documenti. */
  const retryPrivacy = (patientId: string, documentId: string) =>
    once(pendingKey.uploadSigned, async () => {
      const error = await registerPrivacy(patientId, documentId);
      setFeedback(
        error === null
          ? { tone: "info", text: `Informativa registrata con la data di oggi (${formatDate(todayIso())}).` }
          : {
              tone: "warning",
              text: `L'informativa non risulta ancora firmata: ${error}`,
              action: { label: "Registra l'informativa", run: () => void retryPrivacy(patientId, documentId) },
            },
      );
    });

  /** Modulo firmato (scansione): tra i documenti come Consenso; l'informativa si registra. */
  const uploadSigned = (kind: "consent" | "privacy") =>
    once(pendingKey.uploadSigned, async () => {
      if (!patient) return;
      const paths = await pickFiles();
      if (paths.length === 0) return;
      setFeedback(null);
      try {
        const r = await api.uploadDocuments(patient.id, paths.map((path) => ({ path, category: "Consenso" as const })));
        if (r.uploaded.length === 0) {
          setFeedback({ tone: "danger", text: "Il modulo non è stato caricato.", items: r.failed.map((f) => `${f.name}: ${f.message}`) });
          return;
        }
        // da qui i file sono nella scheda: qualunque cosa vada storta dopo, l'elenco si aggiorna
        // e non si dice che il caricamento non è riuscito (verrebbero caricati due volte)
        const signed = kind === "privacy" ? await registerPrivacy(patient.id, r.uploaded[0].id) : null;
        const failed = r.failed.map((f) => `${f.name}: ${f.message}`);
        try {
          setDocs(await api.listDocuments(patient.id));
        } catch (e) {
          failed.push(`Elenco dei documenti non aggiornato: ${errorMessage(e)}`);
        }
        const done =
          kind === "consent"
            ? "Consenso firmato caricato tra i documenti (categoria Consenso)."
            : signed === null
              ? `Informativa firmata caricata e registrata con la data di oggi (${formatDate(todayIso())}).`
              : `Modulo caricato tra i documenti, ma l'informativa non risulta ancora firmata: ${signed}`;
        setFeedback({
          tone: failed.length === 0 && signed === null ? "info" : "warning",
          text: r.failed.length === 0 ? done : `${done} ${uploadedText(r)}`,
          items: failed,
          action: signed === null ? undefined : { label: "Registra l'informativa", run: () => void retryPrivacy(patient.id, r.uploaded[0].id) },
        });
      } catch (e) {
        fail(e);
      }
    });

  const startPrint = (kind: PrintKind) =>
    once(pendingKey.print, async () => {
      if (!patient) return;
      setFeedback(null);
      try {
        if (kind === "sheet" || kind === "sheet-diary") {
          setPrinting({ kind: "sheet", notes: kind === "sheet-diary" ? await api.listNotes(patient.id) : null });
        } else {
          const t = await api.getPrintTemplates();
          const template = (kind === "consent" ? t.consent : t.privacy) ?? (kind === "consent" ? DEFAULT_CONSENT : DEFAULT_PRIVACY);
          setPrinting({ kind, text: fillTemplate(template, patient, opts.studio) });
          const what = kind === "consent" ? "il consenso informato" : "l'informativa privacy";
          setFeedback({
            tone: "info",
            text: `Quando ${what} è firmato, scansionalo (o fotografalo) e caricalo nella scheda.`,
            action: { label: "Carica il modulo firmato", run: () => void uploadSigned(kind) },
          });
        }
        setPrintJob((j) => j + 1);
      } catch (e) {
        fail(e);
      }
    });

  const exportZip = () =>
    once(pendingKey.exportZip, async () => {
      if (!patient) return;
      const dest = await savePath.pick(`${patient.lastName}_${patient.firstName}.zip`.replace(/\s+/g, "_"), "zip", "archivio ZIP");
      if (!dest) return;
      setFeedback(null);
      try {
        const r = await api.exportPatientZip(patient.id, dest);
        const what =
          r.documents === 0
            ? "senza documenti"
            : r.documents === 1
              ? `con 1 documento (${formatBytes(r.plainBytes)})`
              : `con ${r.documents} documenti (${formatBytes(r.plainBytes)})`;
        setFeedback({
          tone: "warning",
          text: `Esportata in ${dest} la scheda completa (anagrafica, anamnesi e diario clinico, file 00_Scheda_paziente) ${what}. Il file ZIP non è protetto da password: conservalo con cura e cancellalo quando non serve più.`,
        });
      } catch (e) {
        fail(e);
      }
    });

  /** Salva il file in chiaro dove si sceglie; restituisce l'esito da mostrare (anche nel visualizzatore). */
  const downloadDocument = async (d: DocumentInfo): Promise<string | null> =>
    (await once(pendingKey.download(d.id), async () => {
      const dot = d.originalFilename.lastIndexOf(".");
      const ext = dot > 0 ? d.originalFilename.slice(dot + 1).toLowerCase() : "";
      const dest = await savePath.pick(d.originalFilename, ext, ext ? `file ${ext.toUpperCase()}` : "file");
      if (!dest) return null;
      setFeedback(null);
      try {
        await api.exportDocument(d.id, dest);
        const text = `“${d.originalFilename}” salvato in ${dest}. Il file non è cifrato: conservalo con cura e cancellalo quando non serve più.`;
        setFeedback({ tone: "warning", text });
        return text;
      } catch (e) {
        const text = errorMessage(e);
        setFeedback({ tone: "danger", text });
        return text;
      }
    })) ?? null;

  const changeCategory = (d: DocumentInfo, category: CategoryTag) =>
    once(pendingKey.category(d.id), async () => {
      if (category === d.categoryTag) return;
      try {
        await api.updateDocumentCategory(d.id, category);
        setDocs((x) => x.map((y) => (y.id === d.id ? { ...y, categoryTag: category } : y)));
      } catch (e) {
        fail(e);
      }
    });

  /**
   * Denti di un documento. Lancia l'errore a chi chiama (il visualizzatore lo mostra lì);
   * `false` se lo stesso salvataggio era già in corso.
   */
  const saveDocumentTeeth = async (d: DocumentInfo, teeth: number[]): Promise<boolean> =>
    (await once(pendingKey.teeth(d.id), async () => {
      const saved = await api.setDocumentTeeth(d.id, teeth);
      setDocs((list) => list.map((x) => (x.id === d.id ? { ...x, teeth: saved } : x)));
      return true;
    })) ?? false;

  /** Orientamento di un'immagine; come per i denti, l'errore lo mostra il visualizzatore. */
  const saveDocumentRotation = async (d: DocumentInfo, rotation: number): Promise<void> => {
    await api.setDocumentRotation(d.id, rotation);
    setDocs((list) => list.map((x) => (x.id === d.id ? { ...x, rotation } : x)));
  };

  const restoreDocument = (d: DocumentInfo) =>
    once(pendingKey.restoreDoc(d.id), async () => {
      try {
        await api.restoreDocument(d.id);
        setFeedback(null);
        await load();
      } catch (e) {
        fail(e);
      }
    });

  const trashDocument = (d: DocumentInfo) =>
    once(pendingKey.trash(d.id), async () => {
      try {
        await api.deleteDocument(d.id);
        setDocs((x) => x.filter((y) => y.id !== d.id));
        setFeedback({
          tone: "info",
          text: `“${d.originalFilename}” spostato nel cestino.`,
          undo: () => void restoreDocument(d),
        });
      } catch (e) {
        fail(e);
      }
    });

  /** Dopo il caricamento dalla finestra di upload: elenco aggiornato ed esito. */
  async function afterUpload(r: UploadReport) {
    if (!(await load())) return; // l'avviso di aggiornamento mancato resta: l'esito si vede ricaricando
    setFeedback({
      tone: r.failed.length === 0 ? "info" : "warning",
      text: uploadedText(r),
      items: r.failed.map((f) => `${f.name}: ${f.message}`),
    });
  }

  /** `true` se la scheda è andata nel cestino (e si è lasciata la schermata). */
  const deletePatient = async (): Promise<boolean> =>
    (await once(pendingKey.deletePatient, async () => {
      if (!patient) return false;
      try {
        await api.deletePatient(patient.id);
        opts.onDeleted();
        return true;
      } catch (e) {
        fail(e);
        return false;
      }
    })) ?? false;

  const restorePatient = () =>
    once(pendingKey.restorePatient, async () => {
      if (!patient) return;
      try {
        await api.restorePatient(patient.id);
        await load();
      } catch (e) {
        fail(e);
      }
    });

  return {
    patient,
    setPatient,
    docs,
    loadError,
    retryLoad,
    feedback,
    setFeedback,
    printing,
    printJob,
    isPending,
    saveDialog: savePath.dialog,
    onNotesChange,
    startPrint,
    uploadSigned,
    exportZip,
    downloadDocument,
    changeCategory,
    saveDocumentTeeth,
    saveDocumentRotation,
    trashDocument,
    afterUpload,
    reloadDocs,
    reloadPatient,
    deletePatient,
    restorePatient,
  };
}
