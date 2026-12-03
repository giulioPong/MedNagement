// Doppio invio: la stessa azione sullo stesso documento parte una volta sola, azioni su
// documenti diversi (o azioni diverse) restano indipendenti.

import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { DocumentInfo, Patient } from "../../api/types";

const gate: { release: () => void } = { release: () => {} };
const slow = () => new Promise<void>((r) => (gate.release = r));

const doc = (id: string): DocumentInfo => ({
  id,
  patientId: "p1",
  originalFilename: `${id}.png`,
  mimeType: "image/png",
  categoryTag: "Panoramica",
  sizeBytes: 1,
  createdAt: "2026-01-01T10:00:00Z",
  deletedAt: null,
  teeth: [],
});

const api = {
  getPatient: vi.fn(async () => ({ id: "p1", firstName: "Mario", lastName: "Rossi", inTrash: false }) as unknown as Patient),
  listDocuments: vi.fn(async () => [doc("a"), doc("b")]),
  deleteDocument: vi.fn(slow),
  updateDocumentCategory: vi.fn(slow),
  deletePatient: vi.fn(slow),
};
vi.mock("../../api/commands", () => ({ api }));

const { pendingKey, usePatientActions } = await import("./usePatientActions");

async function setup() {
  const onDeleted = vi.fn();
  const h = renderHook(() => usePatientActions("p1", { studio: "", onDeleted }));
  await waitFor(() => expect(h.result.current.docs).toHaveLength(2));
  return { ...h, onDeleted };
}

describe("usePatientActions: doppio invio", () => {
  beforeEach(() => {
    for (const f of [api.deleteDocument, api.updateDocumentCategory, api.deletePatient]) f.mockClear();
  });

  it("due clic su 'Sposta nel cestino' dello stesso documento: un solo comando", async () => {
    const { result } = await setup();
    const [a] = result.current.docs;
    let first!: Promise<unknown>;
    act(() => {
      first = result.current.trashDocument(a);
      void result.current.trashDocument(a);
    });
    expect(api.deleteDocument).toHaveBeenCalledTimes(1);
    expect(result.current.isPending(pendingKey.trash("a"))).toBe(true);

    await act(async () => {
      gate.release();
      await first;
    });
    expect(result.current.isPending(pendingKey.trash("a"))).toBe(false);
    expect(result.current.docs.map((d) => d.id)).toEqual(["b"]);
  });

  it("documenti diversi e azioni diverse non si bloccano a vicenda", async () => {
    const { result } = await setup();
    const [a, b] = result.current.docs;
    act(() => {
      void result.current.trashDocument(a);
      void result.current.trashDocument(b);
      void result.current.changeCategory(a, "Endorale");
      void result.current.changeCategory(a, "Endorale");
    });
    expect(api.deleteDocument).toHaveBeenCalledTimes(2);
    expect(api.updateDocumentCategory).toHaveBeenCalledTimes(1);
    expect(result.current.isPending(pendingKey.category("a"))).toBe(true);
    expect(result.current.isPending(pendingKey.category("b"))).toBe(false);
  });

  it("la scheda va nel cestino una volta sola", async () => {
    const { result, onDeleted } = await setup();
    let first!: Promise<boolean>;
    let second!: Promise<boolean>;
    act(() => {
      first = result.current.deletePatient();
      second = result.current.deletePatient();
    });
    expect(api.deletePatient).toHaveBeenCalledTimes(1);
    await act(async () => {
      gate.release();
      expect(await first).toBe(true);
      expect(await second).toBe(false);
    });
    expect(onDeleted).toHaveBeenCalledTimes(1);
  });
});
