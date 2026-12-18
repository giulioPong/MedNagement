// Solo nella demo pubblica (`npm run build:demo`, vedi vite.config.ts): un avviso sempre
// visibile che l'archivio è simulato, con la password per aprirlo. Mai nell'app.

import { DEMO_PASSWORD } from "./demo";

export function showDemoBanner() {
  const bar = document.createElement("div");
  bar.id = "demo-banner"; // nascosto da scripts/screenshots.mjs
  bar.setAttribute("role", "note");
  bar.style.cssText = [
    "position:fixed", "left:12px", "right:12px", "bottom:12px", "margin-inline:auto", "width:fit-content", "z-index:2147483647",
    "display:flex", "gap:4px 14px", "align-items:center", "flex-wrap:wrap", "justify-content:center",
    "padding:6px 14px", "border-radius:18px",
    "background:rgba(9,9,11,.92)", "border:1px solid #6366F1", "color:#F8FAFC",
    "font:600 13px/1.4 'Atkinson Hyperlegible','Segoe UI',system-ui,sans-serif",
    "box-shadow:0 8px 24px rgba(0,0,0,.45)", "pointer-events:auto",
  ].join(";");

  const text = document.createElement("span");
  text.style.textAlign = "center";
  text.textContent = "Demo con dati inventati, nulla viene salvato · password: ";
  const pw = document.createElement("code");
  pw.textContent = DEMO_PASSWORD;
  pw.style.cssText = "color:#9195F8;font:inherit;white-space:nowrap";
  text.append(pw);

  const home = document.createElement("a");
  home.href = "../";
  home.textContent = "← Sito";
  home.style.cssText = "color:#9195F8;text-decoration:underline;white-space:nowrap";

  bar.append(text, home);
  document.body.append(bar);
}
