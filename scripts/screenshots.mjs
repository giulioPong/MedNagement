// Schermate del sito (site/img/) prese dall'interfaccia vera con l'archivio simulato di
// src/api/mock.ts: dati inventati, nessun dato reale. Da rifare quando l'interfaccia cambia.
//
//   npx playwright install chromium   (una volta)
//   npm run screenshots

import { chromium } from "@playwright/test";
import { spawn } from "node:child_process";
import { mkdirSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(fileURLToPath(new URL("..", import.meta.url)));
const out = join(root, "site", "img");
const PORT = 1432;
const URL_ = `http://localhost:${PORT}/`;
const PASSWORD = "prova prova 123"; // password dell'archivio simulato

mkdirSync(out, { recursive: true });

const server = spawn(`npx vite --port ${PORT} --strictPort --bypass-lock`, { cwd: root, shell: true, stdio: "ignore" });
try {
  for (let i = 0; ; i++) {
    try { if ((await fetch(URL_)).ok) break; } catch { /* non ancora pronto */ }
    if (i > 60) throw new Error("Il server di sviluppo non risponde");
    await new Promise((r) => setTimeout(r, 500));
  }

  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 1140, height: 960 }, deviceScaleFactor: 1.5, locale: "it-IT" });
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
  await page.getByLabel("Password").fill(PASSWORD);
  await page.getByLabel("Password").press("Enter");
  await page.getByRole("heading", { level: 1, name: /^Buon/ }).waitFor();

  await page.getByRole("button", { name: "Pazienti", exact: true }).click();
  await page.keyboard.press("Control+f");
  await page.keyboard.type("ros");
  await page.getByText("Rossini Luca").waitFor();
  await shot("ricerca", { height: 600 });

  await page.keyboard.press("Enter");
  await page.getByRole("tab", { name: "Panoramica" }).waitFor();
  await shot("scheda");
  await shot("menu", { height: 70.5 }); // solo la barra in alto: le tre voci di menu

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
  await page.getByRole("button", { name: "Collega telefono" }).click();
  await page.getByRole("heading", { name: "Collega telefono" }).waitFor();
  await shot("telefono");

  await browser.close();
} finally {
  server.kill();
  if (process.platform === "win32" && server.pid) spawn("taskkill", ["/pid", String(server.pid), "/t", "/f"], { stdio: "ignore" });
}
