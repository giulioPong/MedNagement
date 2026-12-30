// Schermate del README (site/img/) prese dalla demo pubblica (dist-demo/): dati inventati, nessun
// dato reale. Da rifare quando l'interfaccia cambia. I video del sito li fa record-demos.mjs.
//
//   npx playwright install chromium   (una volta)
//   npm run screenshots

import { chromium } from "@playwright/test";
import { spawn, spawnSync } from "node:child_process";
import { mkdirSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(fileURLToPath(new URL("..", import.meta.url)));
const out = join(root, "site", "img");
const PORT = 1436;
const URL_ = `http://localhost:${PORT}/`;
const PASSWORD = "password"; // vedi src/demo.ts

mkdirSync(out, { recursive: true });

// un server rimasto acceso sulla stessa porta darebbe le schermate di un'altra versione
if (await fetch(URL_).then(() => true, () => false)) throw new Error(`La porta ${PORT} è già occupata: chiudi il server che la usa e riprova`);

const server = spawn(`npx vite preview --mode demo --outDir ../dist-demo --port ${PORT} --strictPort`, { cwd: root, shell: true, stdio: "ignore" });
try {
  for (let i = 0; ; i++) {
    try { if ((await fetch(URL_)).ok) break; } catch { /* non ancora pronto */ }
    if (i > 60) throw new Error("Il server della demo non risponde");
    await new Promise((r) => setTimeout(r, 500));
  }

  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 1140, height: 960 }, deviceScaleFactor: 1.5, locale: "it-IT" });
  // un mercoledì a metà mattina: l'agenda non mostra una domenica o una giornata già finita
  const when = new Date();
  when.setDate(when.getDate() - ((when.getDay() + 4) % 7));
  when.setHours(11, 5, 0, 0);
  await page.clock.setFixedTime(when);
  page.on("dialog", (d) => d.dismiss());
  const shot = async (name, { jpeg } = {}) => {
    await page.waitForTimeout(400);
    const file = `${name}.${jpeg ? "jpg" : "png"}`;
    await page.screenshot({
      path: join(out, file),
      ...(jpeg ? { type: "jpeg", quality: 82 } : {}),
    });
    console.log(`  ${file}`);
  };

  // ?aggiornato: nessun avviso di aggiornamento simulato nelle schermate
  await page.goto(`${URL_}?aggiornato`);
  await page.addStyleTag({ content: "#demo-banner, .demo-note { display: none !important; }" });
  await page.getByLabel("Password").fill(PASSWORD);
  await page.getByLabel("Password").press("Enter");
  await page.getByRole("heading", { level: 1, name: /^Buon/ }).waitFor();

  await page.getByRole("button", { name: "Pazienti", exact: true }).click();
  await page.keyboard.press("Control+f");
  await page.keyboard.type("rossi m");
  await page.getByText("Rossi Mario").waitFor();

  await page.keyboard.press("Enter");
  await page.getByRole("tab", { name: "Panoramica" }).waitFor();
  await shot("scheda");

  await page.getByRole("tab", { name: "Odontogramma" }).click();
  await shot("odontogramma");

  await page.getByRole("tab", { name: "Diario clinico" }).click();
  await page.getByText("Preventivo impianto consegnato").waitFor();
  await shot("diario");

  await page.getByRole("tab", { name: "Documenti" }).click();
  await page.getByText("Panoramica 2024.jpg").waitFor();
  await shot("documenti");

  await page.getByText("Panoramica 2024.jpg").click();
  await page.waitForTimeout(800);
  await shot("anteprima", { jpeg: true });

  await browser.close();
} finally {
  // su Windows prima tutto l'albero: chiudendo solo la shell, il server resterebbe acceso
  if (process.platform === "win32" && server.pid) spawnSync("taskkill", ["/pid", String(server.pid), "/t", "/f"], { stdio: "ignore" });
  else server.kill();
}
