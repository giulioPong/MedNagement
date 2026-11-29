import { describe, expect, it } from "vitest";
import { ageFrom, formatAge, formatBytes, formatDate } from "./format";

describe("formatDate", () => {
  it("scrive le date per esteso in italiano", () => {
    expect(formatDate("1958-03-14")).toBe("14 marzo 1958");
    expect(formatDate("2026-11-28T21:05:07Z")).toBe("28 novembre 2026");
    expect(formatDate("non una data")).toBe("non una data");
  });
});

describe("età", () => {
  const today = new Date(2026, 10, 28);
  it("conta il compleanno non ancora passato", () => {
    expect(ageFrom("1958-03-14", today)).toBe(68);
    expect(ageFrom("1958-11-28", today)).toBe(68); // compleanno oggi
    expect(ageFrom("1958-11-29", today)).toBe(67); // domani
    expect(ageFrom("2025-12-01", today)).toBe(0);
  });
  it("singolare e plurale", () => {
    expect(formatAge(`${new Date().getFullYear() - 1}-01-01`)).toBe("1 anno");
  });
});

describe("formatBytes", () => {
  it("unità leggibili", () => {
    expect(formatBytes(512)).toBe("512 byte");
    expect(formatBytes(2048)).toBe("2 KB");
    expect(formatBytes(2_480_000)).toBe("2,4 MB");
    expect(formatBytes(50 * 1024 * 1024)).toBe("50 MB");
  });
});
