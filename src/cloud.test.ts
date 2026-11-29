import { describe, expect, it } from "vitest";
import { cloudProvider } from "./cloud";

describe("cloudProvider", () => {
  it("riconosce le cartelle sincronizzate", () => {
    expect(cloudProvider("C:\\Users\\Studio\\OneDrive\\Desktop\\Rossi.zip")).toBe("OneDrive");
    expect(cloudProvider("C:\\Users\\Studio\\OneDrive - Studio Dentistico\\Documenti\\a.csv")).toBe("OneDrive");
    expect(cloudProvider("C:\\Users\\Studio\\Dropbox\\a.zip")).toBe("Dropbox");
    expect(cloudProvider("C:\\Users\\Studio\\Dropbox (Personale)\\a.zip")).toBe("Dropbox");
    expect(cloudProvider("G:\\Il mio Drive\\a.zip")).toBe("Google Drive");
    expect(cloudProvider("G:/My Drive/export/a.zip")).toBe("Google Drive");
    expect(cloudProvider("C:\\Users\\Studio\\iCloudDrive\\a.zip")).toBe("iCloud");
  });
  it("lascia stare le cartelle locali", () => {
    expect(cloudProvider("C:\\Users\\Studio\\Downloads\\Rossi_Mario.zip")).toBeNull();
    expect(cloudProvider("D:\\Esportazioni\\OneDrive backup vecchio\\a.zip")).toBeNull();
    expect(cloudProvider("C:\\Users\\Studio\\Documents\\dropboxing.zip")).toBeNull();
    expect(cloudProvider("E:\\")).toBeNull();
  });
});
