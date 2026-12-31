// Ripristino da una copia: sostituisce l'archivio di questo computer, quindi prima si controlla
// la copia con la sua password e solo dopo, con un avviso esplicito, la si mette al suo posto.
// Con l'API simulata (`api/mock.ts`); la finestra di Windows per scegliere la copia è finta.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { api } from "../api/commands";
import { RestoreDialog, RestoreSummary } from "./RestoreDialog";

vi.mock("../api/dialogs", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../api/dialogs")>()),
  pickFolder: vi.fn(async () => "E:\\MedNagement-backup"),
}));

const PASSWORD = "prova prova 123"; // password dell'archivio simulato (e delle sue copie)

function renderDialog() {
  const onRestored = vi.fn(async () => {});
  const onClose = vi.fn();
  render(<RestoreDialog hasArchive onRestored={onRestored} onClose={onClose} />);
  const dialog = screen.getByRole("dialog", { name: "Ripristina da una copia" });
  return { user: userEvent.setup(), dialog, onRestored, onClose };
}

describe("RestoreDialog", () => {
  it("prima controlla la copia, poi avvisa che l'archivio verrà sostituito, poi ripristina", async () => {
    const restore = vi.spyOn(api, "restoreBackup");
    const { user, dialog, onRestored } = renderDialog();
    const submit = () => within(dialog).getByRole("button", { name: /Controlla la copia|Sostituisci l'archivio con la copia/ });

    // servono la copia e la password
    expect((submit() as HTMLButtonElement).disabled).toBe(true);
    await user.click(within(dialog).getByRole("button", { name: "Scegli la cartella…" }));
    expect(within(dialog).getByText("E:\\MedNagement-backup")).toBeTruthy();
    const password = within(dialog).getByLabelText("Password dell'archivio copiato");

    // password sbagliata: errore, nulla sostituito
    await user.type(password, "sbagliata");
    await user.click(submit());
    expect((await within(dialog).findByRole("alert", {}, { timeout: 3000 })).textContent).toMatch(/Password errata per questa copia/);
    expect(restore).not.toHaveBeenCalled();

    // password giusta: solo il controllo, con il resoconto e l'avviso; il pulsante diventa "pericoloso"
    await user.clear(password);
    await user.type(password, PASSWORD);
    await user.click(submit());
    expect(await within(dialog).findByText("La copia si apre correttamente.", {}, { timeout: 3000 })).toBeTruthy();
    expect(within(dialog).getByText(/L'archivio attuale di questo computer verrà sostituito dalla copia/)).toBeTruthy();
    expect(submit().textContent).toBe("Sostituisci l'archivio con la copia");
    expect(submit().className).toContain("danger");
    expect(restore).not.toHaveBeenCalled();

    // cambiare la password annulla il controllo: si deve ricontrollare prima di sostituire
    await user.type(password, "x");
    expect(submit().textContent).toBe("Controlla la copia");
    expect(within(dialog).queryByText(/verrà sostituito/)).toBeNull();
    await user.type(password, "{Backspace}");
    await user.click(submit());
    await within(dialog).findByText(/verrà sostituito/, {}, { timeout: 3000 });

    // senza la conferma non si sostituisce
    expect((submit() as HTMLButtonElement).disabled).toBe(true);
    await user.click(within(dialog).getByRole("checkbox", { name: /sostituisci l'archivio attuale/ }));

    // sostituzione: il vecchio archivio resta da parte, poi si apre quello ripristinato
    await user.click(submit());
    expect(await within(dialog).findByText(/Archivio ripristinato/, {}, { timeout: 3000 })).toBeTruthy();
    expect(restore).toHaveBeenCalledTimes(1);
    expect(restore).toHaveBeenCalledWith("E:\\MedNagement-backup", PASSWORD);
    expect(within(dialog).getByText(/archivio-sostituito-/)).toBeTruthy();
    await user.click(within(dialog).getByRole("button", { name: "Apri l'archivio ripristinato" }));
    await waitFor(() => expect(onRestored).toHaveBeenCalledWith(PASSWORD));
    // quattro aperture della copia simulata da 0,9 s l'una, più la digitazione: oltre i 5 s di serie
  }, 20_000);

  it("Annulla chiude senza toccare nulla", async () => {
    const restore = vi.spyOn(api, "restoreBackup");
    const { user, dialog, onClose } = renderDialog();
    await user.click(within(dialog).getByRole("button", { name: "Annulla" }));
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(restore).not.toHaveBeenCalled();
  });
});

it("una copia con documenti danneggiati non risulta a posto", () => {
  render(<RestoreSummary r={{ patients: 1, documents: 3, missingFiles: 0, corruptedFiles: 2, auditOk: true, setAside: null }} />);
  expect(screen.getByText("La copia si apre, ma non è integra.")).toBeTruthy();
  expect(screen.getByText(/2 documenti della copia sono danneggiati/)).toBeTruthy();
});
