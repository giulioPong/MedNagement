// Assembla il sito pubblicato su GitHub Pages in _site/:
//   site/            la landing e le domande frequenti (HTML e CSS statici; site.js avvia i video)
//   fonts/           Atkinson Hyperlegible, dal pacchetto npm già usato dall'app
//   icon.png         l'icona dell'app
//   demo/            l'interfaccia con l'archivio simulato (prima: npm run build:demo)
//
// I pulsanti `data-download` delle pagine puntano all'installer dell'ultima release
// (`…_x64-setup.exe`), letto dall'API di GitHub. Il nome del file contiene la versione, quindi
// il link si risolve qui e il workflow ripubblica il sito a ogni release. Se l'API non risponde
// resta il link alla pagina delle release; in CI invece la build fallisce.
//
//   npm run build:site        (build della demo + questo script)

import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(fileURLToPath(new URL("..", import.meta.url)));
const out = join(root, "_site");
const demo = join(root, "dist-demo");
const repo = process.env.GITHUB_REPOSITORY || "giulioPong/MedNagement";

/** Installer dell'ultima release pubblicata, o null se non si riesce a saperlo. */
async function latestInstaller() {
  try {
    const headers = { Accept: "application/vnd.github+json", "User-Agent": "mednagement-site-build" };
    if (process.env.GITHUB_TOKEN) headers.Authorization = `Bearer ${process.env.GITHUB_TOKEN}`;
    const res = await fetch(`https://api.github.com/repos/${repo}/releases/latest`, { headers });
    if (!res.ok) throw new Error(`API di GitHub: ${res.status}`);
    const release = await res.json();
    const exe = release.assets?.find((a) => /_x64-setup\.exe$/.test(a.name));
    if (!exe) throw new Error(`nessun installer nella release ${release.tag_name}`);
    return { url: exe.browser_download_url, name: exe.name, size: exe.size, version: release.tag_name.replace(/^v/, "") };
  } catch (e) {
    console.warn(`Link diretto all'installer non disponibile (${e.message}).`);
    return null;
  }
}

if (!existsSync(join(demo, "index.html"))) {
  console.error("Manca dist-demo/: esegui prima `npm run build:demo`.");
  process.exit(1);
}

rmSync(out, { recursive: true, force: true });
mkdirSync(join(out, "fonts"), { recursive: true });

cpSync(join(root, "site"), out, { recursive: true });

const installer = await latestInstaller();
if (installer) {
  const mb = (installer.size / 1e6).toLocaleString("it-IT", { maximumFractionDigits: 1 });
  let buttons = 0;
  for (const name of readdirSync(out).filter((f) => f.endsWith(".html"))) {
    const page = join(out, name);
    const html = readFileSync(page, "utf8");
    buttons += html.match(/href="[^"]*" data-download/g)?.length ?? 0;
    writeFileSync(
      page,
      html
        .replace(/href="[^"]*" data-download/g, `href="${installer.url}" data-download`)
        .replace("<!--download-info-->", `Versione ${installer.version}, ${mb} MB. `),
    );
  }
  console.log(`Download: ${installer.name} (${buttons} pulsanti)`);
} else if (process.env.CI) {
  console.error("In CI il link diretto all'installer è obbligatorio.");
  process.exit(1);
}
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
