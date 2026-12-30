// Errori dell'interfaccia nei log di Rust (gli stessi di Impostazioni → "Esporta i log").
//
// I log escono dallo studio (si mandano a chi fa assistenza) e stanno fuori dall'archivio
// cifrato: vale la stessa regola di `src-tauri/src/logging.rs`, niente dati dei pazienti né
// percorsi. Quindi, prima di inviare:
// - un errore di un comando Rust si registra solo con il codice (il messaggio può contenere
//   un nome o un percorso, e Rust ha già registrato l'esito del comando);
// - di un `Error` JavaScript si tengono il tipo e le righe dello stack ridotte a funzione +
//   nome del modulo. Il messaggio solo se l'ha scritto il motore ("Cannot read properties of
//   undefined") o React: in un testo qualsiasi un nome di persona non si saprebbe riconoscere;
// - il testo che resta passa da `scrub` (codici fiscali, email, telefoni, date, percorsi, testo
//   tra virgolette) ed è troncato.
// Limiti: al più 10 errori per avvio e nessun doppione entro 5 secondi, così un errore in un
// ciclo (o un invio che fallisce) non riempie il disco.

import { isCommandError } from "./api/client";
import { api } from "./api/commands";

const MAX_MESSAGE = 500;
const MAX_STACK = 1000;
const MAX_FRAMES = 12;
const MAX_PER_SESSION = 10;
const DEDUP_MS = 5000;

const RULES: [RegExp, string][] = [
  // percorsi Windows (C:\Users\...), UNC (\\server\...) e URL: prima di tutto il resto
  [/\b[a-z]:[\\/][^\s'"()<>]*/gi, "<percorso>"],
  [/\\\\[^\s'"()<>]+/g, "<percorso>"],
  [/\b(?:https?|file|tauri|asset):\/\/[^\s'"()<>]*/gi, "<url>"],
  // testo tra virgolette doppie: dati inseriti (es. JSON non valido); le proprietà nei
  // messaggi del motore stanno tra apici singoli e restano. Dalla prima all'ultima virgoletta
  // della riga: i frammenti di JSON hanno virgolette annidate ("{"nome":"Rossi"}")
  [/"[^\n]*"/g, '"<testo>"'],
  [/“[^\n]*”/g, "“<testo>”"],
  [/\b[A-Z]{6}[0-9LMNPQRSTUV]{2}[A-Z][0-9LMNPQRSTUV]{2}[A-Z][0-9LMNPQRSTUV]{3}[A-Z]\b/gi, "<cf>"],
  [/[^\s@'"<>]+@[^\s@'"<>]+\.[a-z]{2,}/gi, "<email>"],
  [/\b\d{4}-\d{2}-\d{2}\b/g, "<data>"],
  [/\b\d{1,2}[/.-]\d{1,2}[/.-]\d{2,4}\b/g, "<data>"],
  // telefoni e altri numeri lunghi (anche con spazi, punti, trattini, prefisso +)
  [/\+?\d[\d\s./-]{5,}\d/g, "<numero>"],
];

/** Toglie dal testo ciò che può identificare un paziente o un percorso, e lo tronca. */
export function scrub(text: string, max = MAX_MESSAGE): string {
  let s = text;
  for (const [re, by] of RULES) s = s.replace(re, by);
  s = s.replace(/[\u0000-\u0008\u000B-\u001F\u007F]/g, " ");
  return s.length > max ? `${s.slice(0, max)}…` : s;
}

/**
 * Stack ridotto a "funzione (modulo:riga:colonna)": dell'URL o del percorso resta solo il
 * nome del file del bundle. Righe che non sembrano frame vengono scartate.
 */
export function scrubStack(stack: string): string {
  const frames: string[] = [];
  for (const raw of stack.split("\n")) {
    const line = raw.trim();
    // Chromium/WebView2: "at fn (url:1:2)" oppure "at url:1:2"
    const m = /^at (?:(.+?) \()?(.+?):(\d+):(\d+)\)?$/.exec(line);
    if (!m) continue;
    const fn = (m[1] ?? "<anonima>").replace(/[^\w$.<> [\]]/g, "").slice(0, 80);
    const file = (m[2].split(/[\\/]/).pop() ?? "").replace(/\?.*$/, "").replace(/[^\w.-]/g, "").slice(0, 60);
    frames.push(`at ${fn} (${file}:${m[3]}:${m[4]})`);
    if (frames.length === MAX_FRAMES) break;
  }
  const s = frames.join("\n");
  return s.length > MAX_STACK ? s.slice(0, MAX_STACK) : s;
}

export interface ErrorReport {
  kind: string;
  message: string;
  stack: string | null;
}

/** Al posto di un messaggio che potrebbe contenere dati (l'errore si trova dallo stack). */
export const NOT_LOGGED = "<testo non registrato>";

/** Messaggio da registrare: solo quelli scritti dal motore JavaScript o da React. */
function safeMessage(e: Error): string {
  if ([TypeError, ReferenceError, RangeError, SyntaxError, URIError, EvalError].some((c) => e instanceof c)) return scrub(e.message);
  return /^Minified React error #\d+/.exec(e.message)?.[0] ?? NOT_LOGGED;
}

/** Cosa si registra di un errore qualsiasi (senza dati personali). */
export function describe(source: string, e: unknown, extraStack?: string | null): ErrorReport {
  if (isCommandError(e)) {
    return { kind: `${source}/comando`, message: `codice ${e.code}`, stack: null };
  }
  if (e instanceof Error) {
    const name = /^\w{1,40}$/.test(e.name) ? e.name : "Error";
    const stack = [e.stack ? scrubStack(e.stack) : "", extraStack ? scrubStack(extraStack) : ""].filter(Boolean).join("\n--\n");
    return { kind: `${source}/${name}`, message: safeMessage(e), stack: stack || null };
  }
  if (typeof e === "string") return { kind: `${source}/stringa`, message: NOT_LOGGED, stack: null };
  return { kind: `${source}/${e === null ? "null" : typeof e}`, message: "", stack: null };
}

let sent = 0;
const recent = new Map<string, number>();

/** Registra un errore nei log di Rust, rispettando i limiti. Non lancia mai. */
export function reportError(source: string, e: unknown, extraStack?: string | null) {
  try {
    if (sent >= MAX_PER_SESSION) return;
    const r = describe(source, e, extraStack);
    const key = `${r.kind}|${r.message}|${r.stack}`;
    const now = Date.now();
    const last = recent.get(key);
    if (last !== undefined && now - last < DEDUP_MS) return;
    recent.set(key, now);
    sent++;
    void api.logFrontendError(r.kind, r.message, r.stack).catch(() => {
      // log non disponibile: niente da fare, e soprattutto niente nuovi errori
    });
  } catch {
    // la segnalazione non deve mai diventare essa stessa un errore
  }
}

/** Errori non gestiti di tutta la finestra. Da chiamare una volta all'avvio. */
export function installGlobalErrorReporting() {
  window.addEventListener("error", (ev) => reportError("window", ev.error ?? ev.message));
  window.addEventListener("unhandledrejection", (ev) => reportError("promise", ev.reason));
}

/** Solo per i test. */
export function resetErrorReportingForTests() {
  sent = 0;
  recent.clear();
}
