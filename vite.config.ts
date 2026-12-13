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

/**
 * CSP della demo pubblicata su GitHub Pages: la stessa dell'app (tauri.conf.json) senza IPC.
 * Pages non permette header, quindi va in un <meta>. Nessuna risorsa esterna.
 */
const DEMO_CSP =
  "default-src 'self'; script-src 'self'; img-src 'self' blob: data:; font-src 'self'; " +
  "object-src 'self' blob:; frame-src 'self' blob:; worker-src 'self' blob:; " +
  "style-src 'self' 'unsafe-inline'; connect-src 'self'; base-uri 'none'; form-action 'none'";

function demoCsp(): Plugin {
  return {
    name: "mednagement:demo-csp",
    apply: "build",
    transformIndexHtml: (html) =>
      html.replace(
        '<meta charset="UTF-8" />',
        `<meta charset="UTF-8" />\n    <meta http-equiv="Content-Security-Policy" content="${DEMO_CSP}" />`,
      ),
  };
}

// `vite build --mode demo` (npm run build:demo): l'interfaccia con l'archivio simulato di
// api/mock.ts, per la demo pubblica su GitHub Pages. Va in dist-demo/, mai in dist/ (che Tauri
// incorpora nell'eseguibile), e __DEMO__ resta `false` in ogni altra build, così il mock non
// entra mai nell'installer.
export default defineConfig(({ mode }) => {
  const demo = mode === "demo";
  return {
    root: "src",
    base: demo ? "./" : "/",
    define: { __DEMO__: JSON.stringify(demo) },
    plugins: demo ? [react(), demoCsp()] : [react(), sourceMapsOutOfDist()],
    clearScreen: false,
    build: demo
      ? { outDir: "../dist-demo", emptyOutDir: true, sourcemap: false }
      : { outDir: "../dist", emptyOutDir: true, sourcemap: "hidden" as const },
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
  };
});
