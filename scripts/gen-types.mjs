// Tipi TypeScript delle DTO di Rust (ts-rs) in src/api/generated.
//
//   npm run gen:types     rigenera la cartella (i file di DTO tolte spariscono)
//   npm run check:types   genera in una cartella temporanea e fallisce se è diversa da quella
//                         nel repository: dto.rs cambiato senza rigenerare i tipi
//
// I tipi si scrivono con i test `export_bindings_*` che `#[ts(export)]` aggiunge a ogni DTO;
// la cartella di destinazione è `TS_RS_EXPORT_DIR` (di serie in src-tauri/.cargo/config.toml).

import { execFileSync } from "node:child_process";
import { mkdtempSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const root = resolve(import.meta.dirname, "..");
const target = join(root, "src", "api", "generated");
const check = process.argv.includes("--check");

function generate(dir) {
  rmSync(dir, { recursive: true, force: true });
  execFileSync("cargo", ["test", "--lib", "--quiet", "export_bindings"], {
    cwd: join(root, "src-tauri"),
    env: { ...process.env, TS_RS_EXPORT_DIR: dir },
    stdio: ["ignore", "ignore", "inherit"],
  });
}

/** Contenuto dei file .ts, a capo normalizzati (git su Windows può riscriverli in CRLF). */
function read(dir) {
  const files = new Map();
  for (const name of readdirSync(dir).sort()) {
    if (name.endsWith(".ts")) files.set(name, readFileSync(join(dir, name), "utf8").replace(/\r\n/g, "\n"));
  }
  return files;
}

if (!check) {
  generate(target);
  console.log(`Tipi rigenerati in ${target} (${read(target).size} file).`);
} else {
  const tmp = mkdtempSync(join(tmpdir(), "mednagement-types-"));
  try {
    generate(tmp);
    const want = read(tmp);
    const have = read(target);
    const diff = [
      ...[...want.keys()].filter((f) => !have.has(f)).map((f) => `mancante: ${f}`),
      ...[...have.keys()].filter((f) => !want.has(f)).map((f) => `di troppo: ${f}`),
      ...[...want.keys()].filter((f) => have.has(f) && have.get(f) !== want.get(f)).map((f) => `diverso: ${f}`),
    ];
    if (diff.length > 0) {
      console.error("src/api/generated non corrisponde alle DTO di Rust:\n  " + diff.join("\n  "));
      console.error("Esegui `npm run gen:types` e aggiungi i file al commit.");
      process.exit(1);
    }
    console.log(`Tipi allineati alle DTO di Rust (${want.size} file).`);
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
}
