// Assembla il sito pubblicato su GitHub Pages in _site/:
//   site/            la landing (HTML e CSS statici, nessun JavaScript)
//   fonts/           Atkinson Hyperlegible, dal pacchetto npm già usato dall'app
//   icon.png         l'icona dell'app
//   demo/            l'interfaccia con l'archivio simulato (prima: npm run build:demo)
//
//   npm run build:site        (build della demo + questo script)

import { cpSync, existsSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(fileURLToPath(new URL("..", import.meta.url)));
const out = join(root, "_site");
const demo = join(root, "dist-demo");

if (!existsSync(join(demo, "index.html"))) {
  console.error("Manca dist-demo/: esegui prima `npm run build:demo`.");
  process.exit(1);
}

rmSync(out, { recursive: true, force: true });
mkdirSync(join(out, "fonts"), { recursive: true });

cpSync(join(root, "site"), out, { recursive: true });
const fonts = join(root, "node_modules", "@fontsource", "atkinson-hyperlegible", "files");
for (const w of ["400", "700"]) {
  const f = `atkinson-hyperlegible-latin-${w}-normal.woff2`;
  cpSync(join(fonts, f), join(out, "fonts", f));
}
cpSync(join(root, "src-tauri", "icons", "icon.png"), join(out, "icon.png"));
cpSync(demo, join(out, "demo"), { recursive: true });
// GitHub Pages: file serviti così come sono, senza elaborazione Jekyll
writeFileSync(join(out, ".nojekyll"), "");

console.log(`Sito pronto in ${out}`);
