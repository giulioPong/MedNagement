import { errorMessage } from "../api/client";
import { useCallback, useEffect, useRef, useState, type PointerEvent as RPointerEvent, type RefObject, type WheelEvent } from "react";
import { api } from "../api/commands";
import type { DocumentInfo } from "../api/types";
import { formatBytes, formatDate } from "../format";
import { formatTeeth } from "../teeth";
import { AllergyNote } from "./AllergyNote";
import { PatientIdentity } from "./PatientIdentity";
import { DocumentSheet, renderForPrint, type ImagePrint } from "./DocumentSheet";
import { DownloadIcon, PrintIcon, RotateIcon, ToothIcon } from "./DocTag";
import { TeethField } from "./TeethField";
import { confirmDiscardDraft, useUnsavedChanges } from "../unsaved";

// Tipi che la WebView sa mostrare così come sono.
const IMAGE_TYPES = new Set(["image/jpeg", "image/png", "image/webp", "image/gif", "image/bmp"]);
// TIFF e DICOM (frequenti nei software radiografici): Rust li converte in PNG per l'anteprima.
// I file "generici" (senza estensione, es. DICOM "IM0001" dei sensori) si provano: Rust
// riconosce il contenuto, o risponde che l'anteprima non è disponibile.
const CONVERTED_TYPES = new Set(["image/tiff", "application/dicom", "application/octet-stream"]);
const PDF_TYPE = "application/pdf";
export const MAX_VIEWER_BYTES = 50 * 1024 * 1024; // come `MAX_VIEWER_BYTES` in Rust

type Kind = "image" | "pdf" | "none";
function kindOf(d: DocumentInfo): Kind {
  if (IMAGE_TYPES.has(d.mimeType) || CONVERTED_TYPES.has(d.mimeType)) return "image";
  if (d.mimeType === PDF_TYPE) return "pdf";
  return "none";
}

/**
 * Byte in chiaro → Blob → URL, solo in memoria. Il buffer ricevuto da Rust viene azzerato
 * appena copiato nel Blob; l'URL si revoca allo smontaggio: chiusura, documento successivo
 * o blocco dell'archivio (che smonta tutta l'interfaccia). Le copie che la WebView tiene
 * internamente non sono controllabili da qui: si libera ciò che si può, il prima possibile.
 */
function useDocumentUrl(doc: DocumentInfo, enabled: boolean) {
  // Esito legato al documento che l'ha prodotto: passando al successivo (← →) non si mostra
  // mai l'URL già revocato o l'errore di quello precedente, ma l'attesa del nuovo.
  const [state, setState] = useState<{ id: string; url: string | null; error: string | null } | null>(null);
  useEffect(() => {
    if (!enabled) return;
    let live = true;
    let created: string | null = null;
    api
      .openDocument(doc.id)
      .then((buf) => {
        const bytes = new Uint8Array(buf);
        const blob = new Blob([bytes], { type: CONVERTED_TYPES.has(doc.mimeType) ? "image/png" : doc.mimeType });
        bytes.fill(0); // il Blob ha la sua copia: questa non serve più
        if (!live) return;
        created = URL.createObjectURL(blob);
        setState({ id: doc.id, url: created, error: null });
      })
      .catch((e: unknown) => live && setState({ id: doc.id, url: null, error: errorMessage(e) }));
    return () => {
      live = false;
      if (created) URL.revokeObjectURL(created);
      setState(null); // tornando a questo documento si riparte dall'attesa, non dall'URL revocato
    };
  }, [doc.id, doc.mimeType, enabled]);
  const current = state?.id === doc.id ? state : null;
  return { url: current?.url ?? null, error: current?.error ?? null };
}

const ZOOM_STEPS = [0.25, 0.5, 0.75, 1, 1.5, 2, 3, 4, 6, 8];
/** Spostamento dell'immagine ingrandita con le frecce (con Maiusc, più lungo). */
const PAN_STEP = 60;
const PAN_KEYS: Record<string, [number, number]> = { ArrowLeft: [1, 0], ArrowRight: [-1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] };

type PrepareImage = () => Promise<ImagePrint>;

function ImageView(props: {
  url: string;
  name: string;
  /** Orientamento salvato, in gradi in senso orario. */
  rotation: number;
  onRotate: (rotation: number) => void;
  /** Qui il visualizzatore trova come preparare l'immagine per la stampa. */
  prepareRef: RefObject<PrepareImage | null>;
}) {
  const { url, name, rotation, onRotate, prepareRef } = props;
  const turned = rotation % 180 !== 0;
  const image = useRef<HTMLImageElement>(null);
  const [zoom, setZoom] = useState<number | "fit">("fit");
  const [offset, setOffset] = useState({ x: 0, y: 0 });
  const [invert, setInvert] = useState(false);
  const [brightness, setBrightness] = useState(100);
  const [contrast, setContrast] = useState(100);
  const [natural, setNatural] = useState<{ w: number; h: number } | null>(null);
  const stage = useRef<HTMLDivElement>(null);
  const drag = useRef<{ x: number; y: number; ox: number; oy: number } | null>(null);
  const [, setStageSize] = useState(0);

  // "Adatta" segue le dimensioni della finestra
  useEffect(() => {
    const s = stage.current;
    if (!s) return;
    const ro = new ResizeObserver(() => setStageSize(s.clientWidth * 10000 + s.clientHeight));
    ro.observe(s);
    return () => ro.disconnect();
  }, []);

  const fitScale = useCallback(() => {
    const s = stage.current;
    if (!s || !natural) return 1;
    const [w, h] = turned ? [natural.h, natural.w] : [natural.w, natural.h];
    return Math.min(s.clientWidth / w, s.clientHeight / h, 1);
  }, [natural, turned]);
  const scale = zoom === "fit" ? fitScale() : zoom;

  const step = useCallback(
    (dir: 1 | -1) => {
      const cur = zoom === "fit" ? fitScale() : zoom;
      const next = dir > 0 ? ZOOM_STEPS.find((z) => z > cur + 0.001) : [...ZOOM_STEPS].reverse().find((z) => z < cur - 0.001);
      if (next) setZoom(next);
    },
    [zoom, fitScale],
  );
  const reset = useCallback(() => {
    setZoom("fit");
    setOffset({ x: 0, y: 0 });
    setInvert(false);
    setBrightness(100);
    setContrast(100);
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.target as HTMLElement).tagName === "INPUT") return;
      const pan = PAN_KEYS[e.key];
      if (pan && zoom !== "fit") {
        // ingrandita, le frecce spostano l'immagine invece di cambiare documento
        e.preventDefault();
        e.stopImmediatePropagation();
        const d = e.shiftKey ? PAN_STEP * 4 : PAN_STEP;
        setOffset((o) => ({ x: o.x + pan[0] * d, y: o.y + pan[1] * d }));
      } else if (e.key === "+" || e.key === "=") step(1);
      else if (e.key === "-") step(-1);
      else if (e.key === "0") reset();
      else if (e.key === "i" || e.key === "I") setInvert((v) => !v);
    };
    // in cattura: arriva prima del tasto che cambia documento
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [step, reset, zoom]);

  const filter = `${invert ? "invert(1) " : ""}brightness(${brightness}%) contrast(${contrast}%)`;
  useEffect(() => {
    prepareRef.current = natural ? () => renderForPrint(image.current!, rotation, filter) : null;
    return () => {
      prepareRef.current = null;
    };
  }, [prepareRef, natural, rotation, filter]);

  /** In senso orario o antiorario; al centro, così un'immagine ingrandita non esce dalla vista. */
  function rotate(by: 90 | 270) {
    setOffset({ x: 0, y: 0 });
    onRotate((rotation + by) % 360);
  }

  function onWheel(e: WheelEvent) {
    step(e.deltaY < 0 ? 1 : -1);
  }
  function onPointerDown(e: RPointerEvent) {
    if (zoom === "fit") return;
    drag.current = { x: e.clientX, y: e.clientY, ox: offset.x, oy: offset.y };
    (e.target as HTMLElement).setPointerCapture(e.pointerId);
  }
  function onPointerMove(e: RPointerEvent) {
    const d = drag.current;
    if (d) setOffset({ x: d.ox + e.clientX - d.x, y: d.oy + e.clientY - d.y });
  }

  return (
    <div className="image-view">
      <div className="image-tools" role="toolbar" aria-label="Strumenti immagine">
        <button type="button" className="button dark" onClick={() => step(-1)} aria-label="Riduci">
          −
        </button>
        <span className="zoom-value" aria-live="polite">
          {Math.round(scale * 100)}%
        </span>
        <button type="button" className="button dark" onClick={() => step(1)} aria-label="Ingrandisci">
          +
        </button>
        <button type="button" className="button dark" onClick={() => { setZoom("fit"); setOffset({ x: 0, y: 0 }); }} aria-pressed={zoom === "fit"}>
          Adatta
        </button>
        <button type="button" className="button dark" onClick={() => { setZoom(1); setOffset({ x: 0, y: 0 }); }} aria-pressed={zoom === 1}>
          100%
        </button>
        <span className="tool-sep" aria-hidden="true" />
        <button type="button" className="button dark" onClick={() => rotate(270)} aria-label="Ruota a sinistra" title="Ruota a sinistra">
          <RotateIcon dir="left" />
        </button>
        <button type="button" className="button dark" onClick={() => rotate(90)} aria-label="Ruota a destra" title="Ruota a destra">
          <RotateIcon dir="right" />
        </button>
        <span className="tool-sep" aria-hidden="true" />
        <button type="button" className="button dark" onClick={() => setInvert((v) => !v)} aria-pressed={invert}>
          Negativo
        </button>
        <label className="slider">
          Luminosità
          <input type="range" min={50} max={200} value={brightness} onChange={(e) => setBrightness(Number(e.target.value))} />
        </label>
        <label className="slider">
          Contrasto
          <input type="range" min={50} max={250} value={contrast} onChange={(e) => setContrast(Number(e.target.value))} />
        </label>
        <button type="button" className="button dark" onClick={reset}>
          Ripristina
        </button>
      </div>
      <div
        ref={stage}
        className={zoom === "fit" ? "image-stage" : "image-stage pannable"}
        onWheel={onWheel}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={() => (drag.current = null)}
        onDoubleClick={() => (zoom === "fit" ? setZoom(1) : (setZoom("fit"), setOffset({ x: 0, y: 0 })))}
      >
        <img
          ref={image}
          src={url}
          alt={name}
          draggable={false}
          onLoad={(e) => setNatural({ w: e.currentTarget.naturalWidth, h: e.currentTarget.naturalHeight })}
          style={{
            width: natural ? natural.w * scale : undefined,
            transform: `translate(${offset.x}px, ${offset.y}px)${rotation ? ` rotate(${rotation}deg)` : ""}`,
            filter,
          }}
        />
      </div>
    </div>
  );
}

function Chevron({ dir }: { dir: "left" | "right" }) {
  return (
    <svg viewBox="0 0 24 24" width="28" height="28" aria-hidden="true" focusable="false">
      <path
        d={dir === "left" ? "M15 5l-7 7 7 7" : "M9 5l7 7-7 7"}
        fill="none"
        stroke="currentColor"
        strokeWidth="2.4"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

/**
 * Visualizzatore a schermo intero, a fondo scuro come un negatoscopio (anche con il tema
 * chiaro). ← → (o le frecce ai lati) scorrono i documenti, Esc chiude. Dalla barra si
 * stampa o si scarica il file e si indicano i denti; un'immagine girata resta come la si lascia. Ogni apertura registra OPEN_FILE (lo fa Rust).
 */
export function DocumentViewer(props: {
  /** Di chi sono i documenti: si vede sempre, con le allergie. */
  patient: { name: string; birthDate: string; allergies: string };
  docs: DocumentInfo[];
  index: number;
  onIndex: (i: number) => void;
  onClose: () => void;
  /** Assenti per una scheda nel cestino. `onDownload` restituisce l'esito da mostrare. */
  onDownload?: (d: DocumentInfo) => Promise<string | null>;
  onSaveTeeth?: (d: DocumentInfo, teeth: number[]) => Promise<void>;
  /** Annota la stampa nel registro: se non riesce non si stampa. */
  onBeforePrint?: (d: DocumentInfo) => Promise<void>;
  /** Assente nel cestino: si può girare per guardarla, ma non si salva. */
  onRotate?: (d: DocumentInfo, rotation: number) => Promise<void>;
}) {
  const doc = props.docs[props.index];
  const kind = kindOf(doc);
  const tooBig = doc.sizeBytes > MAX_VIEWER_BYTES;
  const { url, error } = useDocumentUrl(doc, kind !== "none" && !tooBig);
  const closeRef = useRef<HTMLButtonElement>(null);
  const dialogRef = useRef<HTMLDialogElement>(null);
  const { onIndex, onClose, index } = props;
  const count = props.docs.length;
  const [teethOpen, setTeethOpen] = useState(false);
  const [teeth, setTeeth] = useState<number[] | null>(doc.teeth);
  const [note, setNote] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  /** Denti scritti e non salvati: cambiare documento o chiudere li perderebbe, quindi si chiede. */
  const teethDirty = teethOpen && (teeth === null || teeth.join(",") !== doc.teeth.join(","));
  useUnsavedChanges(teethDirty);
  const leave = useCallback(
    (then: () => void) => void confirmDiscardDraft(teethDirty).then((ok) => ok && then()),
    [teethDirty],
  );
  const go = useCallback((i: number) => leave(() => onIndex(i)), [leave, onIndex]);
  const close = useCallback(() => leave(onClose), [leave, onClose]);

  // documento successivo: via il pannello dei denti e l'esito dell'ultimo salvataggio
  useEffect(() => {
    setTeethOpen(false);
    setNote(null);
  }, [doc.id]);

  // ── orientamento: si vede subito e si salva da solo ──
  const [turn, setTurn] = useState<{ id: string; rotation: number } | null>(null);
  const rotation = turn?.id === doc.id ? turn.rotation : doc.rotation;
  /** Salvataggi uno dopo l'altro: con più clic di fila vale l'ultimo. */
  const rotationQueue = useRef(Promise.resolve());
  const wantedRotation = useRef(new Map<string, number>());

  function rotate(next: number) {
    setNote(null);
    setTurn({ id: doc.id, rotation: next });
    const save = props.onRotate;
    if (!save) return;
    wantedRotation.current.set(doc.id, next);
    rotationQueue.current = rotationQueue.current.then(async () => {
      if (wantedRotation.current.get(doc.id) !== next) return; // superato da un clic più recente
      try {
        await save(doc, next);
      } catch (e) {
        setNote(`Orientamento non salvato: ${errorMessage(e)}`);
      }
    });
  }

  // ── stampa ──
  const prepareImage = useRef<PrepareImage | null>(null);
  const pdfFrame = useRef<HTMLIFrameElement>(null);
  const [printing, setPrinting] = useState(false);
  const [sheet, setSheet] = useState<(ImagePrint & { id: string }) | null>(null);
  useEffect(() => () => void (sheet && URL.revokeObjectURL(sheet.url)), [sheet]);
  const printed = useRef(doc.id);
  printed.current = doc.id;

  async function print() {
    if (!props.onBeforePrint || printing) return;
    setNote(null);
    setPrinting(true);
    try {
      const image = kind === "image" ? await prepareImage.current?.() : null;
      if (image === undefined) return; // immagine non ancora disegnata
      await props.onBeforePrint(doc);
      if (printed.current !== doc.id) {
        if (image) URL.revokeObjectURL(image.url);
      } else if (image) {
        setSheet({ ...image, id: doc.id });
      } else {
        pdfFrame.current?.contentWindow?.focus();
        pdfFrame.current?.contentWindow?.print();
      }
    } catch (e) {
      setNote(errorMessage(e));
    } finally {
      setPrinting(false);
    }
  }

  async function download() {
    if (!props.onDownload) return;
    setNote(null);
    setNote(await props.onDownload(doc));
  }

  async function saveTeeth() {
    if (!props.onSaveTeeth || teeth === null) return;
    setSaving(true);
    try {
      await props.onSaveTeeth(doc, teeth);
      setTeethOpen(false);
      setNote(teeth.length ? `Denti salvati: ${formatTeeth(teeth)}.` : "Denti tolti dal documento.");
    } catch (e) {
      setNote(errorMessage(e));
    } finally {
      setSaving(false);
    }
  }

  useEffect(() => {
    // <dialog> modale nativo: il Tab resta qui dentro e il resto della pagina è inerte
    const d = dialogRef.current;
    if (d && !d.open) d.showModal();
    closeRef.current?.focus();
    // la pagina sotto non deve scorrere né mostrare la sua barra
    const root = document.documentElement;
    const prev = root.style.overflow;
    root.style.overflow = "hidden";
    return () => {
      root.style.overflow = prev;
      d?.close();
    };
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (/^(INPUT|TEXTAREA|SELECT)$/.test((e.target as HTMLElement).tagName)) return;
      if (e.key === "ArrowLeft" && index > 0) go(index - 1);
      else if (e.key === "ArrowRight" && index < count - 1) go(index + 1);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [go, index, count]);

  // per aprirlo con un altro programma: lo si scarica; nel cestino (senza download) dallo ZIP
  const elsewhere = props.onDownload ? (
    <button type="button" className="button dark" onClick={() => void download()}>
      Scarica per aprirlo con un altro programma
    </button>
  ) : (
    <> Per aprirlo con un altro programma usa “Esporta in ZIP” dalla scheda.</>
  );
  let body;
  if (tooBig) {
    body = (
      <p className="viewer-message stacked">
        Il file è troppo grande per l'anteprima ({formatBytes(doc.sizeBytes)}, massimo {formatBytes(MAX_VIEWER_BYTES)}).
        {elsewhere}
      </p>
    );
  } else if (kind === "none") {
    body = (
      <p className="viewer-message stacked">
        Anteprima non disponibile per questo tipo di file.
        {elsewhere}
      </p>
    );
  } else if (error) {
    body = (
      <p className="viewer-message" role="alert">
        {error}
      </p>
    );
  } else if (!url) {
    body = (
      <p className="viewer-message" aria-busy="true">
        <span className="spinner" aria-hidden="true" /> Apertura del documento…
      </p>
    );
  } else if (kind === "image") {
    body = <ImageView key={doc.id} url={url} name={doc.originalFilename} rotation={rotation} onRotate={rotate} prepareRef={prepareImage} />;
  } else {
    body = <iframe ref={pdfFrame} className="pdf-frame" src={url} title={doc.originalFilename} />;
  }

  return (
    <dialog
      ref={dialogRef}
      className="viewer"
      aria-label={`Documento ${doc.originalFilename}`}
      onCancel={(e) => {
        e.preventDefault(); // Esc: chiusura gestita da React, che smonta e revoca l'URL
        close();
      }}
    >
      {sheet?.id === doc.id && <DocumentSheet key={sheet.url} image={sheet} patient={props.patient} filename={doc.originalFilename} />}
      <div className="viewer-patient">
        <span className="viewer-patient-who">
          <PatientIdentity name={props.patient.name} birthDate={props.patient.birthDate} />
        </span>
        <AllergyNote allergies={props.patient.allergies} />
      </div>
      <header className="viewer-bar">
        <div className="viewer-title">
          <strong>{doc.originalFilename}</strong>
          <span>
            {doc.categoryTag}, {formatBytes(doc.sizeBytes)}, aggiunto il {formatDate(doc.createdAt)}
            {doc.teeth.length > 0 && <>, denti {formatTeeth(doc.teeth)}</>}
          </span>
        </div>
        {count > 1 && (
          <span className="viewer-count" aria-live="polite">
            {index + 1} di {count}
          </span>
        )}
        <div className="viewer-actions">
          {props.onSaveTeeth && (
            <button
              type="button"
              className={doc.teeth.length > 0 ? "icon-button has-value" : "icon-button"}
              aria-expanded={teethOpen}
              aria-label={`Denti del documento${doc.teeth.length > 0 ? `: ${formatTeeth(doc.teeth)}` : ""}`}
              title={doc.teeth.length > 0 ? `Denti: ${formatTeeth(doc.teeth)}` : "Indica i denti a cui si riferisce"}
              onClick={() => {
                setTeeth(doc.teeth);
                setTeethOpen((o) => !o);
              }}
            >
              <ToothIcon />
            </button>
          )}
          {props.onBeforePrint && url && (
            <button type="button" className="icon-button" onClick={() => void print()} disabled={printing} aria-label="Stampa" title="Stampa">
              <PrintIcon />
            </button>
          )}
          {props.onDownload && (
            <button type="button" className="icon-button" onClick={() => void download()} aria-label="Scarica il file" title="Scarica il file">
              <DownloadIcon />
            </button>
          )}
          <button ref={closeRef} type="button" className="button dark" onClick={close}>
            Chiudi
          </button>
        </div>
      </header>
      {teethOpen && (
        <form
          className="viewer-teeth"
          onSubmit={(e) => {
            e.preventDefault();
            void saveTeeth();
          }}
        >
          <TeethField key={doc.id} id="viewer-teeth" label="Denti a cui si riferisce" value={doc.teeth} onChange={setTeeth} />
          <span className="row">
            <button type="submit" className="button primary small" disabled={teeth === null || saving}>
              Salva
            </button>
            <button type="button" className="button quiet small" onClick={() => setTeethOpen(false)}>
              Annulla
            </button>
          </span>
        </form>
      )}
      <div aria-live="polite">{note && <p className="viewer-note">{note}</p>}</div>
      <div className="viewer-body">
        {body}
        {index > 0 && (
          <button type="button" className="viewer-arrow prev" onClick={() => go(index - 1)} aria-label="Documento precedente" title="Precedente (←)">
            <Chevron dir="left" />
          </button>
        )}
        {index < count - 1 && (
          <button type="button" className="viewer-arrow next" onClick={() => go(index + 1)} aria-label="Documento successivo" title="Successivo (→)">
            <Chevron dir="right" />
          </button>
        )}
      </div>
    </dialog>
  );
}
