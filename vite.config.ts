/// <reference types="vitest/config" />
import { mkdirSync, readdirSync, renameSync, rmSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";

const here = fileURLToPath(new URL(".", import.meta.url));

/**
 * Source map "nascoste" (`build.sourcemap: "hidden"`: nessun `sourceMappingURL` nel JS)
 * spostate da dist/ a sourcemaps/ a fine build. Tauri incorpora tutta dist/ nell'eseguibile:
 * così l'installer non contiene il sorgente, e le mappe restano per decodificare gli stack
 * degli errori nei log esportati (scripts/release.ps1 le allega alla release).
 */
function sourceMapsOutOfDist(): Plugin {
  return {
    name: "mednagement:source-maps-out-of-dist",
    apply: "build",
    closeBundle() {
      const assets = resolve(here, "dist", "assets");
      const target = resolve(here, "sourcemaps");
      rmSync(target, { recursive: true, force: true });
      mkdirSync(target, { recursive: true });
      for (const f of readdirSync(assets)) {
        if (f.endsWith(".map")) renameSync(join(assets, f), join(target, f));
      }
    },
  };
}

export default defineConfig({
  root: "src",
  plugins: [react(), sourceMapsOutOfDist()],
  clearScreen: false,
  build: {
    outDir: "../dist",
    emptyOutDir: true,
    sourcemap: "hidden",
  },
  server: {
    port: 1420,
    strictPort: true,
  },
  test: {
    // jsdom per i test dei componenti (Testing Library); quelli delle funzioni pure non ne
    // risentono. Fuori da Tauri `api/client.ts` usa l'API simulata di `api/mock.ts`.
    environment: "jsdom",
    setupFiles: ["./testSetup.ts"],
  },
});
