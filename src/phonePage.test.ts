// La pagina del telefono (`src-tauri/src/phone/page.html` e `app.js`) con un computer finto:
// segue la scheda aperta sul PC, ma non manda mai qualcosa alla scheda sbagliata.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import nacl from "tweetnacl";
import app from "../src-tauri/src/phone/app.js?raw";
import page from "../src-tauri/src/phone/page.html?raw";

type Target = { id: string; name: string; birthDate: string; allergies: string } | null;
const ROSSI = { id: "p1", name: "Rossi Mario", birthDate: "1958-03-14", allergies: "" };
const BIANCHI = { id: "p2", name: "Bianchi Anna", birthDate: "1971-07-01", allergies: "" };

const KEY = new Uint8Array(32).fill(7);
const TOKEN = "0a".repeat(16);
const LINK = `#t=${TOKEN}&k=${"07".repeat(32)}`;
const hex = (b: Uint8Array) => Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");
const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const CARD = { lastName: "Rossi", firstName: "Mario", birthDate: "1958-03-14", phone: "", email: "", address: "", allergies: "", conditions: "", medications: "", clinicalNotes: "", contactsVersion: null as string | null, anamnesisVersion: null as string | null };

/** Codice di accesso del telefono abbinato. */
let phone: string | null;
let open: Target;
let down: boolean;
/** La scheda com'è adesso sul computer. */
let card: typeof CARD;
let sent: { path: string; patient: string; request?: { op: string } & Record<string, unknown> }[];
let confirmAnswer: boolean;
let agenda: boolean;
let listeners: Parameters<typeof document.addEventListener>[];

function reply(json: unknown): Response {
  const nonce = nacl.randomBytes(24);
  const box = nacl.secretbox(Uint8Array.from(new TextEncoder().encode(JSON.stringify(json))), nonce, KEY);
  return new Response(Uint8Array.from([...nonce, ...box]));
}

async function computer(path: string, init: { body: Uint8Array; headers: Record<string, string> }): Promise<Response> {
  if (down) throw new TypeError("rete");
  const plain = nacl.secretbox.open(init.body.subarray(24), init.body.subarray(0, 24), KEY)!;
  if (path === "/abbina") {
    const access = hex(plain.subarray(16));
    if (phone === null && hex(plain.subarray(0, 16)) === TOKEN) phone = access;
    return phone === access ? new Response("{}") : new Response("Collegamento non valido", { status: 403 });
  }
  if (init.headers["X-Accesso"] !== phone) return new Response("Collegamento non valido", { status: 403 });
  if (path === "/paziente") return reply({ patient: open, agenda });
  if (path === "/scheda") {
    const { patientId, request } = JSON.parse(new TextDecoder().decode(plain));
    sent.push({ path, patient: patientId, request });
    if (request.op === "day") return reply({ busy: [[540, 570], [600, 660]] });
    // come `phone_record` in Rust: si salva solo partendo dalla versione di adesso
    if (request.op === "contacts" || request.op === "anamnesis") {
      const { op, base, ...fields } = request;
      const version = `${op as "contacts" | "anamnesis"}Version` as const;
      if (base !== card[version]) return reply({ ...card, conflict: true });
      card = { ...card, ...fields, [version]: `${base}+` };
    }
    return reply({ ...card, conflict: false });
  }
  const idLength = plain[1];
  sent.push({ path, patient: new TextDecoder().decode(plain.subarray(2, 2 + idLength)) });
  return new Response(JSON.stringify({ received: 1, category: "Altro" }));
}

const tick = (ms = 2600) => vi.advanceTimersByTimeAsync(ms);
function type(id: string, text: string) {
  $(id).focus();
  $<HTMLInputElement>(id).value = text;
}
function pick(id: string, file: File) {
  Object.defineProperty($(id), "files", { value: [file], configurable: true });
  $(id).dispatchEvent(new Event("change"));
}

/** Apre la pagina da capo, come un browser riaperto. */
async function openPage(hash: string) {
  vi.clearAllTimers();
  history.replaceState(null, "", `/${hash}`);
  document.body.innerHTML = /<body>([\s\S]*)<\/body>/.exec(page)![1];
  new Function(app)();
  await tick(10);
}

beforeEach(async () => {
  vi.useFakeTimers();
  open = ROSSI;
  card = { ...CARD };
  down = false;
  sent = [];
  confirmAnswer = true;
  agenda = true;
  vi.stubGlobal("fetch", vi.fn(computer));
  vi.stubGlobal("nacl", nacl);
  // in jsdom TextEncoder dà l'Uint8Array di Node, che tweetnacl non riconosce
  const Encoder = TextEncoder;
  vi.stubGlobal("TextEncoder", class {
    encode = (s: string) => Uint8Array.from(new Encoder().encode(s));
  });
  // ogni prova riparte da una pagina nuova: gli ascoltatori su `document` si tolgono alla fine
  listeners = [];
  const add = document.addEventListener.bind(document);
  vi.spyOn(document, "addEventListener").mockImplementation((...a: Parameters<typeof add>) => {
    listeners.push(a);
    add(...a);
  });
  vi.stubGlobal("confirm", vi.fn(() => confirmAnswer));
  phone = null;
  localStorage.clear();
  await openPage(LINK);
});
afterEach(() => {
  vi.clearAllTimers();
  vi.useRealTimers();
  vi.restoreAllMocks();
  listeners.forEach(([type, fn, opts]) => document.removeEventListener(type, fn, opts));
  vi.unstubAllGlobals();
  location.hash = "";
});

describe("pagina del telefono", () => {
  it("browser chiuso e riaperto: rientra dalla stessa pagina, dal link del QR o dall'indirizzo nudo", async () => {
    const restored = location.hash;
    for (const hash of [restored, LINK, ""]) {
      await openPage(hash);
      expect($("who").textContent).toBe("Rossi Mario");
    }
    // memoria del browser svuotata: basta l'indirizzo della pagina
    localStorage.clear();
    await openPage(restored);
    expect($("who").textContent).toBe("Rossi Mario");
  });

  it("un altro telefono con lo stesso codice resta fuori", async () => {
    localStorage.clear();
    await openPage(LINK);
    expect($("work").hidden).toBe(true);
    expect($("status").textContent).toBe("Collegamento non valido");
  });

  it("risposta all'abbinamento persa: si riprova da solo con lo stesso accesso", async () => {
    localStorage.clear();
    phone = null;
    down = true;
    await openPage(LINK);
    expect($("offline").hidden).toBe(false);
    down = false;
    await tick();
    expect($("who").textContent).toBe("Rossi Mario");
  });

  it("segue la scheda aperta sul computer, e aspetta se non ce n'è", async () => {
    expect($("who").textContent).toBe("Rossi Mario");
    expect($("work").hidden).toBe(false);
    open = BIANCHI;
    await tick();
    expect($("who").textContent).toBe("Bianchi Anna");
    expect($("status").textContent).toMatch(/Ora sei sulla scheda di Bianchi Anna/);
    open = null;
    await tick();
    expect($("work").hidden).toBe(true);
    expect($("waiting-text").textContent).toMatch(/Apri la scheda/);
    open = ROSSI;
    await tick();
    expect($("who").textContent).toBe("Rossi Mario");
  });

  it("due omonimi si distinguono, e le allergie sono in vista in ogni sezione", async () => {
    vi.setSystemTime(new Date(2026, 11, 20, 10));
    open = { ...ROSSI };
    await tick();
    expect($("who-birth").textContent).toBe("14/03/1958 (68 anni)");
    expect($("who-allergies").textContent).toBe("Allergie non indicate");
    // allergia scritta sul computer a scheda aperta: arriva da sola, anche nella sezione Nota
    $("tab-note").click();
    open = { ...ROSSI, allergies: "Penicillina" };
    await tick();
    expect($("who-allergies").textContent).toBe("Allergie: Penicillina");
    expect($("who-allergies").closest("[hidden]")).toBeNull();

    open = { ...ROSSI, id: "p3", birthDate: "1958-09-02" };
    await tick();
    expect($("who").textContent).toBe("Rossi Mario");
    expect($("who-birth").textContent).toBe("02/09/1958 (68 anni)");
    expect($("status").textContent).toBe("Ora sei sulla scheda di Rossi Mario · 02/09/1958 (68 anni).");
    expect($("who-allergies").textContent).toBe("Allergie non indicate");
    expect(location.href).not.toMatch(/Rossi|1958|Penicillina/);
  });

  it("una nota iniziata resta alla sua scheda, poi la pagina passa all'altra", async () => {
    type("note-body", "Otturazione 36");
    $("note-body").blur();
    open = BIANCHI;
    await tick();
    expect($("who").textContent).toBe("Rossi Mario");
    expect($("other").hidden).toBe(false);
    expect($("other-text").textContent).toMatch(/Bianchi Anna.*ancora a Rossi Mario · 14\/03\/1958/);
    $("note-send").click();
    await tick(10);
    expect(sent.map((s) => [s.patient, s.request?.op])).toEqual([["p1", "note"]]);
    expect($("who").textContent).toBe("Bianchi Anna");
    expect($("other").hidden).toBe(true);
    expect($<HTMLTextAreaElement>("note-body").value).toBe("");
  });

  it("\"Passa a\" chiede prima di perdere quello che non è stato inviato", async () => {
    type("note-body", "Bozza");
    open = BIANCHI;
    await tick();
    confirmAnswer = false;
    $("other-go").click();
    expect($("who").textContent).toBe("Rossi Mario");
    expect($<HTMLTextAreaElement>("note-body").value).toBe("Bozza");
    confirmAnswer = true;
    $("other-go").click();
    expect($("who").textContent).toBe("Bianchi Anna");
    expect($<HTMLTextAreaElement>("note-body").value).toBe("");
  });

  it("con la fotocamera aperta la scheda non cambia, e il file va a quella giusta", async () => {
    $("file").click();
    open = BIANCHI;
    await tick();
    expect($("who").textContent).toBe("Rossi Mario");
    pick("file", new File(["dati"], "referto.txt"));
    await tick();
    $("send").click();
    await tick();
    expect(sent).toEqual([{ path: "/file", patient: "p1" }]);
    expect($("who").textContent).toBe("Bianchi Anna");
  });

  it("chi ha il cursore in un campo vuoto non si trova su un'altra scheda", async () => {
    $("tab-note").click();
    $("note-body").focus();
    open = BIANCHI;
    await tick();
    expect($("who").textContent).toBe("Rossi Mario");
    $("note-body").blur();
    await tick(10);
    expect($("who").textContent).toBe("Bianchi Anna");
  });

  it("dati e anamnesi: si ricaricano per la nuova scheda, e una modifica la tiene ferma", async () => {
    $("tab-card").click();
    await tick(10);
    open = BIANCHI;
    await tick();
    expect(sent.map((s) => s.patient)).toEqual(["p1", "p2"]);
    type("a-allergies", "Lattice");
    $("a-allergies").blur();
    open = ROSSI;
    await tick();
    expect($("who").textContent).toBe("Bianchi Anna");
    $("anamnesis-send").click();
    await tick(10);
    expect(sent[2].patient).toBe("p2");
  });

  it("allergia aggiunta intanto sul computer: il telefono non la cancella", async () => {
    $("tab-card").click();
    await tick(10);
    card = { ...card, allergies: "Penicillina", anamnesisVersion: "v1" };
    type("a-notes", "porta bite");
    $("anamnesis-send").click();
    await tick(10);
    // rifiutato: la nota resta, l'allergia arriva, e niente è stato salvato
    expect(card).toMatchObject({ allergies: "Penicillina", clinicalNotes: "" });
    expect($<HTMLTextAreaElement>("a-allergies").value).toBe("Penicillina");
    expect($<HTMLTextAreaElement>("a-notes").value).toBe("porta bite");
    expect($("anamnesis-conflict").textContent).toMatch(/Non ancora salvato.*Aggiornati con i dati del computer: Allergie\./);
    expect($("status").textContent).not.toMatch(/Anamnesi salvata/);

    $("anamnesis-send").click();
    await tick(10);
    expect(card).toMatchObject({ allergies: "Penicillina", clinicalNotes: "porta bite" });
    expect($("anamnesis-conflict").hidden).toBe(true);
    expect($("status").textContent).toMatch(/Anamnesi salvata/);
  });

  it("stesso campo cambiato da tutti e due: si vedono le due versioni e si sceglie", async () => {
    $("tab-card").click();
    await tick(10);
    card = { ...card, allergies: "Penicillina", anamnesisVersion: "v1" };
    type("a-allergies", "Lattice");
    $("anamnesis-send").click();
    await tick(10);
    expect($("anamnesis-conflict").textContent).toMatch(/Sul computer: Penicillina.*Qui: Lattice/);

    // senza scegliere non parte niente
    const before = sent.length;
    $("anamnesis-send").click();
    await tick(10);
    expect(sent).toHaveLength(before);
    expect($("status").textContent).toBe("Scegli prima quale versione tenere: Allergie.");

    [...$("anamnesis-conflict").querySelectorAll("button")].find((b) => b.textContent === "Tieni tutte e due")!.click();
    $("anamnesis-send").click();
    await tick(10);
    expect(card.allergies).toBe("Penicillina\nLattice");
  });

  it("recapiti cambiati sul computer: conflitto anche lì, senza toccare l'anamnesi in bozza", async () => {
    $("tab-card").click();
    await tick(10);
    card = { ...card, phone: "333 1234567", contactsVersion: "v1" };
    type("a-notes", "bozza");
    type("c-email", "mario@example.com");
    $("contacts-send").click();
    await tick(10);
    expect(card.email).toBe("");
    expect($<HTMLInputElement>("c-phone").value).toBe("333 1234567");
    $("contacts-send").click();
    await tick(10);
    expect(card).toMatchObject({ phone: "333 1234567", email: "mario@example.com" });
    expect($<HTMLTextAreaElement>("a-notes").value).toBe("bozza");
  });

  it("riaprendo \"Scheda\" i dati si rileggono, ma mai sopra una bozza", async () => {
    $("tab-card").click();
    await tick(10);
    card = { ...card, allergies: "Penicillina", anamnesisVersion: "v1" };
    $("tab-note").click();
    $("tab-card").click();
    await tick(10);
    expect($<HTMLTextAreaElement>("a-allergies").value).toBe("Penicillina");
    type("a-allergies", "Penicillina, lattice");
    card = { ...card, allergies: "Aspirina", anamnesisVersion: "v2" };
    $("tab-note").click();
    $("tab-card").click();
    await tick(10);
    expect($<HTMLTextAreaElement>("a-allergies").value).toBe("Penicillina, lattice");
  });

  it("senza rete non si perde nulla e si ricollega da solo", async () => {
    type("note-body", "Controllo");
    down = true;
    $("note-send").click();
    await tick();
    expect($("offline").hidden).toBe(false);
    expect($<HTMLTextAreaElement>("note-body").value).toBe("Controllo");
    down = false;
    await tick();
    expect($("offline").hidden).toBe(true);
    $("note-send").click();
    await tick(10);
    expect(sent).toHaveLength(1);
  });

  it("un file non partito si riprova, sempre per la sua scheda", async () => {
    down = true;
    pick("file", new File(["dati"], "referto.txt"));
    $("send").click();
    await tick();
    down = false;
    open = BIANCHI;
    await tick();
    expect($("who").textContent).toBe("Bianchi Anna");
    document.querySelector<HTMLButtonElement>("#log .retry")!.click();
    await tick();
    expect(sent).toEqual([{ path: "/file", patient: "p1" }]);
    expect($("log").textContent).toMatch(/referto\.txt \(Rossi Mario · 14\/03\/1958 \(\d+ anni\)\): salvato/);
  });

  it("fissa un appuntamento: mostra gli orari occupati e avvisa se si sovrappone", async () => {
    vi.setSystemTime(new Date(2026, 11, 19, 10));
    $("tab-agenda").click();
    const set = (id: string, value: string, event: string) => {
      $<HTMLInputElement>(id).value = value;
      $(id).dispatchEvent(new Event(event));
    };
    $("ag-send").click();
    expect($("status").textContent).toBe("Scegli il giorno e l'ora.");
    set("ag-day", "2026-12-21", "change");
    await tick(10);
    expect($("ag-busy").textContent).toBe("Già occupato: 09:00–09:30, 10:00–11:00.");
    set("ag-time", "09:40", "input");
    expect($("ag-clash").hidden).toBe(false); // 09:40–10:10
    set("ag-duration", "15", "change");
    expect($("ag-clash").hidden).toBe(true);

    // il computer passa a un'altra scheda: questo resta a Rossi
    open = BIANCHI;
    await tick();
    expect($("who").textContent).toBe("Rossi Mario");
    $<HTMLInputElement>("ag-reason").value = "Igiene";
    $("ag-send").click();
    await tick(10);
    expect(sent.at(-1)).toEqual({
      path: "/scheda", patient: "p1",
      request: { op: "appointment", day: "2026-12-21", startMin: 580, durationMin: 15, reason: "Igiene" },
    });
    expect($("log").textContent).toMatch(/21\/12\/2026, ore 09:40 \(Rossi Mario · 14\/03\/1958 \(68 anni\)\): fissato/);
    expect($("who").textContent).toBe("Bianchi Anna");
    expect($<HTMLInputElement>("ag-day").value).toBe("");
  });

  it("agenda disattivata sul computer: la sezione sparisce anche a telefono collegato", async () => {
    $("tab-agenda").click();
    agenda = false;
    await tick();
    expect([$("tab-agenda").hidden, $("agenda").hidden, $("files").hidden]).toEqual([true, true, false]);
  });
});
