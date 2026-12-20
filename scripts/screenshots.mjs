// Schermate del sito (site/img/) prese dalla demo pubblica (dist-demo/): dati inventati, nessun
// dato reale, e chi apre la demo ritrova quello che ha visto nel sito. Da rifare quando l'interfaccia cambia.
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
  const shot = async (name, { height, jpeg } = {}) => {
    await page.waitForTimeout(400);
    const file = `${name}.${jpeg ? "jpg" : "png"}`;
    await page.screenshot({
      path: join(out, file),
      ...(height ? { clip: { x: 0, y: 0, width: 1140, height } } : {}),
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
  await page.keyboard.type("ros");
  await page.getByText("Rossini Luca").waitFor();
  await shot("ricerca", { height: 600 });

  await page.keyboard.press("Control+a");
  await page.keyboard.press("Delete");
  await page.getByRole("button", { name: /^Filtri/ }).click();
  await page.getByRole("tab", { name: /^Denti e cure/ }).click();
  await page.getByRole("button", { name: "Denti da curare" }).click();
  await page.getByRole("tab", { name: /^Visite e richiami/ }).click();
  await page.getByRole("button", { name: "6 mesi" }).click();
  await page.getByText("Pellegrini Marta").waitFor();
  // filtri ed elenco insieme: i richiami restano sopra
  await page.getByText("pazienti trovati").first().evaluate((e) => window.scrollTo({ top: e.getBoundingClientRect().top + scrollY - 48, behavior: "instant" }));
  await shot("filtri");

  await page.getByRole("button", { name: "Togli tutti" }).click();
  await page.getByRole("button", { name: /^Filtri/ }).click();
  await page.keyboard.press("Control+f");
  await page.keyboard.type("rossi m");
  await page.getByText("Rossi Mario").waitFor();

  await page.keyboard.press("Enter");
  await page.getByRole("tab", { name: "Panoramica" }).waitFor();
  await shot("scheda");
  await shot("menu", { height: 70.5 }); // solo la barra in alto: le voci di menu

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

  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Agenda", exact: true }).click();
  await page.getByRole("region", { name: "Pomeriggio" }).waitFor();
  await shot("agenda");

  await page.getByRole("button", { name: "Collega telefono" }).click();
  await page.getByRole("heading", { name: "Collega telefono" }).waitFor();
  await shot("telefono");

  await browser.close();
} finally {
  // su Windows prima tutto l'albero: chiudendo solo la shell, il server resterebbe acceso
  if (process.platform === "win32" && server.pid) spawnSync("taskkill", ["/pid", String(server.pid), "/t", "/f"], { stdio: "ignore" });
  else server.kill();
}
