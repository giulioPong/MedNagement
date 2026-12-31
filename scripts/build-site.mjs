// Assembla il sito pubblicato su GitHub Pages in _site/:
//   site/            la landing e le domande frequenti (HTML e CSS statici; site.js avvia i video)
//   guida.html, scheda-privacy.html   da docs/, con testata e piede di domande.html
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
    const exe = release.assets?.find((a) => a.name.endsWith("_x64-setup.exe"));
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

/** Il poco Markdown che usano i documenti di docs/: titoli, elenchi, tabelle, citazioni. */
function markdown(text) {
  const inline = (t) => t.replace(/&/g, "&amp;").replace(/</g, "&lt;").split(/(`[^`]+`)/).map((x) => (x.startsWith("`")
    ? `<code>${x.slice(1, -1)}</code>`
    : x.replace(/\[([^\]]+)\]\(([^)]+)\)/g, '<a href="$2">$1</a>'))).join("")
    .replace(/\*\*(.+?)\*\*/g, "<strong>$1</strong>").replace(/(^|[^*])\*([^*]+)\*/g, "$1<em>$2</em>");
  const ITEM = /^(-|\d+\.) +/;
  const blocks = (lines) => {
    let html = "";
    for (let i = 0; i < lines.length;) {
      const take = (ok) => { const from = i; while (i < lines.length && ok(lines[i])) i++; return lines.slice(from, i); };
      const line = lines[i];
      const head = /^(#+) (.+)/.exec(line);
      if (!line.trim()) i++;
      else if (head) { html += `<h${head[1].length}>${inline(head[2])}</h${head[1].length}>\n`; i++; }
      else if (/^---+$/.test(line)) i++;
      else if (line.startsWith(">")) html += `<blockquote>${blocks(take((l) => l.startsWith(">")).map((l) => l.replace(/^> ?/, "")))}</blockquote>\n`;
      else if (line.startsWith("|")) {
        const [th, , ...rows] = take((l) => l.startsWith("|")).map((l) => l.trim().slice(1, -1).split("|").map((c) => inline(c.trim())));
        const row = (cells, tag) => `<tr>${cells.map((c) => `<${tag}>${c}</${tag}>`).join("")}</tr>`;
        html += `<div class="table"><table><thead>${row(th, "th")}</thead><tbody>${rows.map((r) => row(r, "td")).join("")}</tbody></table></div>\n`;
      } else if (ITEM.test(line)) {
        const tag = line.startsWith("-") ? "ul" : "ol";
        const start = tag === "ol" && parseInt(line, 10) !== 1 ? ` start="${parseInt(line, 10)}"` : "";
        let items = "";
        while (i < lines.length && ITEM.test(lines[i]) && lines[i].startsWith("-") === (tag === "ul")) {
          const first = lines[i++].replace(ITEM, "");
          const rest = take((l) => /^ {2,}\S/.test(l) || (!l.trim() && /^ {2,}\S/.test(lines[i + 1] ?? "")));
          const pad = Math.min(...rest.filter((l) => l.trim()).map((l) => /^ */.exec(l)[0].length));
          items += `<li>${blocks([first, ...rest.map((l) => l.slice(pad))]).replace(/^<p>(.*?)<\/p>\n?/s, "$1")}</li>\n`;
        }
        html += `<${tag}${start}>${items}</${tag}>\n`;
      } else html += `<p>${inline(take((l) => l.trim() && !/^([#>|]|---)/.test(l) && (l === line || !ITEM.test(l))).join(" "))}</p>\n`;
    }
    return html;
  };
  return blocks(text.replace(/\r/g, "").split("\n"));
}

const shell = readFileSync(join(root, "site", "domande.html"), "utf8").replace(' aria-current="page"', "");
for (const [page, source, title, description] of [
  ["guida.html", "guida-studio.md", "Guida al gestionale dentistico", "Primo avvio, uso quotidiano, backup e cosa fare se qualcosa va storto. Non serve nessuna conoscenza di informatica."],
  ["scheda-privacy.html", "privacy-scheda-tecnica.md", "Scheda tecnica per il GDPR", "Come MedNagement tratta e protegge i dati dei pazienti: per il registro dei trattamenti e il consulente privacy."],
]) {
  const body = markdown(readFileSync(join(root, "docs", source), "utf8"))
    .replace("</h1>", '</h1>\n<p class="hint">Per averla su carta o in PDF usa la stampa del browser (Ctrl+P).</p>');
  const html = shell
    .replace(`<a href="${page}">Guida</a>`, `<a href="${page}" aria-current="page">Guida</a>`)
    .replace(/<title>.*?<\/title>/, () => `<title>${title}, MedNagement</title>`)
    .replace(/(<meta name="description" content=")[^"]*/, (_, a) => a + description)
    .replace(/<main[\s\S]*<\/main>/, () => `<main id="contenuto" class="faq doc">\n<div class="narrow">\n${body}<p class="back"><a class="btn" href="./">Torna al sito</a></p>\n</div>\n</main>`);
  writeFileSync(join(out, page), html);
}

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

// Per i motori di ricerca: indirizzo canonico di ogni pagina, sitemap.xml e, nella pagina iniziale,
// i dati strutturati del programma. Per il link condiviso (WhatsApp, email, social): titolo e
// descrizione della pagina, più l'immagine di scripts/share-image.mjs. Gli indirizzi sono assoluti.
// Un robots.txt qui non servirebbe: vale solo alla radice del dominio.
const [owner, project] = repo.split("/");
const site = `https://${owner.toLowerCase()}.github.io/${project}/`;
const software = {
  "@context": "https://schema.org",
  "@type": "SoftwareApplication",
  name: "MedNagement",
  description: "Gestionale dentistico gratuito e open source: cartella clinica, agenda, odontogramma e radiografie sul computer dello studio, senza cloud.",
  url: site,
  image: `${site}img/condivisione.jpg`,
  applicationCategory: "BusinessApplication",
  operatingSystem: "Windows 10, Windows 11",
  inLanguage: "it",
  isAccessibleForFree: true,
  offers: { "@type": "Offer", price: "0", priceCurrency: "EUR" },
  license: "https://www.apache.org/licenses/LICENSE-2.0",
  author: { "@type": "Person", name: "Giulio Pongetti", url: `https://github.com/${owner}` },
  sameAs: `https://github.com/${repo}`,
  ...(installer && { softwareVersion: installer.version, downloadUrl: installer.url }),
};
const pages = [];
for (const [file, path, fixed] of [
  ...readdirSync(out).filter((f) => f.endsWith(".html")).map((f) => [f, f === "index.html" ? "" : f]),
  ["demo/index.html", "demo/", { title: "Prova la demo di MedNagement", description: "Il gestionale per lo studio dentistico, da provare nel browser con pazienti inventati. Non installi niente e nulla viene salvato." }],
]) {
  const html = readFileSync(join(out, file), "utf8");
  const title = fixed?.title ?? /<title>(.*?)<\/title>/.exec(html)[1];
  const description = fixed?.description ?? /<meta name="description" content="([^"]*)"/.exec(html)[1];
  pages.push(site + path);
  const search = [
    `  <link rel="canonical" href="${site + path}" />\n`,
    fixed ? `  <meta name="description" content="${description}" />\n` : "",
    // blocco di dati, non codice: la CSP della pagina non lo riguarda
    path === "" ? `  <script type="application/ld+json">${JSON.stringify(software).replace(/</g, "\\u003c")}</script>\n` : "",
  ].join("");
  const tags = [
    ["og:type", "website"], ["og:site_name", "MedNagement"], ["og:locale", "it_IT"],
    ["og:url", site + path], ["og:title", title], ["og:description", description],
    ["og:image", `${site}img/condivisione.jpg`], ["og:image:width", "1200"], ["og:image:height", "630"],
    ["og:image:alt", "MedNagement: il gestionale che resta nel tuo studio dentistico"],
  ].map(([k, v]) => `  <meta property="${k}" content="${v}" />\n`).join("");
  writeFileSync(join(out, file), html.replace("</head>", () => `${search}${tags}  <meta name="twitter:card" content="summary_large_image" />\n</head>`));
}
writeFileSync(join(out, "sitemap.xml"), `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
${pages.map((url) => `  <url><loc>${url}</loc></url>`).join("\n")}
</urlset>
`);
// GitHub Pages: file serviti così come sono, senza elaborazione Jekyll
writeFileSync(join(out, ".nojekyll"), "");

console.log(`Sito pronto in ${out}`);
