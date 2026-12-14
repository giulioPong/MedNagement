// Test end-to-end sull'interfaccia vera con l'API simulata di `src/api/mock.ts` (fuori da
// Tauri il client usa quella): un solo percorso critico, in Chromium (lo stesso motore della
// WebView2 di Windows).
//
//   npx playwright install chromium   (una volta)
//   npm run e2e

import { defineConfig } from "@playwright/test";

const PORT = 1430;

export default defineConfig({
  testDir: "e2e",
  timeout: 60_000,
  expect: { timeout: 10_000 },
  fullyParallel: false,
  workers: 1,
  reporter: [["list"]],
  use: {
    baseURL: `http://localhost:${PORT}`,
    locale: "it-IT",
    trace: "retain-on-failure",
  },
  webServer: {
    // --bypass-lock: Vite 8 rifiuta un secondo server di sviluppo nello stesso progetto, e
    // spesso `npm run tauri dev` è già aperto sulla 1420. Questo usa una porta sua.
    command: `npx vite --port ${PORT} --strictPort --bypass-lock`,
    url: `http://localhost:${PORT}`,
    reuseExistingServer: false,
    timeout: 60_000,
  },
});
