import { describe, expect, it } from "vitest";
import { checkChar, computeFiscalCode, loadComuni, missingForFiscalCode, nameCode, searchComuni, surnameCode } from "./fiscalCode";

describe("codice fiscale", () => {
  it("cognome e nome secondo le regole", () => {
    expect(surnameCode("Rossi")).toBe("RSS");
    expect(surnameCode("Fo")).toBe("FOX");
    expect(surnameCode("De Luca")).toBe("DLC");
    expect(surnameCode("D'Àmico")).toBe("DMC");
    expect(nameCode("Mario")).toBe("MRA");
    expect(nameCode("Gianfranco")).toBe("GFR"); // 4+ consonanti: 1ª, 3ª e 4ª
    expect(nameCode("Maria Grazia")).toBe("MGR");
    expect(nameCode("Ugo")).toBe("GUO");
  });

  it("esempio ufficiale: Matteo Moretti, Milano, 9 aprile 1925", () => {
    expect(computeFiscalCode({ lastName: "Moretti", firstName: "Matteo", birthDate: "1925-04-09", sex: "M", placeCode: "F205" })).toBe(
      "MRTMTT25D09F205Z",
    );
  });

  it("donne: giorno + 40", () => {
    const cf = computeFiscalCode({ lastName: "Bianchi", firstName: "Anna", birthDate: "1975-01-02", sex: "F", placeCode: "h501" });
    expect(cf.slice(0, 15)).toBe("BNCNNA75A42H501");
    expect(cf[15]).toBe(checkChar(cf.slice(0, 15)));
  });

  it("dice cosa manca", () => {
    expect(missingForFiscalCode({ lastName: "Rossi", birthDate: "1980-05-12" })).toEqual(["nome", "sesso", "comune o stato di nascita"]);
    expect(missingForFiscalCode({ lastName: "Rossi", firstName: "Mario", birthDate: "1980-05-12", sex: "M", placeCode: "H501" })).toEqual([]);
  });

  it("elenco dei comuni ISTAT", async () => {
    const list = await loadComuni();
    expect(list.length).toBeGreaterThan(7000);
    expect(list.find((c) => c.name === "Roma")).toEqual({ name: "Roma", province: "RM", code: "H501" });
    expect(searchComuni(list, "forli")[0]).toMatchObject({ name: "Forlì", province: "FC" });
    expect(searchComuni(list, "m")).toEqual([]);
  });
});
