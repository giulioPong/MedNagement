import { describe, expect, it } from "vitest";
import { passwordStrength } from "./passwordStrength";

describe("passwordStrength", () => {
  it("segnala come deboli quelle che si indovinano", () => {
    for (const p of [
      "a", "1234567890", "0987654321", "aaaaaaaaaa", "12/05/1980!", "3331234567", "qwertyuiop", "qwerty12345", "casacasacasa",
      "Password123", "P@ssw0rd2026!", "password password", "StudioDentistico1", "MedNagement2026", "benvenuto!!",
    ])
      expect(passwordStrength(p).label, p).toBe("Debole");
  });

  it("premia lunghezza e varietà", () => {
    expect(passwordStrength("").level).toBe(0);
    expect(passwordStrength("girasolenuvola").level).toBe(2);
    expect(passwordStrength("girasole nuvola").level).toBe(3);
    expect(passwordStrength("girasole nuvola treno").level).toBe(4);
    expect(passwordStrength("studio dentistico in riva al mare").level).toBe(4);
  });

  it("dice quali criteri mancano", () => {
    const failed = passwordStrength("1234").checks.filter((c) => !c.ok).map((c) => c.label);
    expect(failed).toContain("Almeno 10 caratteri");
    expect(failed).toContain("Niente sequenze o ripetizioni (12345, qwerty, aaaa)");
  });
});
