import { describe, expect, it } from "vitest";
import { guessCategory } from "./components/UploadDialog";

describe("categoria proposta dal nome del file", () => {
  it("parole ed estensioni tipiche", () => {
    expect(guessCategory("Panoramica 2024.jpg")).toBe("Panoramica");
    expect(guessCategory("OPT_rossi.dcm")).toBe("Panoramica");
    expect(guessCategory("Endorale 36.png")).toBe("Endorale");
    expect(guessCategory("arcata superiore.stl")).toBe("Scan 3D");
    expect(guessCategory("Consenso informato.pdf")).toBe("Consenso");
    expect(guessCategory("preventivo ortodonzia.pdf")).toBe("Preventivo");
    expect(guessCategory("certificato medico.pdf")).toBe("Certificato");
    expect(guessCategory("Referto CBCT.pdf")).toBe("Referto");
    expect(guessCategory("IMG_2034.HEIC")).toBe("Foto");
  });

  it("nel dubbio non propone nulla", () => {
    expect(guessCategory("scansione documenti.pdf")).toBeNull(); // carta scansionata, non una scansione 3D
    expect(guessCategory("documento.pdf")).toBeNull();
    expect(guessCategory("endodonzia.pdf")).toBeNull();
    expect(guessCategory("radiografie 2023")).toBeNull();
    expect(guessCategory("IM0001")).toBeNull();
  });
});
