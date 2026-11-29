// Genera THIRD-PARTY-NOTICES.txt: licenze e avvisi dei componenti di terze parti che finiscono
// nell'installer di MedNagement. Va rigenerato quando cambiano le dipendenze (lo fa
// scripts/release.ps1 prima di ogni build).
//
//   node scripts/third-party-notices.mjs
//
// Cosa include:
// - crate Rust collegati all'eseguibile Windows: solo dipendenze "normali" raggiungibili da
//   mednagement (niente dev-dependencies né build-dependencies, che non vengono distribuite);
// - codice C incluso nei crate: SQLCipher (libsqlite3-sys) e OpenSSL (openssl-src);
// - pacchetti npm di produzione (finiscono nel bundle dell'interfaccia), compreso il carattere
//   Atkinson Hyperlegible.
// I testi di licenza identici si scrivono una volta sola, con l'elenco dei componenti che li usano.

import { execFileSync, execSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const OUT = join(root, "THIRD-PARTY-NOTICES.txt");
const TARGET = "x86_64-pc-windows-msvc";
const LICENSE_FILE = /^(licen[cs]e|copying|notice|copyright|unlicense)([-_.].*)?$/i;

/** File di licenza nella cartella di un pacchetto (solo primo livello). */
function licenseFiles(dir) {
  if (!existsSync(dir)) return [];
  return readdirSync(dir)
    .filter((f) => LICENSE_FILE.test(f) && statSync(join(dir, f)).isFile())
    .sort()
    .map((f) => join(dir, f));
}

const normalize = (t) => t.replace(/\r\n?/g, "\n").replace(/[ \t]+$/gm, "").trim();

/** testo normalizzato → { text, users: Set<string> } */
const texts = new Map();
/** componenti senza file di licenza: "nome versione" → licenza dichiarata */
const declaredOnly = new Map();
const components = [];

function addComponent(label, license, files) {
  components.push({ label, license });
  if (files.length === 0) {
    declaredOnly.set(label, license || "licenza non dichiarata");
    return;
  }
  for (const f of files) {
    const text = normalize(readFileSync(f, "utf8"));
    if (!text) continue;
    const key = createHash("sha256").update(text).digest("hex");
    if (!texts.has(key)) texts.set(key, { text, users: new Set() });
    texts.get(key).users.add(label);
  }
}

// ───── Rust ─────

const meta = JSON.parse(
  execFileSync(
    "cargo",
    ["metadata", "--format-version", "1", "--locked", "--filter-platform", TARGET, "--manifest-path", join(root, "src-tauri", "Cargo.toml")],
    { encoding: "utf8", maxBuffer: 256 * 1024 * 1024 },
  ),
);
const packages = new Map(meta.packages.map((p) => [p.id, p]));
const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
const rootId = meta.resolve.root;
const reachable = new Set();
const queue = [rootId];
while (queue.length) {
  const id = queue.pop();
  if (reachable.has(id)) continue;
  reachable.add(id);
  for (const dep of nodes.get(id)?.deps ?? []) {
    // solo dipendenze normali (kind null) per la piattaforma Windows
    if (dep.dep_kinds.some((k) => k.kind === null)) queue.push(dep.pkg);
  }
}
reachable.delete(rootId);

const rustPkgs = [...reachable].map((id) => packages.get(id)).sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version));
for (const p of rustPkgs) {
  const dir = dirname(p.manifest_path);
  const files = licenseFiles(dir);
  if (p.license_file) {
    const lf = join(dir, p.license_file);
    if (existsSync(lf) && !files.includes(lf)) files.push(lf);
  }
  addComponent(`${p.name} ${p.version} (crate Rust)`, p.license, files);
}

// codice C incluso nei crate e collegato all'eseguibile
const extra = [];
// openssl-src è una build-dependency (escluso sopra), ma compila OpenSSL e lo collega
// staticamente all'eseguibile: il suo codice viene distribuito e va dichiarato
const opensslSrc = [...reachable].some((id) => packages.get(id).name === "openssl-sys")
  ? meta.packages.filter((p) => p.name === "openssl-src")
  : [];
for (const p of [...rustPkgs, ...opensslSrc]) {
  const dir = dirname(p.manifest_path);
  if (p.name === "libsqlite3-sys") {
    for (const sub of ["sqlcipher", "sqlite3"]) {
      const files = licenseFiles(join(dir, sub));
      if (files.length) extra.push([`SQLCipher / SQLite (incluso in ${p.name} ${p.version})`, files]);
    }
  }
  if (p.name === "openssl-src") {
    const files = licenseFiles(join(dir, "openssl"));
    if (files.length) extra.push([`OpenSSL (incluso in ${p.name} ${p.version})`, files]);
  }
}
for (const [label, files] of extra) addComponent(label, "", files);

// ───── npm (produzione) ─────

// comando fisso, senza argomenti variabili: si può passare dalla shell (npm.cmd su Windows)
const tree = JSON.parse(execSync("npm ls --omit=dev --all --json", { cwd: root, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 }));
const npmSeen = new Map();
(function walk(deps) {
  for (const [name, info] of Object.entries(deps ?? {})) {
    if (!info.version || npmSeen.has(`${name}@${info.version}`)) continue;
    npmSeen.set(`${name}@${info.version}`, name);
    walk(info.dependencies);
  }
})(tree.dependencies);
for (const [key, name] of [...npmSeen].sort((a, b) => a[0].localeCompare(b[0]))) {
  const dir = join(root, "node_modules", ...name.split("/"));
  let license = "";
  try {
    license = JSON.parse(readFileSync(join(dir, "package.json"), "utf8")).license ?? "";
  } catch {
    // pacchetto non installato
  }
  addComponent(`${key.replace(/@(?=[^@]*$)/, " ")} (pacchetto npm)`, license, licenseFiles(dir));
}

// ───── scrittura ─────

const line = "=".repeat(78);
const out = [];
out.push("MedNagement - Avvisi e licenze di terze parti");
out.push("Third-party notices and licenses");
out.push("");
out.push("MedNagement è distribuito con licenza Apache 2.0 (vedi LICENSE). Include i componenti");
out.push("elencati qui sotto, ognuno con la propria licenza. Questo file è generato da");
out.push("scripts/third-party-notices.mjs: non modificarlo a mano.");
out.push("");
out.push(`Componenti: ${components.length}`);
out.push("");
out.push(line);
out.push("ELENCO DEI COMPONENTI");
out.push(line);
for (const c of components) out.push(`${c.label}${c.license ? ` - ${c.license}` : ""}`);
out.push("");

const groups = [...texts.values()].sort((a, b) => [...a.users][0].localeCompare([...b.users][0]));
for (const g of groups) {
  out.push(line);
  out.push([...g.users].sort().join("\n"));
  out.push(line);
  out.push("");
  out.push(g.text);
  out.push("");
}
if (declaredOnly.size) {
  out.push(line);
  out.push("Componenti senza file di licenza nel pacchetto (vale la licenza dichiarata;");
  out.push("tra più licenze alternative si applica Apache-2.0, il cui testo è incluso sopra):");
  out.push(line);
  for (const [label, lic] of [...declaredOnly].sort()) out.push(`${label} - ${lic}`);
  out.push("");
}

writeFileSync(OUT, out.join("\n").replace(/\n{3,}/g, "\n\n"), "utf8");
const kb = Math.round(statSync(OUT).size / 1024);
console.log(`${relative(root, OUT)}: ${components.length} componenti, ${groups.length} testi di licenza distinti, ${declaredOnly.size} senza file, ${kb} KB`);
