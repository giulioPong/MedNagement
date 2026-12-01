import { describe, expect, it } from "vitest";
import { DECIDUOUS, isTooth, parseTeeth, PERMANENT } from "./teeth";

describe("denti FDI", () => {
  it("numeri validi", () => {
    for (const n of [...PERMANENT.upper, ...PERMANENT.lower, ...DECIDUOUS.upper, ...DECIDUOUS.lower]) expect(isTooth(n)).toBe(true);
    for (const n of [0, 10, 19, 29, 49, 56, 66, 86, 91, 36.5]) expect(isTooth(n)).toBe(false);
    expect(PERMANENT.upper.length + PERMANENT.lower.length).toBe(32);
    expect(DECIDUOUS.upper.length + DECIDUOUS.lower.length).toBe(20);
  });

  it("testo scritto a mano", () => {
    expect(parseTeeth("37, 36 36;46")).toEqual({ ok: true, teeth: [36, 37, 46] });
    expect(parseTeeth("  ")).toEqual({ ok: true, teeth: [] });
    expect(parseTeeth("36, 19")).toMatchObject({ ok: false });
  });
});
