// Video del sito (site/video/): il programma vero, cioè la demo di dist-demo/ con i pazienti
// inventati, usato da un cursore disegnato sopra la pagina. Da rifare quando l'interfaccia cambia.
//
//   npx playwright install chromium ffmpeg   (una volta)
//   npm run videos                           (tutti)
//   npm run videos -- agenda filtri          (solo alcuni; serve già dist-demo/)
//   npm run videos -- agenda-vicino          (solo la ripresa per il telefono)
//
// Ogni scena si gira due volte: intera, e "-vicino", quadrata e ravvicinata sul cursore, perché
// sullo schermo di un telefono i testi si leggano.
//
// Ogni fotogramma è uno screenshot: niente scatti, e l'ingrandimento resta nitido perché la
// pagina viene ridisegnata più grande invece di allargare l'immagine.
// CHROMIUM_PATH e FFMPEG_PATH, se servono, indicano i due eseguibili.

import { chromium } from "@playwright/test";
import nacl from "tweetnacl";
import { spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(fileURLToPath(new URL("..", import.meta.url)));
const out = join(root, "site", "video");
const PORT = 1438;
const URL_ = `http://localhost:${PORT}/`;
const PASSWORD = "password"; // vedi src/demo.ts
const FPS = 25;
const W = 1040;
const H = 720;
const NEAR = 500; // lato della ripresa ravvicinata, in pixel della pagina
const NEAR_OUT = 720; // e del suo video

function ffmpegPath() {
  if (process.env.FFMPEG_PATH) return process.env.FFMPEG_PATH;
  const cache = process.env.PLAYWRIGHT_BROWSERS_PATH ?? {
    darwin: join(homedir(), "Library", "Caches", "ms-playwright"),
    win32: join(process.env.LOCALAPPDATA ?? "", "ms-playwright"),
  }[process.platform] ?? join(homedir(), ".cache", "ms-playwright");
  const dir = existsSync(cache) && readdirSync(cache).filter((d) => d.startsWith("ffmpeg-")).sort().at(-1);
  const exe = { darwin: "ffmpeg-mac", win32: "ffmpeg-win64.exe" }[process.platform] ?? "ffmpeg-linux";
  if (!dir) throw new Error("Manca ffmpeg: npx playwright install ffmpeg");
  return join(cache, dir, exe);
}

/** La foto "scattata": le due arcate chiuse, come nelle foto cliniche. È disegnata, nessun paziente. */
const PHOTO = (() => {
  // [distanza del centro dalla linea mediana, larghezza, altezza, spostamento in basso, ombra]
  const upper = [[112, 222, 300, 0, 0], [306, 172, 262, 8, 0.04], [477, 178, 292, -4, 0.12], [634, 146, 236, -4, 0.28], [768, 136, 210, -10, 0.45]];
  const lower = [[74, 146, 250, 0, 0.1], [224, 154, 254, 0, 0.12], [387, 172, 272, -8, 0.2], [548, 152, 230, 0, 0.36], [692, 142, 210, 6, 0.52]];
  const tooth = (cx, w, h, y, up, shade) => {
    const [l, r] = [cx - w / 2, cx + w / 2];
    const Y = (k) => (up ? y - h * (1 - k) : y + h * (1 - k)); // k = 0 alla gengiva, 1 al margine
    const d = `M${l + w * 0.13} ${Y(0.16)}C${l + w * 0.24} ${Y(-0.05)} ${r - w * 0.24} ${Y(-0.05)} ${r - w * 0.13} ${Y(0.16)}C${r - w * 0.03} ${Y(0.42)} ${r + 1} ${Y(0.6)} ${r - 1} ${Y(0.86)}Q${r - w * 0.03} ${Y(1)} ${r - w * 0.17} ${Y(1)}L${l + w * 0.17} ${Y(1)}Q${l + w * 0.03} ${Y(1)} ${l + 1} ${Y(0.86)}C${l - 1} ${Y(0.6)} ${l + w * 0.03} ${Y(0.42)} ${l + w * 0.13} ${Y(0.16)}Z`;
    return `<path d="${d}" fill="#7d3334" opacity=".55" filter="url(#s8)" transform="translate(0 ${up ? -5 : 5})"/><path d="${d}" fill="url(#${up ? "u" : "w"})"/><path d="${d}" fill="url(#e)"/><path d="${d}" fill="#2a1210" opacity="${shade}"/>
      <ellipse cx="${cx - w * 0.16}" cy="${Y(0.46)}" rx="${w * 0.055}" ry="${h * 0.13}" fill="#fff" opacity="${0.75 - shade}" filter="url(#s8)"/><ellipse cx="${cx + w * 0.2}" cy="${Y(0.6)}" rx="${w * 0.04}" ry="${h * 0.09}" fill="#fff" opacity="${0.4 - shade / 2}" filter="url(#s8)"/>`;
  };
  const row = (list, y, up) => [...list].reverse().flatMap(([x, w, h, dy, shade]) => [665 - x, 665 + x].map((cx) => tooth(cx, w, h, y + dy, up, shade))).join("");
  const stops = '<stop offset="0" stop-color="#cfae80"/><stop offset=".25" stop-color="#e6d3ae"/><stop offset=".7" stop-color="#eee3cb"/><stop offset="1" stop-color="#cdd0cf"/>';
  return `<svg xmlns="http://www.w3.org/2000/svg" width="1330" height="1000" viewBox="0 0 1330 1000"><defs>
    <linearGradient id="u" x1="0" y1="0" x2="0" y2="1">${stops}</linearGradient><linearGradient id="w" x1="0" y1="1" x2="0" y2="0">${stops}</linearGradient>
    <linearGradient id="e"><stop offset="0" stop-color="#6d4a30" stop-opacity=".5"/><stop offset=".16" stop-color="#6d4a30" stop-opacity="0"/><stop offset=".84" stop-color="#6d4a30" stop-opacity="0"/><stop offset="1" stop-color="#6d4a30" stop-opacity=".5"/></linearGradient>
    <linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#8f3439"/><stop offset=".22" stop-color="#c8696b"/><stop offset=".5" stop-color="#d98482"/><stop offset=".8" stop-color="#c8696b"/><stop offset="1" stop-color="#8a3238"/></linearGradient>
    <radialGradient id="v" r=".68"><stop offset=".5" stop-color="#120305" stop-opacity="0"/><stop offset="1" stop-color="#120305" stop-opacity=".78"/></radialGradient>
    <filter id="s8" x="-60%" y="-30%" width="220%" height="160%"><feGaussianBlur stdDeviation="7"/></filter><filter id="s1"><feGaussianBlur stdDeviation="1.3"/></filter>
    <filter id="t"><feTurbulence type="fractalNoise" baseFrequency=".012 .03" numOctaves="4" seed="4"/><feColorMatrix values="0 0 0 0 .45  0 0 0 0 .08  0 0 0 0 .1  0 0 0 1.5 -.62"/></filter>
    <filter id="n"><feTurbulence type="fractalNoise" baseFrequency=".8" numOctaves="2"/><feColorMatrix values="0 0 0 0 .5  0 0 0 0 .5  0 0 0 0 .5  0 0 0 .5 -.12"/></filter></defs>
    <rect width="1330" height="1000" fill="url(#g)"/><rect width="1330" height="1000" filter="url(#t)" opacity=".5"/>
    <path d="M-20 520Q665 575 1350 520V600Q665 640 -20 600Z" fill="#1d0709" filter="url(#s8)"/>
    <g filter="url(#s1)">${row(lower, 556, false)}<path d="M-20 540Q665 580 1350 540V566Q665 606 -20 566Z" fill="#1d0709" opacity=".6" filter="url(#s8)"/>${row(upper, 585, true)}</g>
    <rect width="1330" height="1000" fill="url(#v)"/><rect width="1330" height="1000" filter="url(#n)" opacity=".16"/></svg>`;
})();

/**
 * Il telefono della scena: la pagina vera (src-tauri/src/phone) in una finestra a parte, con un
 * computer finto che le risponde. Ha un orologio suo: mentre lavora, il programma aspetta.
 */
class Phone {
  static W = 352;
  static H = 690;

  static async open(browser, patient) {
    const context = await browser.newContext({ viewport: { width: Phone.W, height: Phone.H }, deviceScaleFactor: 2, hasTouch: true, locale: "it-IT", colorScheme: "light" });
    const page = await context.newPage();
    const phone = new Phone();
    const received = new Promise((r) => (phone.answer = r));
    const source = (f) => readFileSync(join(root, "src-tauri", "src", "phone", f), "utf8");
    const key = new Uint8Array(32).fill(7);
    const files = { "/": ["text/html", "page.html"], "/app.js": ["text/javascript", "app.js"], "/nacl.js": ["text/javascript", "nacl-fast.min.js"] };
    // nulla esce in rete: ogni richiesta della pagina trova risposta qui
    await context.route("**/*", async (route) => {
      const { pathname } = new URL(route.request().url());
      if (files[pathname]) return route.fulfill({ contentType: `${files[pathname][0]}; charset=utf-8`, body: source(files[pathname][1]) });
      if (pathname === "/abbina") return route.fulfill({ body: "{}" });
      if (pathname === "/attesa") return; // resta aperta finché dura il collegamento
      if (pathname === "/paziente") {
        const nonce = nacl.randomBytes(24);
        const box = nacl.secretbox(Uint8Array.from(Buffer.from(JSON.stringify({ patient, agenda: true }))), nonce, key);
        return route.fulfill({ body: Buffer.concat([nonce, box]) });
      }
      if (pathname === "/file") {
        await received;
        return route.fulfill({ json: { received: 1, category: "Foto" } });
      }
      return route.fulfill({ status: 404, body: "" });
    });
    await page.clock.install({ time: when });
    await page.goto(`http://192.168.1.50:53817/#t=${"0a".repeat(16)}&k=${"07".repeat(32)}`);
    await page.getByRole("heading", { name: patient.name }).waitFor();
    await page.clock.pauseAt(new Date(when.getTime() + 60_000));
    await page.evaluate((svg) => {
      const add = (id, css, html = "") => {
        const e = document.createElement("div");
        e.id = id;
        e.setAttribute("aria-hidden", "true");
        e.style.cssText = `position:fixed;pointer-events:none;${css}`;
        e.innerHTML = html;
        document.body.append(e);
      };
      // la fotocamera è quella del telefono, non fa parte della pagina
      add("rec-camera", "inset:0;background:#000;visibility:hidden", `<img style="position:absolute;top:96px;width:100%;height:440px;object-fit:cover" src="data:image/svg+xml,${encodeURIComponent(svg)}">
        <i style="position:absolute;bottom:52px;left:50%;width:68px;height:68px;margin-left:-34px;border-radius:50%;background:#fff;box-shadow:0 0 0 4px #000,0 0 0 7px #fff"></i>`);
      add("rec-flash", "inset:0;background:#fff;opacity:0");
      add("rec-touch", "width:52px;height:52px;margin:-26px;border-radius:50%;background:rgba(79,70,229,.35);border:2px solid #4F46E5;box-sizing:border-box;opacity:0");
    }, PHOTO);
    return Object.assign(phone, { page, context, cdp: await context.newCDPSession(page) });
  }

  async shot() {
    await this.page.clock.runFor(1000 / FPS);
    return (await this.cdp.send("Page.captureScreenshot", { format: "jpeg", quality: 94 })).data;
  }

  set(id, css) {
    return this.page.evaluate(([i, c]) => Object.assign(document.getElementById(i).style, c), [id, css]);
  }

  /** Il dito: un cerchio che compare, preme e sparisce. */
  async tap(take, { x, y }) {
    for (const [i, o] of [0.35, 0.7, 1, 1, 0.6].entries()) {
      await this.set("rec-touch", { left: `${x}px`, top: `${y}px`, opacity: o, transform: `scale(${1.35 - Math.min(i, 2) * 0.17})` });
      await take.frame();
    }
    await this.set("rec-touch", { opacity: 0 });
  }

  async tapOn(take, locator) {
    const b = await locator.boundingBox();
    await this.tap(take, { x: b.x + b.width / 2, y: b.y + b.height / 2 });
  }
}

const ease = (t) => (t < 0.5 ? 4 * t ** 3 : 1 - (-2 * t + 2) ** 3 / 2);
const lerp = (a, b, t) => a + (b - a) * t;

/** Regista di una scena: muove il cursore e l'inquadratura, un fotogramma alla volta. */
class Take {
  constructor(page, cdp, encoder, scale, near) {
    Object.assign(this, { page, cdp, encoder, scale, near, frames: 0 });
    this.mouse = { x: W * 0.62, y: H * 0.72 };
    this.cam = { x: 0, y: 0, z: 1 };
    this.focus = { x: NEAR / 2, y: H / 2 }; // da vicino si parte da sinistra, dove sono i titoli
    this.eye = { ...this.focus, side: NEAR }; // centro e lato della ripresa ravvicinata
    this.goal = { ...this.eye };
  }

  /** Ripresa ravvicinata: segue il cursore, ma solo quando si allontana dal centro. */
  square() {
    const { eye, goal } = this;
    if (this.phone) Object.assign(goal, { x: W - 28 - 9 - Phone.W / 2, y: H / 2, side: 640 });
    else {
      goal.side = NEAR;
      const from = this.focus ?? this.mouse;
      const slack = this.focus ? 0 : NEAR * 0.2;
      for (const k of ["x", "y"]) if (Math.abs(from[k] - goal[k]) > slack) goal[k] = from[k] - Math.sign(from[k] - goal[k]) * slack;
    }
    for (const k of ["x", "y", "side"]) eye[k] += (goal[k] - eye[k]) * 0.1;
    const at = (v, max) => Math.min(Math.max(v - eye.side / 2, 0), max - eye.side);
    return { x: at(eye.x, W), y: at(eye.y, H), width: eye.side, height: eye.side, scale: NEAR_OUT / eye.side };
  }

  async frame() {
    if (this.phone) {
      const data = await this.phone.shot();
      await this.page.evaluate(async ([src, x]) => {
        const img = document.querySelector("#rec-phone img");
        img.src = `data:image/jpeg;base64,${src}`;
        await img.decode();
        img.parentElement.style.transform = `translateX(${x}px)`;
      }, [data, this.slide]);
    } else await this.page.clock.runFor(1000 / FPS); // il tempo dell'app va con quello del video
    const { x, y, z } = this.cam;
    const scrollY = await this.page.evaluate(([mx, my]) => {
      const c = document.getElementById("rec-cursor");
      c.style.transform = `translate(${mx}px, ${my}px)`;
      return window.scrollY;
    }, [this.mouse.x, this.mouse.y]);
    const clip = this.near ? this.square() : { x, y, width: W / z, height: H / z, scale: z * this.scale };
    const { data } = await this.cdp.send("Page.captureScreenshot", { format: "jpeg", quality: 96, clip: { ...clip, y: clip.y + scrollY } });
    this.last = Buffer.from(data, "base64");
    if (!this.encoder.stdin.write(this.last)) await Promise.race([once(this.encoder.stdin, "drain"), this.encoder.closed]);
    this.frames++;
  }

  async hold(seconds) {
    for (let i = 0; i < Math.round(seconds * FPS); i++) await this.frame();
  }

  /** Aspetta che compaia qualcosa, continuando a riprendere (al massimo `max` secondi di video). */
  async until(locator, max = 4) {
    for (let i = 0; i < max * FPS; i++) {
      if (await locator.isVisible()) return;
      await this.frame();
    }
    await locator.waitFor();
  }

  async center(where) {
    if (typeof where.boundingBox !== "function") return where;
    const b = await where.boundingBox();
    return { x: b.x + b.width / 2, y: b.y + b.height / 2 };
  }

  /** Inquadratura centrata su un elemento (o su un punto), ingrandita `z` volte. */
  async target(where, z) {
    const c = await this.center(where);
    const clamp = (v, max) => Math.min(Math.max(v, 0), max);
    return { x: clamp(c.x - W / z / 2, W - W / z), y: clamp(c.y - H / z / 2, H - H / z), z };
  }

  async animate(seconds, step) {
    const n = Math.max(1, Math.round(seconds * FPS));
    for (let i = 1; i <= n; i++) {
      await step(ease(i / n));
      await this.frame();
    }
  }

  async zoom(where, z, seconds = 0.9) {
    if (this.near) this.focus = z > 1 ? await this.center(where) : null; // fino al prossimo movimento
    const from = { ...this.cam };
    const to = await this.target(where, z);
    await this.animate(seconds, (t) => {
      this.cam = { x: lerp(from.x, to.x, t), y: lerp(from.y, to.y, t), z: lerp(from.z, to.z, t) };
    });
  }

  wide(seconds = 0.9) { return this.zoom({ x: W / 2, y: H / 2 }, 1, seconds); }

  async move(where, { dx = 0, dy = 0 } = {}) {
    this.focus = null;
    const c = await this.center(where);
    const to = { x: c.x + dx, y: c.y + dy };
    const from = { ...this.mouse };
    const dist = Math.hypot(to.x - from.x, to.y - from.y);
    const bow = Math.min(40, dist * 0.12); // la mano non va mai in linea retta
    await this.animate(Math.min(0.95, 0.35 + dist / 1100), async (t) => {
      const s = Math.sin(Math.PI * t) * bow;
      this.mouse = { x: lerp(from.x, to.x, t) + (s * (to.y - from.y)) / (dist || 1), y: lerp(from.y, to.y, t) - (s * (to.x - from.x)) / (dist || 1) };
      await this.page.mouse.move(this.mouse.x, this.mouse.y);
    });
  }

  async click(locator, opts) {
    await this.move(locator, opts);
    await this.hold(0.12);
    await this.page.evaluate(() => window.recPress(true));
    await this.page.mouse.down();
    await this.hold(0.1);
    await this.page.mouse.up();
    // una finestra modale appena aperta coprirebbe il cursore: lo si riporta in cima
    await this.page.evaluate(() => window.recPress(false));
    await this.hold(0.45);
  }

  /** Trascina dal punto in cui si trova il cursore. */
  async drag(dx, dy) {
    await this.page.evaluate(() => window.recPress(true));
    await this.page.mouse.down();
    await this.move({ x: this.mouse.x + dx, y: this.mouse.y + dy });
    await this.page.mouse.up();
    await this.page.evaluate(() => window.recPress(false));
    await this.hold(0.3);
  }

  /** Solo da vicino: inquadra il risultato, che può essere lontano dal cursore. */
  async look(where) {
    if (!this.near) return;
    const c = await this.center(where);
    const b = await where.boundingBox?.();
    this.focus = b ? { x: b.x + NEAR / 2 - 28, y: c.y } : c; // un testo si legge dall'inizio
  }

  async type(text) {
    // da vicino si deve leggere il campo dall'inizio
    if (this.near) this.focus = await this.page.evaluate((side) => {
      const b = document.activeElement.getBoundingClientRect();
      return { x: b.left + side / 2 - 28, y: b.top + 60 };
    }, NEAR);
    for (const [i, ch] of [...text].entries()) {
      await this.page.keyboard.type(ch);
      await this.hold(i % 4 === 3 ? 0.12 : 0.08);
    }
  }

  /** Il telefono entra da destra; finché è in scena va avanti il suo tempo, non quello dell'app. */
  async phoneIn(phone) {
    await this.page.evaluate(([w, h]) => {
      const c = document.createElement("div");
      c.id = "rec-phone";
      c.popover = "manual";
      c.setAttribute("aria-hidden", "true");
      c.style.cssText = `position:fixed;inset:16px 28px auto auto;margin:0;padding:0;box-sizing:content-box;width:${w}px;height:${h}px;border:9px solid #17123d;border-bottom-width:0;border-radius:40px 40px 0 0;overflow:hidden;background:#17123d;box-shadow:0 0 0 2px #5a5285,0 24px 60px rgba(20,16,60,.5);pointer-events:none`;
      c.innerHTML = '<img alt="" style="display:block;width:100%;height:100%">';
      document.body.append(c);
      c.showPopover();
    }, [Phone.W, Phone.H]);
    this.phone = phone;
    await this.animate(0.7, (t) => { this.slide = lerp(460, 0, t); });
  }

  async phoneOut() {
    await this.animate(0.6, (t) => { this.slide = lerp(0, 460, t); });
    this.phone = null;
    await this.page.evaluate(() => document.getElementById("rec-phone").remove());
  }

  async scroll(dy, seconds = 0.8) {
    const from = await this.page.evaluate(() => window.scrollY);
    await this.animate(seconds, (t) => this.page.evaluate((y) => window.scrollTo({ top: y, behavior: "instant" }), from + dy * t));
  }
}

const button = (p, name) => p.getByRole("button", { name, exact: typeof name === "string" });
const tab = (p, name) => p.getByRole("tab", { name });

/** Apre la scheda di Rossi Mario senza riprendere: serve alle scene che partono da lì. */
async function openRossi(p) {
  await button(p, "Pazienti").click();
  await p.keyboard.press("Control+f");
  await p.keyboard.type("rossi m");
  await p.getByRole("option", { name: /Rossi Mario/ }).first().waitFor();
  await p.keyboard.press("Enter");
  await tab(p, "Panoramica").waitFor();
}

const SCENES = {
  // Apertura del sito: dalla ricerca alla visita scritta nel diario
  visita: {
    scale: 1.5,
    async run(t, p) {
      await t.hold(0.9);
      await t.click(button(p, /Cerca un paziente/));
      await t.zoom({ x: 420, y: 230 }, 1.35, 0.7);
      await t.type("rossi m");
      const hit = p.getByRole("option", { name: /Rossi Mario/ }).first();
      await t.until(hit);
      await t.hold(0.4);
      await t.click(hit);
      await t.wide(0.7);
      await t.hold(0.7);
      await t.click(tab(p, "Diario clinico"));
      await t.click(button(p, "Registra una visita"));
      await t.scroll(330);
      await t.click(p.getByLabel(/^Motivo/), { dx: -250 });
      await t.zoom({ x: 420, y: 330 }, 1.3, 0.7);
      await t.type("Otturazione 46");
      await t.click(p.getByLabel(/^Note della visita/), { dx: -200 });
      await t.type("Composito sul 46, occlusione controllata.");
      await t.wide(0.7);
      const save = button(p, "Aggiungi al diario");
      const b = await save.boundingBox();
      if (b.y > H - 90) await t.scroll(b.y - H + 170, 0.6);
      await t.click(save);
      await t.look(p.getByText("Composito sul 46, occlusione controllata.").last());
      await t.hold(2);
    },
  },

  agenda: {
    async setup(p) { await button(p, "Agenda").click(); await p.getByRole("region", { name: "Pomeriggio" }).waitFor(); },
    async run(t, p) {
      await t.hold(0.7);
      await t.click(button(p, /^Libero 14:00/));
      await t.zoom({ x: W / 2, y: 330 }, 1.25, 0.7);
      await t.click(p.getByRole("textbox", { name: "Paziente", exact: true }), { dx: -120 });
      await t.type("ferr");
      const hit = p.locator("dialog[open]").getByText(/Ferrara Stefano/).first();
      await t.until(hit);
      await t.hold(0.3);
      await t.click(hit);
      await t.click(p.getByLabel(/^Motivo/), { dx: -120 });
      await t.type("Devitalizzazione 36");
      await t.wide(0.7);
      await t.click(button(p, "Fissa appuntamento"));
      await t.hold(0.6);
      await t.zoom({ x: 770, y: 400 }, 1.35, 0.8);
      await t.hold(1.8);
    },
  },

  // Un'endorale (disegnata, src/api/demoXray.ts): zoom sull'apice, negativo, contrasto
  radiografie: {
    async setup(p) {
      await openRossi(p);
      await tab(p, /^Documenti/).click();
      await p.getByText("Endorale 36.png").waitFor();
      const b = await p.getByText("Endorale 36.png").boundingBox();
      await p.evaluate((y) => window.scrollTo({ top: y, behavior: "instant" }), b.y - 360);
    },
    async run(t, p) {
      await t.hold(0.6);
      await t.click(p.getByText("Endorale 36.png"));
      const image = p.locator(".image-stage img");
      await t.until(image);
      await t.hold(0.7);
      const plus = button(p, "Ingrandisci");
      await t.click(plus);
      await t.click(plus);
      await t.move({ x: 430, y: 520 });
      await t.drag(80, -110);
      await t.look({ x: 400, y: 500 });
      await t.hold(0.7);
      const negative = button(p, "Negativo");
      await t.click(negative);
      await t.hold(1);
      await t.click(negative);
      const slider = p.getByLabel("Contrasto");
      const { width } = await slider.boundingBox();
      await t.move(slider, { dx: -width / 4 });
      await t.drag(width * 0.3, 0);
      await t.move({ x: 500, y: 520 });
      await t.look({ x: 400, y: 500 });
      await t.hold(1.6);
    },
  },

  odontogramma: {
    async setup(p) {
      await openRossi(p);
      await tab(p, "Odontogramma").click();
      await p.evaluate(() => window.scrollTo({ top: 330, behavior: "instant" }));
    },
    async run(t, p) {
      await t.hold(0.7);
      await t.click(button(p, /^Dente 24/));
      await t.hold(0.3);
      const carie = p.getByRole("checkbox", { name: "Carie" });
      const b = await carie.boundingBox();
      if (b.y > H - 80) await t.scroll(b.y - H + 220, 0.6);
      await t.click(carie);
      await t.hold(0.5);
      await t.click(button(p, /^Dente 46/));
      await t.click(p.getByRole("checkbox", { name: "Carie" }));
      await t.click(p.getByRole("checkbox", { name: "Otturazione" }));
      await t.hold(0.5);
      await t.scroll(-(await p.evaluate(() => scrollY)), 0.8);
      await t.zoom({ x: 0, y: 300 }, 1.4, 0.8);
      await t.hold(1.8);
    },
  },

  filtri: {
    scale: 1.5,
    async setup(p) {
      await button(p, "Pazienti").click();
      await button(p, /^Filtri/).waitFor();
      await button(p, /^Filtri/).evaluate((e) => window.scrollTo({ top: e.getBoundingClientRect().top + scrollY - 130, behavior: "instant" }));
    },
    async run(t, p) {
      await t.hold(0.6);
      await t.click(button(p, /^Filtri/));
      await t.click(button(p, "6 mesi"));
      await t.hold(0.6);
      await t.click(tab(p, /^Denti e cure/));
      await t.click(button(p, "Denti da curare"));
      await t.hold(0.7);
      await t.look({ x: NEAR / 2, y: H });
      await t.scroll(300);
      await t.hold(2);
    },
  },

  // Il telefono si collega, scatta e invia; la foto compare tra i documenti e si apre
  telefono: {
    scale: 1.5,
    async setup(p, browser) {
      // la demo mostra un disegno al posto di ogni immagine: qui la foto è quella del telefono
      await p.evaluate(async (svg) => {
        const img = new Image();
        img.src = `data:image/svg+xml,${encodeURIComponent(svg)}`;
        await img.decode();
        const real = HTMLCanvasElement.prototype.toBlob;
        HTMLCanvasElement.prototype.toBlob = function (...a) {
          if (this.width === 1600 && this.height === 900) {
            this.width = 1330;
            this.height = 1000;
            this.getContext("2d").drawImage(img, 0, 0);
          }
          return real.apply(this, a);
        };
      }, PHOTO);
      await openRossi(p);
      await tab(p, /^Documenti/).click();
      await p.getByText("Panoramica 2024.jpg").waitFor();
      await p.evaluate(() => window.scrollTo({ top: 0, behavior: "instant" }));
      return Phone.open(browser, { id: "p1", name: "Rossi Mario", birthDate: "1958-03-14", allergies: "Penicillina" });
    },
    async run(t, p, phone) {
      await t.hold(0.4);
      await t.click(button(p, "Collega telefono"));
      const qr = p.getByRole("img", { name: /Codice da inquadrare/ });
      await t.until(qr);
      await t.look(qr);
      await t.until(p.getByRole("heading", { name: "Telefono connesso" }), 8);
      await t.hold(0.3);
      const m = phone.page;
      await t.phoneIn(phone);
      await t.hold(0.7);
      await phone.tapOn(t, m.getByText("Scatta foto"));
      await phone.set("rec-camera", { visibility: "visible" });
      await t.hold(0.8);
      await phone.tap(t, { x: Phone.W / 2, y: Phone.H - 86 });
      const jpeg = await p.evaluate(async (svg) => {
        const img = new Image();
        img.src = `data:image/svg+xml,${encodeURIComponent(svg)}`;
        await img.decode();
        const c = Object.assign(document.createElement("canvas"), { width: 1330, height: 1000 });
        c.getContext("2d").drawImage(img, 0, 0);
        return c.toDataURL("image/jpeg", 0.92).split(",")[1];
      }, PHOTO);
      await m.locator("#take").setInputFiles({ name: "foto.jpg", mimeType: "image/jpeg", buffer: Buffer.from(jpeg, "base64") });
      await phone.set("rec-camera", { visibility: "hidden" });
      await t.animate(0.3, (k) => phone.set("rec-flash", { opacity: 1 - k }));
      await t.hold(0.6);
      await t.animate(0.5, (k) => m.evaluate((y) => window.scrollTo(0, y), 190 * k));
      await t.hold(0.4);
      const send = m.getByRole("button", { name: "Invia", exact: true });
      await phone.tapOn(t, send);
      await send.click();
      await m.evaluate(() => document.getElementById("log").scrollIntoView({ block: "center" }));
      await t.until(m.getByText(/invio…/));
      await t.hold(0.7);
      phone.answer();
      await t.until(m.getByText(/salvato in Foto/));
      await t.hold(1.2);
      await t.phoneOut();
      await t.click(p.locator("dialog[open]").getByRole("button", { name: "Chiudi", exact: true }));
      const photo = p.getByText(/Foto dal telefono/).first();
      await t.until(photo, 4);
      await t.look(photo);
      const b = await photo.boundingBox();
      if (b.y > H - 160) await t.scroll(b.y - H / 2, 0.7);
      await t.hold(0.4);
      await t.click(photo);
      await t.hold(2.6);
    },
  },
};

const only = process.argv.slice(2);
const names = Object.keys(SCENES).flatMap((n) => [n, `${n}-vicino`].filter((v) => !only.length || only.includes(n) || only.includes(v)));
if (!names.length) throw new Error(`Scene disponibili: ${Object.keys(SCENES).join(", ")}`);
mkdirSync(out, { recursive: true });
if (await fetch(URL_).then(() => true, () => false)) throw new Error(`La porta ${PORT} è già occupata: chiudi il server che la usa e riprova`);

const server = spawn(process.execPath, [join(root, "node_modules", "vite", "bin", "vite.js"), "preview", "--mode", "demo", "--outDir", "../dist-demo", "--port", String(PORT), "--strictPort"], { cwd: root, stdio: ["ignore", "ignore", "inherit"] });

// un mercoledì a metà mattina, come nelle schermate (screenshots.mjs)
const when = new Date();
when.setDate(when.getDate() - ((when.getDay() + 4) % 7));
when.setHours(11, 5, 0, 0);

async function record(browser, name) {
  const near = name.endsWith("-vicino");
  const { setup, run, scale = 1.2 } = SCENES[name.replace("-vicino", "")];
  const page = await browser.newPage({ viewport: { width: W, height: H }, locale: "it-IT" });
  page.setDefaultTimeout(8000);
  try {
    await page.clock.install({ time: when });
    await page.goto(`${URL_}?aggiornato`);
    await page.addStyleTag({ content: "#demo-banner, .demo-note { display: none !important; } ::-webkit-scrollbar { display: none; }" });
    await page.getByLabel("Password").fill(PASSWORD);
    await page.getByLabel("Password").press("Enter");
    await page.getByRole("heading", { level: 1, name: /^Buon/ }).waitFor();
    const extra = await setup?.(page, browser);
    await page.waitForTimeout(500);
    await page.clock.pauseAt(new Date(when.getTime() + 60_000));
    await page.evaluate(() => {
      const c = document.createElement("div");
      c.id = "rec-cursor";
      c.popover = "manual";
      c.setAttribute("aria-hidden", "true");
      c.style.cssText = "position:fixed;inset:0 auto auto 0;margin:0;padding:0;border:0;background:none;overflow:visible;width:0;height:0;pointer-events:none";
      c.innerHTML = `<i style="position:absolute;left:-22px;top:-22px;width:44px;height:44px;border-radius:50%;background:rgba(79,70,229,.28);border:2px solid #4F46E5;box-sizing:border-box;opacity:0"></i>
        <svg width="30" height="38" viewBox="0 0 30 38" style="position:absolute;left:-3px;top:-3px;filter:drop-shadow(0 3px 4px rgba(20,16,60,.35))"><path d="M3 3v26.5l6.6-6 4.4 10.6 5-2.1-4.4-10.3h9z" fill="#17123d" stroke="#fff" stroke-width="2.4" stroke-linejoin="round"/></svg>`;
      document.body.append(c);
      c.showPopover();
      window.recPress = (down) => {
        c.hidePopover();
        c.showPopover();
        c.firstElementChild.style.opacity = down ? "1" : "0";
      };
    });
    const encoder = spawn(ffmpegPath(), ["-loglevel", "error", "-y", "-f", "image2pipe", "-c:v", "mjpeg", "-r", String(FPS), "-i", "pipe:0",
      "-c:v", "libvpx", "-pix_fmt", "yuv420p", "-b:v", near ? "600k" : scale > 1.2 ? "1100k" : "900k", "-qmin", "4", "-qmax", "34", "-crf", "10", "-deadline", "good", "-cpu-used", "4", "-threads", "4", "-g", "250", "-an", join(out, `${name}.webm`)],
      { stdio: ["pipe", "inherit", "inherit"] });
    const done = new Promise((ok, ko) => encoder.on("close", (c) => (c ? ko(new Error(`ffmpeg: ${c}`)) : ok())).on("error", ko));
    encoder.closed = done.catch(() => {}); // letto sotto, dopo la scena
    encoder.stdin.on("error", () => {}); // il motivo vero lo dice ffmpeg
    const take = new Take(page, await page.context().newCDPSession(page), encoder, scale, near);
    try {
      await run(take, page, extra);
    } finally {
      encoder.stdin.end();
      await done;
    }
    // la copertina è l'ultimo fotogramma: mostra il risultato anche dove il video non parte
    writeFileSync(join(out, `${name}.jpg`), take.last);
    console.log(`  ${name}: ${(take.frames / FPS).toFixed(1)} s`);
  } finally {
    await page.close();
  }
}

try {
  for (let i = 0; ; i++) {
    if (await fetch(URL_).then((r) => r.ok, () => false)) break;
    if (server.exitCode !== null) throw new Error("Il server della demo non è partito: il motivo è qui sopra");
    if (i > 60) throw new Error("Il server della demo non risponde");
    await new Promise((r) => setTimeout(r, 500));
  }
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || undefined });
  try {
    const queue = [...names]; // quattro alla volta
    await Promise.all(Array.from({ length: 4 }, async () => {
      for (let n; (n = queue.shift());) await record(browser, n).catch((e) => { console.error(`${n}: ${e.message}`); process.exitCode = 1; });
    }));
  } finally {
    await browser.close();
  }
} finally {
  if (process.platform === "win32" && server.pid) spawnSync("taskkill", ["/pid", String(server.pid), "/t", "/f"], { stdio: "ignore" });
  else server.kill();
}
