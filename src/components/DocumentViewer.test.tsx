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
  teeth: [],
});
const DOCS = [doc("a"), doc("b"), doc("c")];

function Viewer({ index, onIndex }: { index: number; onIndex: (i: number) => void }) {
  return <DocumentViewer patient={{ name: "Rossi Mario", birthDate: "1958-03-14", allergies: "Penicillina" }} docs={DOCS} index={index} onIndex={onIndex} onClose={() => {}} />;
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
});
