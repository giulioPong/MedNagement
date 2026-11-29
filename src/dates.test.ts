import { describe, expect, it } from "vitest";
import { autoSlash, isoToItalian, parseItalianDate, todayIso } from "./dates";

const now = new Date(2026, 10, 28); // 28 novembre 2026
const iso = (text: string, allowFuture = false) => {
  const r = parseItalianDate(text, { now, allowFuture });
  return r.ok ? r.iso : null;
};

describe("parseItalianDate", () => {
  it("accetta i separatori usati negli studi e le cifre di fila", () => {
    expect(iso("12/05/1980")).toBe("1980-05-12");
    expect(iso("12-05-1980")).toBe("1980-05-12");
    expect(iso("12.05.1980")).toBe("1980-05-12");
    expect(iso("12051980")).toBe("1980-05-12");
    expect(iso("1/5/1980")).toBe("1980-05-01");
    expect(iso("  29/02/2000 ")).toBe("2000-02-29");
  });

  it("controlla il calendario vero", () => {
    for (const bad of ["29/02/1981", "31/02/1980", "31/04/1980", "00/05/1980", "12/13/1980", "29/02/1900"]) {
      expect(iso(bad), bad).toBeNull();
    }
  });

  it("rifiuta formati ambigui o incompleti", () => {
    for (const bad of ["12/05/80", "1980-05-12", "", "12/05", "oggi", "1205198"]) {
      expect(iso(bad), bad).toBeNull();
    }
  });

  it("non accetta il futuro né anni troppo vecchi, con messaggi chiari", () => {
    expect(iso("28/11/2026")).toBe("2026-11-28");
    const future = parseItalianDate("29/11/2026", { now });
    expect(future).toEqual({ ok: false, error: "La data non può essere nel futuro." });
    expect(iso("01/01/2030", true)).toBe("2030-01-01");
    const old = parseItalianDate("01/01/1899", { now });
    expect(old.ok).toBe(false);
  });
});

describe("conversioni", () => {
  it("ISO ↔ italiano", () => {
    expect(isoToItalian("1980-05-12")).toBe("12/05/1980");
    expect(isoToItalian("2026-11-28T10:00:00Z")).toBe("28/11/2026");
    expect(isoToItalian("")).toBe("");
    expect(isoToItalian(null)).toBe("");
    expect(todayIso(now)).toBe("2026-11-28");
  });
});

describe("autoSlash", () => {
  it("aggiunge la barra solo scrivendo, mai cancellando", () => {
    expect(autoSlash("1", "12")).toBe("12/");
    expect(autoSlash("12/0", "12/05")).toBe("12/05/");
    expect(autoSlash("12/05/198", "12/05/1980")).toBe("12/05/1980");
    expect(autoSlash("12/", "12")).toBe("12");
    expect(autoSlash("12/05/", "12/05")).toBe("12/05");
    expect(autoSlash("", "1")).toBe("1");
  });
});
