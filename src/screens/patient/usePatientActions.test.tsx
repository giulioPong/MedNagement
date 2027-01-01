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
  teeth: [], rotation: 0,
});

const api = {
  getPatient: vi.fn(async () => ({ id: "p1", firstName: "Mario", lastName: "Rossi", inTrash: false }) as unknown as Patient),
  listDocuments: vi.fn(async () => [doc("a"), doc("b")]),
  deleteDocument: vi.fn(slow),
  updateDocumentCategory: vi.fn(slow),
  deletePatient: vi.fn(slow),
  uploadDocuments: vi.fn(),
  setPrivacy: vi.fn(),
  restorePatient: vi.fn(async () => {}),
};
vi.mock("../../api/dialogs", async (original) => ({ ...(await original<object>()), pickFiles: async () => ["C:\\1.pdf", "C:\\2.pdf"] }));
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

describe("modulo firmato", () => {
  const failure = { name: "2.pdf", code: "IO", message: "File non leggibile." };
  const signed = { signedOn: "2026-12-20", documentId: "m1" };
  beforeEach(() => {
    api.uploadDocuments.mockReset().mockResolvedValue({ uploaded: [doc("m1")], failed: [] });
    api.setPrivacy.mockReset().mockResolvedValue(signed);
    api.listDocuments.mockClear();
  });
  const upload = async (kind: "consent" | "privacy") => {
    const h = await setup();
    api.listDocuments.mockClear();
    await act(() => h.result.current.uploadSigned(kind));
    return h.result;
  };

  it.each(["consent", "privacy"] as const)("%s: dice quali file non sono stati caricati", async (kind) => {
    api.uploadDocuments.mockResolvedValue({ uploaded: [doc("m1")], failed: [failure] });
    const result = await upload(kind);
    expect(result.current.feedback).toMatchObject({ tone: "warning", items: ["2.pdf: File non leggibile."] });
    expect(result.current.feedback!.text).toMatch(/caricat.*1 non è stato aggiunto:$/);
  });

  it("tutto caricato: nessun avviso", async () => {
    const result = await upload("privacy");
    expect(result.current.feedback).toMatchObject({ tone: "info", items: [] });
    expect(result.current.patient!.privacy).toEqual(signed);
  });

  it("registrazione non riuscita: l'elenco si aggiorna, e si riprova senza ricaricare il modulo", async () => {
    api.setPrivacy.mockRejectedValueOnce({ code: "DATABASE", message: "Archivio occupato." });
    const result = await upload("privacy");
    expect(api.listDocuments).toHaveBeenCalledTimes(1);
    expect(result.current.feedback).toMatchObject({ tone: "warning" });
    expect(result.current.feedback!.text).toMatch(/^Modulo caricato.*non risulta ancora firmata: Archivio occupato\.$/);
    await act(async () => result.current.feedback!.action!.run());
    await waitFor(() => expect(result.current.feedback!.tone).toBe("info"));
    expect(result.current.patient!.privacy).toEqual(signed);
    expect(api.setPrivacy).toHaveBeenLastCalledWith("p1", expect.any(String), "m1");
    expect(api.uploadDocuments).toHaveBeenCalledTimes(1);
  });

  it("elenco non aggiornato: il modulo risulta comunque caricato", async () => {
    const h = await setup();
    api.listDocuments.mockRejectedValueOnce({ code: "DATABASE", message: "Archivio occupato." });
    await act(() => h.result.current.uploadSigned("consent"));
    expect(h.result.current.feedback).toMatchObject({ tone: "warning", items: ["Elenco dei documenti non aggiornato: Archivio occupato."] });
    expect(h.result.current.feedback!.text).toMatch(/^Consenso firmato caricato/);
  });
});

describe("usePatientActions: aggiornamento non riuscito", () => {
  it("al primo caricamento è un errore; dopo la scheda resta e si può riprovare", async () => {
    api.getPatient.mockRejectedValueOnce({ code: "IO", message: "Disco occupato." });
    const h = renderHook(() => usePatientActions("p1", { studio: "", onDeleted: () => {} }));
    await waitFor(() => expect(h.result.current.loadError).toBe("Disco occupato."));
    act(() => h.result.current.retryLoad());
    await waitFor(() => expect(h.result.current.patient).not.toBeNull());

    api.listDocuments.mockRejectedValueOnce({ code: "IO", message: "Disco occupato." });
    await act(() => h.result.current.restorePatient().then(() => {}));
    expect(h.result.current.loadError).toBeNull();
    expect(h.result.current.patient).not.toBeNull();
    expect(h.result.current.docs).toHaveLength(2);
    const fb = h.result.current.feedback!;
    expect(fb.tone).toBe("warning");
    expect(fb.text).toMatch(/La scheda non si è aggiornata \(Disco occupato\.\)/);
    api.listDocuments.mockResolvedValueOnce([doc("a"), doc("b"), doc("c")]);
    act(() => fb.action!.run());
    await waitFor(() => expect(h.result.current.docs).toHaveLength(3));
  });
});
