// Solo nella demo pubblica (`npm run build:demo`, vedi vite.config.ts): un avviso sempre
// visibile che l'archivio è simulato, con la password e tre cose da provare. Mai nell'app.

import { DEMO_PASSWORD } from "./demo";

const STEPS: [string, string][] = [
  ["Chi richiamare", "Pazienti → Filtri → «6 mesi», poi in «Denti e cure» scegli «Denti da curare»."],
  ["Una radiografia", "Cerca «rossi m», apri la scheda, poi Documenti → «Endorale 36»."],
  ["Un appuntamento", "Agenda, poi clicca uno spazio libero."],
];

const LINK = "color:#A5A8FF;text-decoration:underline;white-space:nowrap";

function el<K extends keyof HTMLElementTagNameMap>(tag: K, css: string, text = ""): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  e.style.cssText = css;
  e.textContent = text;
  return e;
}

export function showDemoBanner() {
  // nascosto da scripts/screenshots.mjs e record-demos.mjs
  const box = el("div", [
    "position:fixed", "left:12px", "right:12px", "bottom:12px", "margin-inline:auto", "width:fit-content", "max-width:460px", "z-index:2147483647",
    "padding:8px 16px", "border-radius:14px", "background:#09090B", "border:1px solid #6366F1", "color:#F8FAFC",
    "font:400 14px/1.45 'Atkinson Hyperlegible','Segoe UI',system-ui,sans-serif", "box-shadow:0 8px 24px rgba(0,0,0,.45)",
  ].join(";"));
  box.id = "demo-banner";
  box.setAttribute("role", "note");

  const steps = el("div", "padding:6px 0 10px");
  steps.id = "demo-steps";
  const list = el("ol", "margin:0;padding-left:1.3em;display:grid;gap:8px");
  for (const [title, how] of STEPS) {
    const li = el("li", "margin:0");
    li.append(el("strong", "display:block", title), how);
    list.append(li);
  }
  steps.append(list);

  const bar = el("div", "display:flex;flex-wrap:wrap;gap:2px 16px;align-items:center;justify-content:center");
  const toggle = el("button", `${LINK};min-height:32px;padding:0;border:0;background:none;font:inherit;font-weight:700;cursor:pointer`);
  toggle.type = "button";
  toggle.setAttribute("aria-controls", steps.id);
  const home = el("a", LINK, "← Sito");
  home.href = "../";
  bar.append(el("span", "", `Dati inventati, nulla viene salvato. Password: ${DEMO_PASSWORD}`), toggle, home);

  const show = (open: boolean) => {
    steps.hidden = !open;
    toggle.setAttribute("aria-expanded", String(open));
    toggle.textContent = open ? "Nascondi" : "Tre cose da provare";
  };
  toggle.addEventListener("click", () => show(Boolean(steps.hidden)));
  // da computer aperto in basso a destra, dove copre meno; sul telefono si apre a richiesta
  const wide = matchMedia("(min-width: 1100px)").matches;
  if (wide) Object.assign(box.style, { left: "auto", right: "16px", bottom: "16px", maxWidth: "340px" });
  show(wide);

  box.append(steps, bar);
  document.body.append(box);
  // la fine della pagina resta raggiungibile sotto l'avviso
  new ResizeObserver(() => { document.body.style.paddingBottom = `${box.offsetHeight + 24}px`; }).observe(box);
}
