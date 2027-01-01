// Regressione: scorrendo i documenti con le frecce, il visualizzatore non deve mostrare
// l'errore o l'immagine (URL già revocato) del documento precedente.

import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { DocumentInfo } from "../api/types";

type Pending = { resolve: (b: ArrayBuffer) => void; reject: (e: unknown) => void };
const pending = new Map<string, Pending>();
const openDocument = vi.fn(
  (id: string) => new Promise<ArrayBuffer>((resolve, reject) => pending.set(id, { resolve, reject })),
);
vi.mock("../api/commands", () => ({ api: { openDocument } }));
vi.mock("../api/dialogs", async (original) => ({ ...(await original<object>()), askDiscardChanges: async () => window.confirm("perdi?") }));

const { DocumentViewer } = await import("./DocumentViewer");

const doc = (id: string): DocumentInfo => ({
  id,
  patientId: "p1",
  originalFilename: `${id}.png`,
  mimeType: "image/png",
  categoryTag: "Panoramica",
  sizeBytes: 1000,
  createdAt: "2026-01-01T10:00:00Z",
  deletedAt: null,
  teeth: [], rotation: 0,
});
const DOCS = [doc("a"), doc("b"), doc("c")];

function Viewer({ index, onIndex, onSaveTeeth }: { index: number; onIndex: (i: number) => void; onSaveTeeth?: () => Promise<void> }) {
  return <DocumentViewer patient={{ name: "Rossi Mario", birthDate: "1958-03-14", allergies: "Penicillina" }} docs={DOCS} index={index} onIndex={onIndex} onClose={() => {}} onSaveTeeth={onSaveTeeth} />;
}

describe("DocumentViewer", () => {
  beforeEach(() => {
    pending.clear();
    openDocument.mockClear();
  });

  it("l'errore di un documento non resta sul successivo", async () => {
    const { rerender } = render(<Viewer index={0} onIndex={() => {}} />);
    await act(async () => pending.get("a")!.reject({ code: "NOT_FOUND", message: "Documento A illeggibile" }));
    expect(screen.getByRole("alert").textContent).toContain("Documento A illeggibile");

    rerender(<Viewer index={1} onIndex={() => {}} />);
    expect(screen.queryByText("Documento A illeggibile")).toBeNull();
    expect(screen.getByText(/Apertura del documento/)).toBeTruthy();

    await act(async () => pending.get("b")!.resolve(new ArrayBuffer(4)));
    expect(screen.getByRole("img", { name: "b.png" })).toBeTruthy();
  });

  it("passando al documento successivo non mostra l'immagine (revocata) del precedente", async () => {
    const user = userEvent.setup();
    let index = 0;
    const { rerender } = render(<Viewer index={0} onIndex={(i) => (index = i)} />);
    await act(async () => pending.get("a")!.resolve(new ArrayBuffer(4)));
    const first = screen.getByRole("img", { name: "a.png" }).getAttribute("src");

    await user.keyboard("{ArrowRight}");
    expect(index).toBe(1);
    rerender(<Viewer index={1} onIndex={(i) => (index = i)} />);
    expect(screen.queryByRole("img")).toBeNull();
    expect(screen.getByText(/Apertura del documento/)).toBeTruthy();

    // ritorno ad "a" prima che "b" arrivi: attesa, non l'URL vecchio
    rerender(<Viewer index={0} onIndex={(i) => (index = i)} />);
    expect(screen.queryByRole("img")).toBeNull();
    await act(async () => pending.get("a")!.resolve(new ArrayBuffer(4)));
    expect(screen.getByRole("img", { name: "a.png" }).getAttribute("src")).not.toBe(first);
  });

  it("con i denti scritti e non salvati, la freccia chiede prima di cambiare documento", async () => {
    const user = userEvent.setup();
    const onIndex = vi.fn();
    const confirm = vi.spyOn(window, "confirm").mockReturnValue(false);
    render(<Viewer index={0} onIndex={onIndex} onSaveTeeth={async () => {}} />);
    await user.click(screen.getByRole("button", { name: "Denti del documento" }));
    await user.type(screen.getByLabelText(/Denti a cui si riferisce/), "36");
    screen.getByRole("button", { name: "Chiudi" }).focus();
    await user.keyboard("{ArrowRight}");
    expect(confirm).toHaveBeenCalledTimes(1);
    expect(onIndex).not.toHaveBeenCalled(); // "no": si resta, con i denti scritti
    expect(screen.getByLabelText<HTMLInputElement>(/Denti a cui si riferisce/).value).toBe("36");
    confirm.mockReturnValue(true);
    await user.click(screen.getByRole("button", { name: "Documento successivo" }));
    expect(onIndex).toHaveBeenCalledWith(1);
    confirm.mockRestore();
  });

  it("con l'immagine ingrandita le frecce la spostano invece di cambiare documento", async () => {
    const user = userEvent.setup();
    const onIndex = vi.fn();
    render(<Viewer index={1} onIndex={onIndex} />);
    await act(async () => pending.get("b")!.resolve(new ArrayBuffer(4)));
    const img = screen.getByRole("img", { name: "b.png" });
    await user.keyboard("{ArrowRight}");
    expect(onIndex).toHaveBeenLastCalledWith(2); // a misura della finestra: cambia documento
    onIndex.mockClear();
    await user.keyboard("+");
    await user.keyboard("{ArrowRight}{ArrowDown}");
    expect(onIndex).not.toHaveBeenCalled();
    expect(img.style.transform).toBe("translate(-60px, -60px)");
    await user.keyboard("{Shift>}{ArrowLeft}{/Shift}");
    expect(img.style.transform).toBe("translate(180px, -60px)");
    await user.keyboard("0"); // di nuovo a misura: le frecce cambiano documento
    await user.keyboard("{ArrowLeft}");
    expect(onIndex).toHaveBeenLastCalledWith(0);
  });

  it("file senza anteprima: propone di scaricarlo; senza download (cestino) lo ZIP", async () => {
    const user = userEvent.setup();
    const zip = { ...doc("z"), originalFilename: "impronta.stl", mimeType: "model/stl" };
    const onDownload = vi.fn(async () => "Salvato.");
    const who = { name: "Rossi Mario", birthDate: "1958-03-14", allergies: "" };
    const { rerender } = render(<DocumentViewer patient={who} docs={[zip]} index={0} onIndex={() => {}} onClose={() => {}} onDownload={onDownload} />);
    expect(screen.getByText(/Anteprima non disponibile/).textContent).not.toMatch(/ZIP/);
    await user.click(screen.getByRole("button", { name: "Scarica per aprirlo con un altro programma" }));
    expect(onDownload).toHaveBeenCalledWith(zip);
    rerender(<DocumentViewer patient={who} docs={[zip]} index={0} onIndex={() => {}} onClose={() => {}} />);
    expect(screen.getByText(/Anteprima non disponibile/).textContent).toMatch(/Esporta in ZIP/);
  });

  it("ruotare salva l'orientamento, una volta sola con più clic di fila", async () => {
    const user = userEvent.setup();
    let release = () => {};
    const onRotate = vi.fn(() => new Promise<void>((r) => (release = r)));
    render(<DocumentViewer patient={{ name: "Rossi Mario", birthDate: "1958-03-14", allergies: "" }} docs={[{ ...doc("a"), rotation: 270 }]} index={0} onIndex={() => {}} onClose={() => {}} onRotate={onRotate} />);
    await act(async () => pending.get("a")!.resolve(new ArrayBuffer(4)));
    const style = () => screen.getByRole("img", { name: "a.png" }).style.transform;
    expect(style()).toContain("rotate(270deg)");
    const right = screen.getByRole("button", { name: "Ruota a destra" });
    await user.click(right);
    expect(style()).not.toContain("rotate");
    await user.click(right);
    await user.click(right);
    await act(async () => release());
    await act(async () => release());
    expect(onRotate.mock.calls.map((c) => (c as unknown[])[1])).toEqual([0, 180]);
    await user.click(screen.getByRole("button", { name: "Ruota a sinistra" }));
    expect(style()).toContain("rotate(90deg)");
  });

  it("un orientamento non salvato si dice", async () => {
    const user = userEvent.setup();
    render(<DocumentViewer patient={{ name: "Rossi Mario", birthDate: "1958-03-14", allergies: "" }} docs={DOCS} index={0} onIndex={() => {}} onClose={() => {}} onRotate={async () => { throw { code: "IO_ERROR", message: "Disco pieno." }; }} />);
    await act(async () => pending.get("a")!.resolve(new ArrayBuffer(4)));
    await user.click(screen.getByRole("button", { name: "Ruota a destra" }));
    expect(await screen.findByText("Orientamento non salvato: Disco pieno.")).toBeTruthy();
  });

  it("stampa un PDF solo dopo averlo scritto nel registro", async () => {
    const user = userEvent.setup();
    const pdf = { ...doc("a"), originalFilename: "referto.pdf", mimeType: "application/pdf" };
    let allowed = false;
    const onBeforePrint = vi.fn(async () => {
      if (!allowed) throw { code: "IO_ERROR", message: "Registro non scritto." };
    });
    render(<DocumentViewer patient={{ name: "Rossi Mario", birthDate: "1958-03-14", allergies: "" }} docs={[pdf]} index={0} onIndex={() => {}} onClose={() => {}} onBeforePrint={onBeforePrint} />);
    await act(async () => pending.get("a")!.resolve(new ArrayBuffer(4)));
    const print = vi.fn();
    (screen.getByTitle("referto.pdf") as HTMLIFrameElement).contentWindow!.print = print;
    await user.click(screen.getByRole("button", { name: "Stampa" }));
    expect(await screen.findByText("Registro non scritto.")).toBeTruthy();
    expect(print).not.toHaveBeenCalled();
    allowed = true;
    await user.click(screen.getByRole("button", { name: "Stampa" }));
    expect(print).toHaveBeenCalledTimes(1);
  });

  it("nel cestino non si stampa", async () => {
    render(<Viewer index={0} onIndex={() => {}} />);
    await act(async () => pending.get("a")!.resolve(new ArrayBuffer(4)));
    expect(screen.queryByRole("button", { name: "Stampa" })).toBeNull();
  });
});
