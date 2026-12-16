import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { installGlobalErrorReporting } from "./errorReporting";
import { applySavedPreferences } from "./preferences";
import "@fontsource/atkinson-hyperlegible/400.css";
import "@fontsource/atkinson-hyperlegible/700.css";
import "./styles.css";

// Niente menu contestuale della WebView ("Salva immagine con nome", "Ispeziona"...): salverebbe
// in chiaro una radiografia scavalcando l'export e il suo audit. Resta nei campi di testo,
// dove copia e incolla servono.
window.addEventListener("contextmenu", (e) => {
  const t = e.target as HTMLElement | null;
  if (t?.closest("input, textarea")) return;
  e.preventDefault();
});

// Errori non gestiti nei log di Rust, ripuliti dai dati personali (vedi errorReporting.ts).
installGlobalErrorReporting();

// Dimensione del testo scelta nelle Impostazioni: vale anche per la schermata della password.
void applySavedPreferences();

// Demo pubblica (npm run build:demo): avviso fisso con la password dell'archivio simulato.
if (__DEMO__) void import("./demoBanner").then((m) => m.showDemoBanner());

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
