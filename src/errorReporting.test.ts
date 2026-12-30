import { beforeEach, describe as group, expect, it, vi } from "vitest";

const logFrontendError = vi.fn(() => Promise.resolve());
vi.mock("./api/commands", () => ({ api: { logFrontendError } }));

const { describe, NOT_LOGGED, reportError, resetErrorReportingForTests, scrub, scrubStack } = await import("./errorReporting");

group("scrub", () => {
  it("toglie codice fiscale, email, telefono, date e percorsi", () => {
    const s = scrub(
      "RSSMRA80E12H501U mario.rossi@example.it 333 123 4567 +39 06.1234.5678 nato il 12/05/1980 (1980-05-12) in C:\\Users\\Studio\\Rossi_Mario.zip e \\\\nas\\pazienti\\x",
    );
    for (const leak of ["RSSMRA", "mario.rossi", "123 4567", "1234", "1980", "Studio", "Rossi_Mario", "nas"]) {
      expect(s).not.toContain(leak);
    }
    expect(s).toContain("<cf>");
    expect(s).toContain("<email>");
    expect(s).toContain("<percorso>");
  });

  it("toglie il testo tra virgolette doppie ma lascia i nomi delle proprietà", () => {
    const s = scrub(`Unexpected token 'R', "{"nome":"Rossi Mario"}" is not valid JSON (reading 'lastName')`);
    expect(s).not.toContain("Rossi");
    expect(s).toContain("'lastName'");
  });

  it("tronca e toglie i caratteri di controllo", () => {
    expect(scrub("x".repeat(2000)).length).toBeLessThanOrEqual(501);
    expect(scrub("a\u0000b\u001bc")).toBe("a b c");
  });
});

group("scrubStack", () => {
  it("riduce i frame a funzione e nome del modulo", () => {
    const stack = [
      "TypeError: boom",
      "    at PatientScreen (http://localhost:1420/src/screens/PatientScreen.tsx?t=123:45:12)",
      "    at C:\\Users\\Studio\\AppData\\index-abc.js:1:2",
      "    at async Promise.all (index 0)",
    ].join("\n");
    expect(scrubStack(stack)).toBe("at PatientScreen (PatientScreen.tsx:45:12)\nat <anonima> (index-abc.js:1:2)");
  });
});

group("describe", () => {
  it("degli errori dei comandi tiene solo il codice", () => {
    const r = describe("promise", { code: "NOT_FOUND", message: "Scheda di Rossi Mario non trovata" });
    expect(r).toEqual({ kind: "promise/comando", message: "codice NOT_FOUND", stack: null });
  });

  it("di un Error tiene tipo, messaggio ripulito e stack", () => {
    const e = new TypeError('Valore "Rossi" non valido');
    const r = describe("window", e);
    expect(r.kind).toBe("window/TypeError");
    expect(r.message).not.toContain("Rossi");
  });

  it("il testo di un errore non scritto dal motore non si registra: può contenere un nome", () => {
    expect(describe("window", new Error("Scheda di Rossi Mario non trovata")).message).toBe(NOT_LOGGED);
    expect(describe("promise", "Rossi Mario").message).toBe(NOT_LOGGED);
    expect(describe("react", new Error("Minified React error #185; visit https://react.dev/errors/185?args[]=Rossi")).message).toBe(
      "Minified React error #185",
    );
  });

  it("di oggetti qualsiasi non serializza nulla", () => {
    expect(describe("promise", { paziente: "Rossi" })).toEqual({ kind: "promise/object", message: "", stack: null });
  });
});

group("reportError", () => {
  beforeEach(() => {
    logFrontendError.mockClear();
    resetErrorReportingForTests();
  });

  it("niente doppioni entro 5 secondi", () => {
    const [one, two] = [new TypeError("uno"), new TypeError("due")];
    reportError("window", one);
    reportError("window", one);
    reportError("window", two);
    expect(logFrontendError).toHaveBeenCalledTimes(2);
  });

  it("al più 10 errori per avvio", () => {
    for (let i = 0; i < 30; i++) reportError("window", new TypeError(`errore ${String.fromCharCode(97 + i)}`));
    expect(logFrontendError).toHaveBeenCalledTimes(10);
  });

  it("non lancia se l'invio fallisce", async () => {
    logFrontendError.mockImplementationOnce(() => Promise.reject(new Error("log non disponibile")));
    expect(() => reportError("window", new Error("x"))).not.toThrow();
    await Promise.resolve();
  });
});
