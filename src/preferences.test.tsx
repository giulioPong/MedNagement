// Ogni riquadro salva solo le sue preferenze: una copia letta prima non annulla quelle degli altri.

import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, expect, it } from "vitest";
import { api } from "./api/commands";
import { applySavedPreferences, savePatientTab, updatePreferences } from "./preferences";
import { UpdatesBlock } from "./screens/settings/UpdatesBlock";

beforeAll(async () => {
  await api.unlock("prova prova 123");
  await applySavedPreferences();
});

it("la spunta degli aggiornamenti non annulla il tempo di blocco cambiato nel frattempo", async () => {
  const before = await api.getPreferences();
  render(<UpdatesBlock />);
  const box = await screen.findByRole("checkbox");
  await updatePreferences({ idleTimeoutMinutes: 5 });
  await userEvent.click(box);
  await waitFor(async () => expect((await api.getPreferences()).checkUpdatesOnStart).toBe(!before.checkUpdatesOnStart));
  expect((await api.getPreferences()).idleTimeoutMinutes).toBe(5);

  // e la tab del paziente non annulla la spunta
  await savePatientTab("diary");
  expect(await api.getPreferences()).toMatchObject({ patientTab: "diary", checkUpdatesOnStart: !before.checkUpdatesOnStart, idleTimeoutMinutes: 5 });
});

it("due salvataggi insieme restano tutti e due", async () => {
  await Promise.all([updatePreferences({ studioName: "Studio Nuovo" }), updatePreferences({ idleTimeoutMinutes: 10 })]);
  expect(await api.getPreferences()).toMatchObject({ studioName: "Studio Nuovo", idleTimeoutMinutes: 10 });
});
