// L'immagine che compare quando si condivide il link del sito (WhatsApp, email, social):
// site/img/condivisione.jpg, 1200×630, composta con i colori, il carattere e un fotogramma
// del video di apertura. I tag che la indicano li aggiunge build-site.mjs.
//
//   npm run share-image

import { readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "@playwright/test";

const root = resolve(fileURLToPath(new URL("..", import.meta.url)));
const data = (type, ...path) => `data:${type};base64,${readFileSync(join(root, ...path)).toString("base64")}`;
const font = (w) => `@font-face { font-family: Atkinson; font-weight: ${w}; src: url("${data("font/woff2", "node_modules", "@fontsource", "atkinson-hyperlegible", "files", `atkinson-hyperlegible-latin-${w}-normal.woff2`)}"); }`;
const tabs = ["#9CC0F0", "#F5D77A", "#C3C9D8", "#F2A69B", "#93D6B5"];

const html = `<!doctype html><meta charset="utf-8"><style>
${font(400)} ${font(700)}
* { box-sizing: border-box; margin: 0; }
body { position: relative; width: 1200px; height: 630px; overflow: hidden; background: #3F1290; color: #fff; font: 400 29px/1.4 Atkinson; }
.copy { position: absolute; left: 64px; top: 58px; width: 520px; }
.brand { display: flex; align-items: center; gap: 14px; font-weight: 700; font-size: 32px; }
h1 { margin-top: 40px; font-size: 64px; line-height: 1.02; letter-spacing: -0.04em; }
p { margin-top: 24px; }
.shot { position: absolute; left: 632px; top: 84px; width: 660px; border-radius: 10px; box-shadow: 0 24px 60px rgba(0, 0, 0, .45); }
.tab { position: absolute; bottom: 26px; width: 200px; height: 40px; clip-path: polygon(16px 0, calc(100% - 16px) 0, 100% 100%, 0 100%); }
.folder { position: absolute; inset: auto 0 0; height: 27px; background: #9CC0F0; }
</style>
<img class="shot" src="${data("image/jpeg", "site", "video", "visita.jpg")}">
${tabs.map((c, i) => `<div class="tab" style="left:${64 + i * 212}px;background:${c}"></div>`).join("")}
<div class="folder"></div>
<div class="copy">
  <div class="brand"><img src="${data("image/png", "src-tauri", "icons", "icon.png")}" width="52" height="52">MedNagement</div>
  <h1>Il gestionale che resta nel tuo studio dentistico</h1>
  <p>Gratis, senza cloud, per Windows.</p>
</div>`;

const browser = await chromium.launch();
try {
  const page = await browser.newPage({ viewport: { width: 1200, height: 630 } });
  await page.setContent(html);
  await page.evaluate(() => document.fonts.ready);
  await page.screenshot({ path: join(root, "site", "img", "condivisione.jpg"), type: "jpeg", quality: 85 });
  console.log("site/img/condivisione.jpg");
} finally {
  await browser.close();
}
