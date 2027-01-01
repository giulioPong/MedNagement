import { createPortal } from "react-dom";
import { identityText } from "../format";
import { printPage } from "../print";

/** Immagine già girata e regolata come si vede, pronta per il foglio. */
export interface ImagePrint {
  url: string;
  landscape: boolean;
}

/** Lato più lungo dell'immagine stampata: un A4 a 300 dpi. */
const MAX_PRINT_SIDE = 3508;

/** Ridisegna l'immagine con l'orientamento e le regolazioni del visualizzatore. */
export async function renderForPrint(img: HTMLImageElement, rotation: number, filter: string): Promise<ImagePrint> {
  const { naturalWidth: w, naturalHeight: h } = img;
  const scale = Math.min(1, MAX_PRINT_SIDE / Math.max(w, h));
  const turned = rotation % 180 !== 0;
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round((turned ? h : w) * scale));
  canvas.height = Math.max(1, Math.round((turned ? w : h) * scale));
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("Stampa non riuscita: l'immagine non si può preparare.");
  ctx.filter = filter;
  ctx.translate(canvas.width / 2, canvas.height / 2);
  ctx.rotate((rotation * Math.PI) / 180);
  ctx.drawImage(img, (-w * scale) / 2, (-h * scale) / 2, w * scale, h * scale);
  const blob = await new Promise<Blob | null>((done) => canvas.toBlob(done, "image/png"));
  if (!blob) throw new Error("Stampa non riuscita: l'immagine non si può preparare.");
  return { url: URL.createObjectURL(blob), landscape: canvas.width > canvas.height };
}

/** Foglio con un'immagine: la finestra di stampa si apre quando l'immagine è pronta. */
export function DocumentSheet(props: { image: ImagePrint; patient: { name: string; birthDate: string }; filename: string }) {
  return createPortal(
    <figure className={props.image.landscape ? "print-document landscape" : "print-document"}>
      <figcaption>
        {identityText(props.patient.name, props.patient.birthDate)} · {props.filename}
      </figcaption>
      <img src={props.image.url} alt="" onLoad={() => printPage("document")} />
    </figure>,
    document.body,
  );
}
