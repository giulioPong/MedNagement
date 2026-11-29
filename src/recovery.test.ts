import { describe, expect, it } from "vitest";
import { formatRecoveryInput, recoveryInputLength } from "./recovery";

describe("formatRecoveryInput", () => {
  it("raggruppa a 4 con il trattino, in maiuscolo", () => {
    expect(formatRecoveryInput("abcd")).toBe("ABCD");
    expect(formatRecoveryInput("abcde")).toBe("ABCD-E");
    expect(formatRecoveryInput("ab cd-ef gh")).toBe("ABCD-EFGH");
    expect(formatRecoveryInput("7K3Q-9XMT-0P2A-H6WN-4RZB-8CJD-1FVE-5GSY")).toBe("7K3Q-9XMT-0P2A-H6WN-4RZB-8CJD-1FVE-5GSY");
  });
  it("si ferma a 32 caratteri e ignora simboli", () => {
    const long = "A".repeat(40);
    expect(recoveryInputLength(formatRecoveryInput(long))).toBe(32);
    expect(formatRecoveryInput("12_34.56/78")).toBe("1234-5678");
    expect(formatRecoveryInput("")).toBe("");
  });
  it("conta i caratteri scritti", () => {
    expect(recoveryInputLength("ABCD-EF")).toBe(6);
  });
});
