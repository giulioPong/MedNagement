// Finestre simulate fuori da Tauri: con prompt rifiutato dal browser (per esempio un browser
// integrato che lancia "prompt() is not supported") si usa il valore proposto, senza errori.

import { afterEach, describe, expect, it, vi } from "vitest";
import { askDiscardChanges, pickFiles, pickFolder, pickSavePath, pickZipFile } from "./dialogs";

afterEach(() => {
  vi.restoreAllMocks();
});

describe("finestre simulate", () => {
  it("usano la risposta di prompt quando c'è", async () => {
    vi.spyOn(window, "prompt").mockReturnValue("D:\\scelto.zip");
    expect(await pickSavePath("log.zip", "zip", "log")).toBe("D:\\scelto.zip");
    vi.spyOn(window, "prompt").mockReturnValue(null);
    expect(await pickSavePath("log.zip", "zip", "log")).toBeNull();
  });

  it("senza prompt nel browser prendono il valore proposto", async () => {
    vi.spyOn(window, "prompt").mockImplementation(() => {
      throw new Error("prompt() is not supported.");
    });
    vi.spyOn(window, "confirm").mockImplementation(() => {
      throw new Error("confirm() is not supported.");
    });
    expect(await pickSavePath("log.zip", "zip", "log")).toBe("C:\\Users\\Studio\\Downloads\\log.zip");
    expect(await pickFiles()).toEqual(["C:\\Radiografie\\panoramica.jpg"]);
    expect(await pickZipFile("Scegli lo ZIP")).toBe("E:\\MedNagement-archivio.zip");
    expect(await pickFolder("Scegli la cartella")).toBe("C:\\Archivio vecchio");
    expect(await askDiscardChanges()).toBe(true);
  });
});
