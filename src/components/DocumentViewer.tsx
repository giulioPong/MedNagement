import { useCallback, useEffect, useRef, useState, type PointerEvent as RPointerEvent, type WheelEvent } from "react";
import { api } from "../api/commands";
import type { CommandError, DocumentInfo } from "../api/types";
import { formatBytes, formatDate } from "../format";
import { useSession } from "../session/SessionContext";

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
  const [url, setUrl] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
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
        setUrl(created);
      })
      .catch((e: CommandError) => live && setError(e.message));
    return () => {
      live = false;
      if (created) URL.revokeObjectURL(created);
    };
  }, [doc.id, doc.mimeType, enabled]);
  return { url, error };
}

const ZOOM_STEPS = [0.25, 0.5, 0.75, 1, 1.5, 2, 3, 4, 6, 8];

function ImageView({ url, name }: { url: string; name: string }) {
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
    return Math.min(s.clientWidth / natural.w, s.clientHeight / natural.h, 1);
  }, [natural]);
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
      if (e.key === "+" || e.key === "=") step(1);
      else if (e.key === "-") step(-1);
      else if (e.key === "0") reset();
      else if (e.key === "i" || e.key === "I") setInvert((v) => !v);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [step, reset]);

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
          src={url}
          alt={name}
          draggable={false}
          onLoad={(e) => setNatural({ w: e.currentTarget.naturalWidth, h: e.currentTarget.naturalHeight })}
          style={{
            width: natural ? natural.w * scale : undefined,
            transform: `translate(${offset.x}px, ${offset.y}px)`,
            filter: `${invert ? "invert(1) " : ""}brightness(${brightness}%) contrast(${contrast}%)`,
          }}
        />
      </div>
    </div>
  );
}

/**
 * Visualizzatore a schermo intero, a fondo scuro come un negatoscopio. ← → scorrono i
 * documenti della scheda, Esc chiude. Ogni apertura registra OPEN_FILE (lo fa Rust).
 */
export function DocumentViewer(props: { docs: DocumentInfo[]; index: number; onIndex: (i: number) => void; onClose: () => void }) {
  const doc = props.docs[props.index];
  const kind = kindOf(doc);
  const tooBig = doc.sizeBytes > MAX_VIEWER_BYTES;
  const { url, error } = useDocumentUrl(doc, kind !== "none" && !tooBig);
  const closeRef = useRef<HTMLButtonElement>(null);
  const dialogRef = useRef<HTMLDialogElement>(null);
  const { onIndex, onClose, index } = props;
  const count = props.docs.length;
  const { lock } = useSession();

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
      if ((e.target as HTMLElement).tagName === "INPUT") return;
      if (e.key === "ArrowLeft" && index > 0) onIndex(index - 1);
      else if (e.key === "ArrowRight" && index < count - 1) onIndex(index + 1);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose, onIndex, index, count]);

  let body;
  if (tooBig) {
    body = (
      <p className="viewer-message">
        Il file è troppo grande per l'anteprima ({formatBytes(doc.sizeBytes)}, massimo {formatBytes(MAX_VIEWER_BYTES)}). Per
        aprirlo con un altro programma usa “Esporta in ZIP” dalla scheda.
      </p>
    );
  } else if (kind === "none") {
    body = (
      <p className="viewer-message">
        Anteprima non disponibile per questo tipo di file. Per aprirlo con un altro programma usa “Esporta in ZIP” dalla
        scheda.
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
    body = <ImageView key={doc.id} url={url} name={doc.originalFilename} />;
  } else {
    body = <iframe className="pdf-frame" src={url} title={doc.originalFilename} />;
  }

  return (
    <dialog
      ref={dialogRef}
      className="viewer"
      aria-label={`Documento ${doc.originalFilename}`}
      onCancel={(e) => {
        e.preventDefault(); // Esc: chiusura gestita da React, che smonta e revoca l'URL
        onClose();
      }}
    >
      <header className="viewer-bar">
        <div className="viewer-title">
          <strong>{doc.originalFilename}</strong>
          <span>
            {doc.categoryTag}, {formatBytes(doc.sizeBytes)}, aggiunto il {formatDate(doc.createdAt)}
          </span>
        </div>
        <div className="viewer-nav">
          <button type="button" className="button dark" onClick={() => onIndex(index - 1)} disabled={index === 0} aria-label="Documento precedente">
            ←
          </button>
          <span aria-live="polite">
            {index + 1} di {count}
          </span>
          <button type="button" className="button dark" onClick={() => onIndex(index + 1)} disabled={index === count - 1} aria-label="Documento successivo">
            →
          </button>
        </div>
        <button type="button" className="button dark" onClick={() => void lock()}>
          Blocca archivio
        </button>
        <button ref={closeRef} type="button" className="button dark" onClick={onClose}>
          Chiudi
        </button>
      </header>
      <div className="viewer-body">{body}</div>
    </dialog>
  );
}
