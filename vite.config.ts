/// <reference types="vitest/config" />
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  root: "src",
  plugins: [react()],
  clearScreen: false,
  build: {
    outDir: "../dist",
    emptyOutDir: true,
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
