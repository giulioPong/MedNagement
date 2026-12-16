// La pagina del telefono (`src-tauri/src/phone/`) usa una copia di tweetnacl compilata
// dentro l'app: deve essere identica a quella del pacchetto npm (stessa versione, stessi
// avvisi di licenza), e cifrare come si aspetta Rust (`phone::tests::stessa_cifratura_di_tweetnacl`).

import { describe, expect, it } from "vitest";
import nacl from "tweetnacl";
import npmCopy from "tweetnacl/nacl-fast.min.js?raw";
import appCopy from "../src-tauri/src/phone/nacl-fast.min.js?raw";

const hex = (b: Uint8Array) => Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");

describe("tweetnacl per la pagina del telefono", () => {
  it("la copia nell'app è identica a quella del pacchetto", () => {
    expect(appCopy.length).toBeGreaterThan(30_000);
    expect(appCopy === npmCopy).toBe(true);
  });

  it("secretbox dà lo stesso risultato del test in Rust", () => {
    const key = Uint8Array.from({ length: 32 }, (_, i) => i);
    const nonce = Uint8Array.from({ length: 24 }, (_, i) => 100 + i);
    const plain = Uint8Array.from([0xff, 0xd8, 0xff, 0xe0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
    expect(hex(nacl.secretbox(plain, nonce, key))).toBe("6af564e115bf3f4dc426feec27b23953fd6166293bb4cdedb5fb249c3e8e");
  });
});
