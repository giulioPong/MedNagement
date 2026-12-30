// Denti di un documento modificati dall'elenco: finché non si salvano contano come bozza.

import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import type { DocumentInfo } from "../../api/types";
import { hasUnsavedChanges } from "../../unsaved";
import { DocumentsTab } from "./DocumentsTab";

const doc = {
  id: "d1", patientId: "p1", originalFilename: "rx.jpg", mimeType: "image/jpeg", categoryTag: "Panoramica",
  sizeBytes: 1000, createdAt: "2026-01-10T09:00:00Z", teeth: [11],
} as DocumentInfo;

it("denti cambiati e non salvati: contano come modifiche da non perdere", async () => {
  const user = userEvent.setup();
  const saveDocumentTeeth = vi.fn(async () => true);
  const actions = {
    changeCategory: vi.fn(), downloadDocument: vi.fn(), trashDocument: vi.fn(), setFeedback: vi.fn(), isPending: () => false, saveDocumentTeeth,
  } as unknown as Parameters<typeof DocumentsTab>[0]["actions"];
  render(<DocumentsTab docs={[doc]} readOnly={false} filter="Tutti" onFilterChange={() => {}} onAdd={() => {}} onOpen={() => {}} actions={actions} />);
  await user.click(screen.getByRole("button", { name: /^Denti di rx\.jpg/ }));
  expect(hasUnsavedChanges()).toBe(false);
  await user.type(screen.getByRole("textbox"), ", 12");
  expect(hasUnsavedChanges()).toBe(true);
  await user.click(screen.getByRole("button", { name: "Salva" }));
  expect(saveDocumentTeeth).toHaveBeenCalledWith(doc, [11, 12]);
  expect(hasUnsavedChanges()).toBe(false);
});
