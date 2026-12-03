// Eliminazione definitiva dal cestino: l'unica azione che distrugge documenti clinici.
// Con l'API simulata (`api/mock.ts`): nel cestino ci sono le schede di De Luca e di Gallo.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, describe, expect, it } from "vitest";
import { api } from "../api/commands";
import { TrashScreen } from "./TrashScreen";

const PASSWORD = "prova prova 123"; // password dell'archivio simulato

beforeAll(async () => {
  await api.unlock(PASSWORD);
});

describe("TrashScreen: eliminazione definitiva", () => {
  it("chiede conferma e password; con la password sbagliata non elimina nulla", async () => {
    const user = userEvent.setup();
    render(<TrashScreen onOpenPatient={() => {}} />);
    await user.click(await screen.findByRole("button", { name: "Elimina definitivamente la scheda di Gallo Paolo" }));

    const dialog = screen.getByRole("dialog", { name: "Eliminare definitivamente la scheda?" });
    const confirm = within(dialog).getByRole("button", { name: "Elimina definitivamente" });
    const password = within(dialog).getByLabelText("Password dell'archivio");

    // serve sia la casella sia la password
    expect((confirm as HTMLButtonElement).disabled).toBe(true);
    await user.type(password, "sbagliata");
    expect((confirm as HTMLButtonElement).disabled).toBe(true);
    await user.click(within(dialog).getByLabelText("Ho capito che l'eliminazione è definitiva"));
    expect((confirm as HTMLButtonElement).disabled).toBe(false);

    await user.click(confirm);
    expect((await within(dialog).findByRole("alert")).textContent).toBe("La password non è corretta.");
    expect(password.getAttribute("aria-invalid")).toBe("true");
    expect((password as HTMLInputElement).value).toBe(""); // il campo si svuota
    expect((await api.listTrash()).patients.map((p) => p.id)).toContain("p8");

    // password giusta: la scheda (e il suo documento) sparisce dal cestino
    await user.type(password, PASSWORD);
    await user.click(confirm);
    expect(await screen.findByText("Eliminati definitivamente: 1 scheda e 1 documento.")).toBeTruthy();
    expect(screen.queryByRole("dialog")).toBeNull();
    await waitFor(() => expect(screen.queryByText("Gallo Paolo")).toBeNull());
    expect(screen.getByText("De Luca Maria Grazia")).toBeTruthy();
    expect((await api.listTrash()).patients.map((p) => p.id)).toEqual(["p9"]);
  });

  it("Annulla chiude senza eliminare", async () => {
    const user = userEvent.setup();
    render(<TrashScreen onOpenPatient={() => {}} />);
    await user.click(await screen.findByRole("button", { name: "Elimina definitivamente la scheda di De Luca Maria Grazia" }));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Annulla" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect((await api.listTrash()).patients.map((p) => p.id)).toEqual(["p9"]);
  });
});
