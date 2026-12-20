// Eliminazione definitiva dal cestino: l'unica azione che distrugge documenti clinici.
// Con l'API simulata (`api/mock.ts`): nel cestino ci sono le schede di De Luca e di Gallo.
// Lo stato del mock vive nel modulo: ogni test reimporta API e schermata da zero, così
// l'esito di un test non dipende da cosa ha eliminato (o non fatto in tempo) il precedente.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

const PASSWORD = "prova prova 123"; // password dell'archivio simulato

let api: typeof import("../api/commands").api;
let TrashScreen: typeof import("./TrashScreen").TrashScreen;

beforeEach(async () => {
  vi.resetModules();
  ({ api } = await import("../api/commands"));
  ({ TrashScreen } = await import("./TrashScreen"));
  await api.unlock(PASSWORD);
});

describe("TrashScreen: eliminazione definitiva", () => {
  it("chiede conferma e password; con la password sbagliata non elimina nulla", async () => {
    const user = userEvent.setup();
    render(<TrashScreen onOpenPatient={() => {}} />);
    await user.click(await screen.findByRole("button", { name: /^Elimina definitivamente la scheda di Gallo Paolo · 07\/07\/1949/ }));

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
    await waitFor(() => expect((password as HTMLInputElement).value).toBe("")); // il campo si svuota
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
    await user.click(await screen.findByRole("button", { name: /^Elimina definitivamente la scheda di De Luca Maria Grazia · 02\/11\/1972/ }));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Annulla" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect((await api.listTrash()).patients.map((p) => p.id).sort()).toEqual(["p8", "p9"]);
  });
});

describe("TrashScreen: ripristino con codice fiscale già usato", () => {
  // De Luca Maria Grazia è nel cestino (p9) con lo stesso codice fiscale della scheda attiva p2
  it("indica la scheda attiva che lo usa e permette di ripristinare senza", async () => {
    const user = userEvent.setup();
    const onOpenPatient = vi.fn();
    render(<TrashScreen onOpenPatient={onOpenPatient} />);
    const row = (await screen.findByText("De Luca Maria Grazia")).closest("li") as HTMLElement;
    await user.click(within(row).getByRole("button", { name: "Ripristina" }));

    const conflict = (await screen.findByText(/ora è nella scheda attiva di/)).closest(".conflict") as HTMLElement;
    expect(conflict.getAttribute("role")).toBe("alert");
    expect(within(conflict).getByText("De Luca Maria Grazia")).toBeTruthy(); // il nome dell'altra scheda
    expect((await api.listTrash()).patients.map((p) => p.id)).toContain("p9"); // nulla ripristinato

    await user.click(within(conflict).getByRole("button", { name: "Apri la scheda attiva" }));
    expect(onOpenPatient).toHaveBeenCalledWith("p2");

    await user.click(within(conflict).getByRole("button", { name: "Ripristina senza codice fiscale" }));
    expect(await screen.findByText(/ripristinata.*, senza codice fiscale\./)).toBeTruthy();
    expect(screen.queryByText(/ora è nella scheda attiva di/)).toBeNull();
    expect((await api.listTrash()).patients.map((p) => p.id)).toEqual(["p8"]);
    expect((await api.getPatient("p9")).fiscalCode).toBeNull();
    expect((await api.getPatient("p2")).fiscalCode).toBe("DLCMGR72S42F839K"); // l'altra scheda non si tocca
  });

  it("Annulla chiude l'avviso senza ripristinare", async () => {
    const user = userEvent.setup();
    render(<TrashScreen onOpenPatient={() => {}} />);
    const row = (await screen.findByText("De Luca Maria Grazia")).closest("li") as HTMLElement;
    await user.click(within(row).getByRole("button", { name: "Ripristina" }));
    const conflict = (await screen.findByText(/ora è nella scheda attiva di/)).closest(".conflict") as HTMLElement;
    await user.click(within(conflict).getByRole("button", { name: "Annulla" }));
    expect(screen.queryByText(/ora è nella scheda attiva di/)).toBeNull();
    expect((await api.listTrash()).patients.map((p) => p.id).sort()).toEqual(["p8", "p9"]);
  });
});

describe("TrashScreen: cestino non caricato", () => {
  it("lo dice con Riprova, e riprovando compare", async () => {
    vi.spyOn(api, "listTrash").mockRejectedValueOnce({ code: "IO", message: "Disco occupato." });
    const user = userEvent.setup();
    render(<TrashScreen onOpenPatient={() => {}} />);
    expect((await screen.findByRole("alert")).textContent).toMatch(/Disco occupato\./);
    await user.click(screen.getByRole("button", { name: "Riprova" }));
    expect(await screen.findByText(/De Luca/)).toBeTruthy();
    expect(screen.queryByRole("alert")).toBeNull();
  });
});
