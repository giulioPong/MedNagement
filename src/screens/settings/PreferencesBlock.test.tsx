import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, expect, it } from "vitest";
import { api } from "../../api/commands";
import { PreferencesBlock } from "./SecurityBlocks";

beforeAll(async () => {
  await api.unlock("prova prova 123"); // password dell'archivio simulato
});

it("cambiare lo sfondo non rimette nome dello studio e orario di quando si è aperta la pagina", async () => {
  const user = userEvent.setup();
  render(<PreferencesBlock />);
  const dark = await screen.findByLabelText("Scuro");
  const openingHours = { open: 480, close: 780, breakStart: null, breakEnd: null };
  await api.setPreferences({ ...(await api.getPreferences()), studioName: "Studio Nuovo", openingHours }); // da altri riquadri
  await user.click(dark);
  await waitFor(() => expect(screen.getByText(/^Salvato: Sfondo scuro/)).toBeTruthy());
  expect(await api.getPreferences()).toMatchObject({ theme: "dark", studioName: "Studio Nuovo", openingHours });
});
