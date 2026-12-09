// Traduce gli stack degli errori dell'interfaccia (dai log esportati da uno studio) nei file e
// nelle righe del codice sorgente, con le source map della release.
//
//   node scripts/decode-stack.mjs <cartella delle .map> [file di log]
//
// Le .map: quelle della build locale (sourcemaps/) o, per un'installazione, lo ZIP allegato
// alla release della stessa versione (MedNagement_<versione>_sourcemaps.zip), estratto in
// una cartella. Senza file di log legge lo standard input (per incollare qualche riga).
// Il nome del bundle nei frame (index-<hash>.js) individua la build: con le .map di un'altra
// versione i frame restano come sono, segnati "(nessuna .map)".
//
// Usa il lettore di source map di Node (`module.SourceMap`): nessuna dipendenza.

import { existsSync, readFileSync } from "node:fs";
import { SourceMap } from "node:module";
import { join } from "node:path";

const [mapsDir, logFile] = process.argv.slice(2);
if (!mapsDir || !existsSync(mapsDir)) {
  console.error("Uso: node scripts/decode-stack.mjs <cartella delle .map> [file di log]");
  process.exit(2);
}

/** @type {Map<string, SourceMap | null>} */
const maps = new Map();
function mapFor(bundle) {
  if (!maps.has(bundle)) {
    const path = join(mapsDir, `${bundle}.map`);
    maps.set(bundle, existsSync(path) ? new SourceMap(JSON.parse(readFileSync(path, "utf8"))) : null);
  }
  return maps.get(bundle);
}

// "at fn (index-abc.js:1:2345)" o "at index-abc.js:1:2345": il formato di `scrubStack`
// (src/errorReporting.ts), che vale anche per gli stack completi di Chromium/WebView2
const FRAME = /(?<bundle>[\w.-]+\.js):(?<line>\d+):(?<col>\d+)/g;

function decodeLine(text) {
  return text.replace(FRAME, (whole, bundle, line, col) => {
    const map = mapFor(bundle);
    if (!map) return `${whole} (nessuna .map)`;
    const e = map.findEntry(Number(line) - 1, Number(col) - 1); // findEntry conta da 0
    if (!e || e.originalSource === undefined) return `${whole} (fuori dalla mappa)`;
    const source = e.originalSource.replace(/^(?:\.\.\/)+/, "").replace(/^.*?node_modules\//, "node_modules/");
    const name = e.name ? ` ${e.name}` : "";
    return `${source}:${e.originalLine + 1}:${e.originalColumn + 1}${name}`;
  });
}

const input = logFile ? readFileSync(logFile, "utf8") : readFileSync(0, "utf8");
process.stdout.write(input.split(/\r?\n/).map(decodeLine).join("\n"));
