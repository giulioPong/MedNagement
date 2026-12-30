// Informativa privacy: "Togli" chiede conferma, la data si scrive a mano. Con l'API simulata.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, expect, it, vi } from "vitest";
import { api } from "../api/commands";
import type { Patient } from "../api/types";
import { PrivacyPanel } from "./PrivacyPanel";

let patient: Patient;
beforeAll(async () => {
  await api.unlock("prova prova 123");
  const id = (await api.searchPatients("rossi mario"))[0].id;
  patient = await api.getPatient(id);
});

it("Togli chiede conferma, e Annulla non cambia nulla", async () => {
  const user = userEvent.setup();
  const p = { ...patient, privacy: { signedOn: "2026-03-02", documentId: null } };
  const set = vi.spyOn(api, "setPrivacy");
  const onChanged = vi.fn();
  render(<PrivacyPanel patient={p} docs={[]} readOnly={false} onChanged={onChanged} onPrint={() => {}} onUploadSigned={() => {}} onOpenDocument={() => {}} />);
  await user.click(screen.getByRole("button", { name: "Togli" }));
  const dialog = screen.getByRole("dialog", { name: "Togliere l'informativa firmata?" });
  expect(dialog.textContent).toMatch(/Rossi Mario · 14\/03\/1958.*registrata il 2 marzo 2026/);
  await user.click(within(dialog).getByRole("button", { name: "Annulla" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(set).not.toHaveBeenCalled();

  await user.click(screen.getByRole("button", { name: "Togli" }));
  await user.click(screen.getByRole("button", { name: "Togli l'informativa" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(set).toHaveBeenCalledWith(p.id, null, null);
  expect(onChanged).toHaveBeenCalledOnce();
});

it("la data si scrive a mano: il modulo resta aperto mentre è incompleta", async () => {
  const user = userEvent.setup();
  const p = { ...patient, privacy: { signedOn: null, documentId: null } };
  const set = vi.spyOn(api, "setPrivacy");
  set.mockClear();
  render(<PrivacyPanel patient={p} docs={[]} readOnly={false} onChanged={() => {}} onPrint={() => {}} onUploadSigned={() => {}} onOpenDocument={() => {}} />);
  await user.click(screen.getByRole("button", { name: "Registra solo la data" }));
  const field = screen.getByLabelText("Data della firma");
  await user.clear(field);
  await user.type(field, "0203");
  const save = screen.getByRole("button", { name: "Salva" }) as HTMLButtonElement;
  expect(save.disabled).toBe(true);
  await user.type(field, "2026");
  await user.click(save);
  await waitFor(() => expect(screen.queryByLabelText("Data della firma")).toBeNull());
  expect(set).toHaveBeenCalledWith(p.id, "2026-03-02", null);
});
