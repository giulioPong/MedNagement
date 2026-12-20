// "Segnala un problema": prepara l'email all'assistenza con descrizione, dati tecnici e log.
// Con l'API simulata (`api/mock.ts`); finestra di salvataggio, appunti e programma di posta finti.

import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { api } from "../api/commands";
import { ErrorBoundary } from "./ErrorBoundary";
import { ReportProblemDialog } from "./ReportProblem";

vi.mock("../api/dialogs", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../api/dialogs")>()),
  pickSavePath: vi.fn(
    async (name: string) => `C:\\Users\\Studio\\Downloads\\${name}`,
  ),
}));

// user-event mette appunti finti in `navigator.clipboard`: si leggono con `readText`
const clipboardText = () => navigator.clipboard.readText();

afterEach(() => {
  vi.restoreAllMocks();
});

describe("ReportProblemDialog", () => {
  it("salva i log, copia il testo e apre l'email all'assistenza", async () => {
    vi.spyOn(api, "problemReport").mockImplementation(
      async (description, logs) => ({
        to: "assistenza@example.com",
        subject: "MedNagement: segnalazione di un problema",
        body: `${description} | ${logs ?? "senza log"}`,
      }),
    );
    const exportLogs = vi.spyOn(api, "exportLogs").mockResolvedValue(3);
    const open = vi
      .spyOn(api, "openProblemEmail")
      .mockResolvedValue({ complete: true });

    const user = userEvent.setup();
    render(<ReportProblemDialog onClose={() => {}} />);
    expect(await screen.findByText("assistenza@example.com")).toBeTruthy();
    await user.type(
      screen.getByLabelText("Cosa stavi facendo e cosa è successo"),
      "Non si apre la radiografia",
    );
    await user.click(screen.getByRole("button", { name: "Prepara l'email" }));

    await screen.findByText(/Si è aperta l'email nel programma di posta/);
    const zip = exportLogs.mock.calls[0][0];
    expect(zip).toMatch(
      /^C:\\Users\\Studio\\Downloads\\log-mednagement_\d{4}-\d{2}-\d{2}\.zip$/,
    );
    expect(open).toHaveBeenCalledWith("Non si apre la radiografia", zip);
    expect(await clipboardText()).toBe(`Non si apre la radiografia | ${zip}`);
    // dove trovare il file da allegare
    expect(screen.getByText(/^log-mednagement_/).tagName).toBe("STRONG");
    expect(screen.getByText("C:\\Users\\Studio\\Downloads")).toBeTruthy();
  });

  it("senza programma di posta lascia il testo negli appunti", async () => {
    const open = vi
      .spyOn(api, "openProblemEmail")
      .mockRejectedValue({
        code: "NOT_FOUND",
        message: "Nessun programma di posta.",
      });
    const exportLogs = vi.spyOn(api, "exportLogs");

    const user = userEvent.setup();
    render(<ReportProblemDialog onClose={() => {}} />);
    // senza log: nessuna finestra di salvataggio
    await user.click(screen.getByLabelText(/Salva i log dell'app/));
    await user.click(screen.getByRole("button", { name: "Prepara l'email" }));

    await screen.findByText(/non c'è un programma di posta/);
    expect(exportLogs).not.toHaveBeenCalled();
    expect(open).toHaveBeenCalledWith("", null);
    expect(await clipboardText()).toContain("(da scrivere)");
  });

  it("mostra il destinatario fisso; Copia il testo non apre la posta", async () => {
    const open = vi.spyOn(api, "openProblemEmail");
    const user = userEvent.setup();
    render(
      <ReportProblemDialog onClose={() => {}} initialText="Testo iniziale" />,
    );
    expect(await screen.findByText("giuliopongetti@gmail.com")).toBeTruthy();
    expect(
      (
        screen.getByLabelText(
          "Cosa stavi facendo e cosa è successo",
        ) as HTMLTextAreaElement
      ).value,
    ).toBe("Testo iniziale");

    await user.click(screen.getByRole("button", { name: "Copia il testo" }));
    await waitFor(async () =>
      expect(await clipboardText()).toContain("Testo iniziale"),
    );
    expect(await clipboardText()).toMatch(
      /^MedNagement .*segnalazione di un problema\n\nBuongiorno/,
    );
    expect(open).not.toHaveBeenCalled();
    expect(await screen.findByText(/Il testo è negli appunti/)).toBeTruthy();
  });

  it("dalla schermata d'errore, con il messaggio ripulito dai dati personali", async () => {
    vi.spyOn(console, "error").mockImplementation(() => {});
    vi.spyOn(api, "logFrontendError").mockResolvedValue();
    function Boom(): never {
      throw new Error("Scheda di RSSMRA80A01H501U non trovata");
    }
    const user = userEvent.setup();
    render(
      <ErrorBoundary>
        <Boom />
      </ErrorBoundary>,
    );
    await user.click(screen.getByRole("button", { name: "Segnala il problema…" }));
    const text = (screen.getByLabelText("Cosa stavi facendo e cosa è successo") as HTMLTextAreaElement).value;
    expect(text).toContain("Questa schermata non si è caricata");
    expect(text).not.toContain("RSSMRA80A01H501U");
  });

  it("il pulsante dice dove porta: la pagina iniziale", async () => {
    vi.spyOn(console, "error").mockImplementation(() => {});
    vi.spyOn(api, "logFrontendError").mockResolvedValue();
    function Boom(): never {
      throw new Error("x");
    }
    const onReset = vi.fn();
    const user = userEvent.setup();
    render(
      <ErrorBoundary onReset={onReset}>
        <Boom />
      </ErrorBoundary>,
    );
    expect(screen.queryByText(/ricerca/)).toBeNull();
    await user.click(screen.getByRole("button", { name: "Torna alla pagina iniziale" }));
    expect(onReset).toHaveBeenCalledOnce();
  });
});
