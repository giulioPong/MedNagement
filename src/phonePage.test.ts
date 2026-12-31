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
let windowListeners: Parameters<typeof window.addEventListener>[];
/** La richiesta arriva e viene salvata, ma la risposta si perde. */
let lost: boolean;
/** Il computer non risponde finché non si chiama `release`. */
let held: Promise<void> | null;
/** Risposta d'errore del computer agli invii. */
let refuse: { status: number; text: string } | null;
/** Numeri degli invii salvati (il computer vero li ricorda, `phone::Done`). */
let done: Map<string, Response>;
/** Chiude la richiesta tenuta aperta, come il computer quando finisce il collegamento. */
let end: (status: number, text: string) => void;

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
  if (path === "/attesa") return new Promise((r) => (end = (status, text) => r(new Response(text, { status }))));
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
  const idLength = plain[17];
  sent.push({ path, patient: new TextDecoder().decode(plain.subarray(18, 18 + idLength)) });
  return new Response(JSON.stringify({ received: 1, category: "Altro" }));
}

/** Invii e letture passano da qui: ritardi, errori e risposte perse, e i salvataggi già fatti. */
async function network(path: string, init: Parameters<typeof computer>[1]): Promise<Response> {
  if (down || (path !== "/scheda" && path !== "/file")) return computer(path, init);
  const body = Uint8Array.from(init.body);
  if (held) await held;
  if (refuse) return new Response(refuse.text, { status: refuse.status });
  const plain = nacl.secretbox.open(body.subarray(24), body.subarray(0, 24), KEY)!;
  const json = path === "/scheda" ? JSON.parse(new TextDecoder().decode(plain)) : null;
  if (json?.outcomeOf) return reply({ saved: done.has(json.outcomeOf) });
  const id: string | undefined = json ? json.requestId : hex(plain.subarray(0, 16));
  let answer = id === undefined ? undefined : done.get(id);
  if (!answer) {
    answer = await computer(path, init);
    if (id !== undefined) done.set(id, answer);
  }
  if (lost) throw new TypeError("risposta persa");
  return answer.clone();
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
  lost = false;
  held = null;
  refuse = null;
  done = new Map();
  vi.stubGlobal("fetch", vi.fn(network));
  vi.stubGlobal("nacl", nacl);
  // in jsdom TextEncoder dà l'Uint8Array di Node, che tweetnacl non riconosce
  const Encoder = TextEncoder;
  vi.stubGlobal("TextEncoder", class {
    encode = (s: string) => Uint8Array.from(new Encoder().encode(s));
  });
  // ogni prova riparte da una pagina nuova: gli ascoltatori su `document` si tolgono alla fine
  listeners = [];
  windowListeners = [];
  Object.defineProperty(document, "hidden", { value: false, configurable: true });
  const add = document.addEventListener.bind(document);
  vi.spyOn(document, "addEventListener").mockImplementation((...a: Parameters<typeof add>) => {
    listeners.push(a);
    add(...a);
  });
  const addWindow = window.addEventListener.bind(window);
  vi.spyOn(window, "addEventListener").mockImplementation((...a: Parameters<typeof addWindow>) => {
    windowListeners.push(a);
    addWindow(...a);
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
  windowListeners.forEach(([type, fn, opts]) => window.removeEventListener(type, fn, opts));
  vi.unstubAllGlobals();
  location.hash = "";
});

describe("pagina del telefono", () => {
  it("browser chiuso e riaperto: rientra dal link del QR o dall'indirizzo nudo, senza chiave nell'indirizzo", async () => {
    expect(location.hash).toBe("");
    for (const hash of [LINK, ""]) {
      await openPage(hash);
      expect($("who").textContent).toBe("Rossi Mario");
      expect(location.hash).toBe("");
    }
  });

  it("senza memoria del browser la chiave resta nell'indirizzo, fino alla fine del collegamento", async () => {
    localStorage.clear();
    phone = null;
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("navigazione privata");
    });
    await openPage(LINK);
    const restored = location.hash;
    expect(restored).toContain(LINK);
    await openPage(restored);
    expect($("who").textContent).toBe("Rossi Mario");
    end(423, "Il computer ha bloccato l'archivio.");
    await tick(10);
    expect(location.hash).toBe("");
  });

  it("un altro telefono con lo stesso codice resta fuori", async () => {
    localStorage.clear();
    await openPage(LINK);
    expect($("work").hidden).toBe(true);
    expect($("waiting-text").textContent).toBe("Collegamento non valido");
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

  it("risposta persa dopo il salvataggio: riprovando la nota resta una sola", async () => {
    type("note-body", "Controllo");
    lost = true;
    $("note-send").click();
    await tick(10);
    expect($("status").textContent).toMatch(/^Esito sconosciuto/);
    expect($("log").textContent).toMatch(/Nota .*esito sconosciuto/);
    expect($<HTMLTextAreaElement>("note-body").value).toBe("Controllo");
    lost = false;
    $("note-send").click();
    await tick(10);
    expect(sent).toHaveLength(1);
    expect($<HTMLTextAreaElement>("note-body").value).toBe("");
    expect($("log").textContent).not.toMatch(/esito sconosciuto/);

    // la stessa nota scritta apposta un'altra volta è una nota nuova
    type("note-body", "Controllo");
    $("note-send").click();
    await tick(10);
    expect(sent).toHaveLength(2);
  });

  it("il browser rimanda da solo una richiesta già arrivata (409): non si dà per non salvata", async () => {
    type("note-body", "Controllo");
    lost = true;
    $("note-send").click();
    await tick(10);
    lost = false;
    refuse = { status: 409, text: "Richiesta già ricevuta." };
    $("note-send").click();
    await tick(10);
    expect($("status").textContent).toMatch(/^Esito sconosciuto/);
    refuse = null;
    $("note-send").click();
    await tick(10);
    expect(sent).toHaveLength(1);
    expect($<HTMLTextAreaElement>("note-body").value).toBe("");
  });

  it("testo cambiato dopo una risposta persa: si chiede prima di fare una seconda nota", async () => {
    type("note-body", "Controllo");
    lost = true;
    $("note-send").click();
    await tick(10);
    lost = false;
    type("note-body", "Controllo, carie 36");
    confirmAnswer = false;
    $("note-send").click();
    await tick(10);
    expect(confirm).toHaveBeenCalledTimes(1);
    expect(sent).toHaveLength(1);
    expect($("status").textContent).toMatch(/versione di prima è già salvata/);
    expect($<HTMLTextAreaElement>("note-body").value).toBe("Controllo, carie 36");
    expect($<HTMLTextAreaElement>("note-body").readOnly).toBe(false);

    // la prima invece non era mai arrivata: nessuna domanda, si salva quella nuova
    down = true;
    $("note-send").click();
    await tick(10);
    down = false;
    type("note-body", "Controllo, carie 37");
    $("note-send").click();
    await tick(10);
    expect(confirm).toHaveBeenCalledTimes(1);
    expect(sent.map((s) => (s.request as unknown as { body: string }).body)).toEqual(["Controllo", "Controllo, carie 37"]);
  });

  it("mentre si salva i campi non si scrivono, poi tornano liberi", async () => {
    type("note-body", "Controllo");
    let release = () => {};
    held = new Promise((r) => (release = r));
    $("note-send").click();
    await tick(10);
    const fields = ["note-date", "note-reason", "note-body", "note-next"].map((id) => $<HTMLInputElement>(id));
    expect(fields.map((f) => f.readOnly)).toEqual([true, true, true, true]);
    refuse = { status: 500, text: "Il computer non è riuscito a salvare. Riprova." };
    release();
    await tick(10);
    expect(fields.map((f) => f.readOnly)).toEqual([false, false, false, false]);
    expect($<HTMLTextAreaElement>("note-body").value).toBe("Controllo");

    $("tab-agenda").click();
    $<HTMLInputElement>("ag-day").value = "2099-03-02";
    $<HTMLInputElement>("ag-time").value = "10:00";
    refuse = null;
    held = new Promise((r) => (release = r));
    $("ag-send").click();
    await tick(10);
    expect($<HTMLSelectElement>("ag-duration").disabled).toBe(true);
    release();
    await tick(10);
    expect($<HTMLSelectElement>("ag-duration").disabled).toBe(false);
  });

  /** Quello che resta leggibile o recuperabile dalla pagina, campi nascosti compresi. */
  const leftovers = () =>
    document.body.textContent + Array.from(document.querySelectorAll<HTMLInputElement>("#work input, #work textarea"), (e) => e.value).join("|");

  it("archivio bloccato: i dati spariscono subito, anche dai campi nascosti, e si sa cosa è rimasto fuori", async () => {
    open = { ...ROSSI, allergies: "Penicillina" };
    await tick();
    $("tab-card").click();
    await tick(10);
    type("c-address", "Via Segreta 1");
    $("tab-note").click();
    type("note-body", "Nota riservata");
    expect(leftovers()).toMatch(/Rossi.*Penicillina/s);
    end(423, "Il computer ha bloccato l'archivio.");
    await tick(10);
    expect($("waiting-title").textContent).toBe("Archivio bloccato");
    expect($("status").textContent).toBe("Non inviato: una nota, le modifiche ai dati.");
    expect([$("work").hidden, $("end").hidden, $("waiting").hidden]).toEqual([true, true, false]);
    expect(leftovers()).not.toMatch(/Rossi|1958|Penicillina|Segreta|riservata/);
    expect(localStorage.length).toBe(0);
    // e non torna nulla, nemmeno se il computer risponde ancora
    await tick(10_000);
    expect(leftovers()).not.toMatch(/Rossi/);
  });

  it("blocco a metà coda: si contano i file non inviati, e l'invio in corso si chiarisce quando risponde", async () => {
    let release = () => {};
    held = new Promise((r) => (release = r));
    for (const name of ["a.txt", "b.txt", "c.txt"]) {
      pick("file", new File([name], name));
      $("send").click();
    }
    pick("file", new File(["d"], "d.txt")); // scelto, non confermato
    await tick(10);
    end(423, "Il computer ha bloccato l'archivio.");
    await tick(10);
    expect($("status").textContent).toBe(
      "Non inviato: 2 file, 1 file scelto. Esito sconosciuto, controlla nella scheda sul computer: 1 file.",
    );
    release(); // il primo era arrivato in tempo
    await tick(10);
    expect($("status").textContent).toBe("Non inviato: 2 file, 1 file scelto.");
    expect(sent).toHaveLength(1);
    expect(leftovers()).not.toMatch(/Rossi|\.txt/);
  });

  it("blocco mentre si salva una nota: salvata, rifiutata o senza risposta", async () => {
    const lockDuringSave = async (after: () => void) => {
      let release = () => {};
      held = new Promise((r) => (release = r));
      type("note-body", "Controllo");
      $("note-send").click();
      await tick(10);
      end(423, "Il computer ha bloccato l'archivio.");
      await tick(10);
      expect($("status").textContent).toMatch(/^Esito sconosciuto.*: una nota\.$/);
      after();
      release();
      await tick(10);
      held = null;
      const text = $("status").textContent;
      expect(leftovers()).not.toMatch(/Rossi|Controllo/);
      refuse = null;
      lost = false;
      phone = null;
      await openPage(LINK);
      return text;
    };
    expect(await lockDuringSave(() => {})).toBe("");
    expect(await lockDuringSave(() => (refuse = { status: 423, text: "Bloccato" }))).toBe("Non inviato: una nota.");
    expect(await lockDuringSave(() => (lost = true))).toMatch(/^Esito sconosciuto/);
  });

  it("un minuto senza risposte: i dati si coprono, e tornano con quello che era scritto", async () => {
    type("note-body", "Bozza");
    down = true;
    await tick(50_000);
    expect($("work").hidden).toBe(false);
    await tick(15_000);
    expect([$("work").hidden, $("log").hidden, $("covered").hidden, $("offline").hidden]).toEqual([true, true, false, false]);
    down = false;
    await tick();
    expect([$("work").hidden, $("covered").hidden, $("offline").hidden]).toEqual([false, true, true]);
    expect($<HTMLTextAreaElement>("note-body").value).toBe("Bozza");
  });

  /** Lo schermo si spegne o si riaccende. */
  const screen = (on: boolean) => {
    Object.defineProperty(document, "hidden", { value: !on, configurable: true });
    document.dispatchEvent(new Event("visibilitychange"));
  };
  const revealed = () => !$("work").hidden || !$("log").hidden || !$("status").hidden;
  const asked = (path: string) => vi.mocked(fetch).mock.calls.filter(([p]) => p === path).length;

  it("schermo spento: coperto subito, e al ritorno si mostra solo dopo la risposta del computer", async () => {
    type("note-body", "Bozza");
    const waits = asked("/attesa");
    screen(false);
    expect(revealed()).toBe(false);
    await tick(5000); // pochi secondi bastano
    expect(revealed()).toBe(false);
    screen(true);
    expect(revealed()).toBe(false); // il controllo è partito, la risposta non c'è ancora
    await tick(10);
    expect([revealed(), $("covered").hidden]).toEqual([true, true]);
    expect($<HTMLTextAreaElement>("note-body").value).toBe("Bozza");
    // la richiesta rimasta aperta può essere morta con lo schermo spento: se ne apre un'altra, e funziona
    expect(asked("/attesa")).toBe(waits + 1);
    end(423, "Il computer ha bloccato l'archivio.");
    await tick(10);
    expect($("waiting-title").textContent).toBe("Archivio bloccato");
    expect(leftovers()).not.toMatch(/Rossi|Bozza/);
  });

  it("archivio bloccato a schermo spento: al ritorno i dati non si vedono mai", async () => {
    screen(false);
    down = true; // il computer ha chiuso la porta, e l'avviso non è arrivato
    screen(true);
    for (let i = 0; i < 20; i++) {
      expect(revealed()).toBe(false);
      await tick(500);
    }
    expect([$("covered").hidden, $("offline").hidden]).toEqual([false, false]);
  });

  it("blocco avvisato mentre è coperto: si svuota e lo dice", async () => {
    screen(false);
    end(423, "Il computer ha bloccato l'archivio.");
    await tick(10);
    expect([$("covered").hidden, $("waiting-title").textContent]).toEqual([true, "Archivio bloccato"]);
    screen(true);
    await tick();
    expect(leftovers()).not.toMatch(/Rossi/);
    expect($("work").hidden).toBe(true);
  });

  it("controllo rimasto appeso con lo schermo spento: non vale al ritorno e non blocca quello nuovo", async () => {
    const answers: (() => void)[] = [];
    vi.mocked(fetch).mockImplementation(((path: string, init: Parameters<typeof network>[1]) =>
      path === "/paziente" ? new Promise((r) => answers.push(() => r(network(path, init)))) : network(path, init)) as never);
    await tick(); // parte un controllo, e lo schermo si spegne prima della risposta
    expect(answers).toHaveLength(1);
    screen(false);
    screen(true);
    expect(answers).toHaveLength(2); // quello nuovo parte subito
    answers[0]();
    await tick(10);
    expect(revealed()).toBe(false);
    answers[1]();
    await tick(10);
    expect(revealed()).toBe(true);
  });

  it("controllo senza risposta: dopo dieci secondi si rifà", async () => {
    vi.mocked(fetch).mockImplementation(((path: string, init: Parameters<typeof network>[1] & { signal?: AbortSignal }) =>
      path === "/paziente" && down
        ? new Promise((_, no) => init.signal!.addEventListener("abort", () => no(new Error("interrotta"))))
        : network(path, init)) as never);
    down = true;
    screen(false);
    screen(true);
    await tick(5000);
    down = false;
    expect(revealed()).toBe(false);
    await tick(8000);
    expect(revealed()).toBe(true);
  });

  it("ritorno dalla fotocamera: la foto resta, per la sua scheda, senza abbinarsi di nuovo", async () => {
    const pairings = asked("/abbina");
    $("file").click();
    screen(false); // la fotocamera copre la pagina
    open = BIANCHI; // intanto sul computer si apre un'altra scheda
    await tick(90_000);
    screen(true);
    pick("file", new File(["dati"], "referto.txt")); // arriva prima della risposta del computer
    expect(revealed()).toBe(false);
    await tick(10);
    expect([revealed(), $("confirm").hidden, $("who").textContent]).toEqual([true, false, "Rossi Mario"]);
    // una seconda foto insieme alla prima, e stavolta la risposta arriva prima della foto
    $("more").click();
    screen(false);
    await tick(5000);
    screen(true);
    await tick(10);
    pick("more", new File(["altri"], "altro.txt"));
    $("send").click();
    await tick();
    expect(sent.map((s) => s.patient)).toEqual(["p1", "p1"]);
    expect(asked("/abbina")).toBe(pairings);
    expect($("who").textContent).toBe("Bianchi Anna");
  });

  it("archivio bloccato con la fotocamera aperta: si dice che la foto non è partita", async () => {
    $("file").click();
    screen(false);
    end(423, "Il computer ha bloccato l'archivio.");
    await tick(10);
    screen(true);
    pick("file", new File(["dati"], "referto.txt"));
    await tick(10);
    expect($("status").textContent).toBe("Non inviato: 1 file scelto.");
    expect([$("work").hidden, $("thumbs").childElementCount, sent.length]).toEqual([true, 0, 0]);
    expect(leftovers()).not.toMatch(/Rossi|referto/);
  });

  it("pagina ripresa dalla memoria del browser: coperta finché il computer risponde", async () => {
    window.dispatchEvent(Object.assign(new Event("pageshow"), { persisted: true }));
    expect(revealed()).toBe(false);
    await tick(10);
    expect(revealed()).toBe(true);
  });

  it("un salvataggio che finisce mentre è coperto non scopre la scheda", async () => {
    let release = () => {};
    held = new Promise((r) => (release = r));
    type("note-body", "Controllo");
    $("note-send").click();
    await tick(10);
    open = { ...ROSSI, id: "p9", name: "Verdi Anna" };
    screen(false);
    release();
    await tick(10);
    expect(sent).toHaveLength(1);
    expect(revealed()).toBe(false);
    screen(true);
    await tick(10);
    expect(revealed()).toBe(true);
    expect($("who").textContent).toBe("Verdi Anna");
  });

  it("nessuna allergia nota è diverso da non indicate, e si scrive con un tocco", async () => {
    const line = () => [$("who-allergies").textContent, $("who-allergies").className];
    expect(line()).toEqual(["Allergie non indicate", ""]);
    $("tab-card").click();
    await tick(10);
    $("a-none").click();
    expect($<HTMLTextAreaElement>("a-allergies").value).toBe("Nessuna allergia nota");
    $<HTMLTextAreaElement>("a-allergies").value = "Lattice";
    $("a-none").click(); // quello che c'è scritto non si sostituisce
    expect($<HTMLTextAreaElement>("a-allergies").value).toBe("Lattice");
    $<HTMLTextAreaElement>("a-allergies").value = "";
    open = { ...ROSSI, allergies: "Nessuna allergia nota" };
    await tick();
    expect(line()).toEqual(["Nessuna allergia nota", ""]);
    open = { ...ROSSI, allergies: "Lattice" };
    await tick();
    expect(line()).toEqual(["Allergie: Lattice", "some"]);
  });

  it("file salvato ma risposta persa: Riprova non lo duplica, e Disconnetti avvisa", async () => {
    lost = true;
    pick("file", new File(["dati"], "referto.txt"));
    $("send").click();
    await tick(10);
    expect($("log").textContent).toMatch(/referto\.txt.*esito sconosciuto/);
    confirmAnswer = false;
    $("finish").click();
    await tick(10);
    expect(confirm).toHaveBeenCalledTimes(1);
    lost = false;
    document.querySelector<HTMLButtonElement>("#log .retry")!.click();
    await tick(10);
    expect(sent).toHaveLength(1);
    expect($("log").children).toHaveLength(1);
    expect($("log").textContent).toMatch(/: salvato in Altro/);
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

  it("sezioni con la tastiera: frecce, Inizio e Fine tra quelle visibili, e Tab solo su quella scelta", async () => {
    const key = (k: string) => (document.activeElement as HTMLElement).dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true }));
    const tabIndexes = () => ["files", "note", "card", "agenda"].map((t) => $("tab-" + t).tabIndex);
    expect(tabIndexes()).toEqual([0, -1, -1, -1]);
    $("tab-files").focus();
    key("ArrowRight");
    expect([document.activeElement?.id, $("note").hidden, tabIndexes()]).toEqual(["tab-note", false, [-1, 0, -1, -1]]);
    key("End");
    expect(document.activeElement?.id).toBe("tab-agenda"); // agenda accesa in questi test
    key("ArrowRight");
    expect(document.activeElement?.id).toBe("tab-files"); // si ricomincia
    key("ArrowLeft");
    expect(document.activeElement?.id).toBe("tab-agenda");
    agenda = false;
    await tick();
    $("tab-card").focus();
    key("ArrowRight");
    expect(document.activeElement?.id).toBe("tab-files"); // l'agenda nascosta si salta
    key("Home");
    expect([document.activeElement?.id, $("files").hidden]).toEqual(["tab-files", false]);
  });

  it("agenda disattivata sul computer: la sezione sparisce anche a telefono collegato", async () => {
    $("tab-agenda").click();
    agenda = false;
    await tick();
    expect([$("tab-agenda").hidden, $("agenda").hidden, $("files").hidden]).toEqual([true, true, false]);
  });
});
