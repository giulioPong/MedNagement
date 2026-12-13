// Unico punto di contatto con Rust. Ogni chiamata passa da `call`, che:
// - restituisce sempre errori nella forma `CommandError`;
// - avvisa la sessione quando un comando risponde LOCKED (va trattato come `vault-locked`).
//
// Fuori da Tauri (`npm run dev` aperto in un browser, o la demo pubblica di `npm run build:demo`)
// usa l'API simulata di `mock.ts`, per vedere le schermate senza avviare l'app; nella build
// dell'app non viene inclusa (`__DEMO__` è `false` e il ramo sparisce).

import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { ArgsOf, CallArgs, Command, RetOf } from "./commandMap";
import type { CommandError } from "./types";

type Invoke = <K extends Command>(cmd: K, args?: ArgsOf<K>) => Promise<RetOf<K>>;
type Listen = <T>(event: string, handler: (payload: T) => void) => Promise<UnlistenFn>;

let backend: { invoke: Invoke; listen: Listen } | null = null;

async function getBackend() {
  if (backend) return backend;
  if (isTauri()) {
    backend = {
      // unico punto senza controllo: il confine con Tauri (la mappa è verificata da un test Rust)
      invoke: (cmd, args) => invoke(cmd, args as Record<string, unknown> | undefined),
      listen: (event, handler) => listen(event, (e) => handler(e.payload as never)),
    };
  } else if (import.meta.env.DEV || __DEMO__) {
    const mock = await import("./mock");
    backend = { invoke: mock.mockInvoke, listen: mock.mockListen };
  } else {
    throw new Error("Questa interfaccia funziona solo dentro l'applicazione.");
  }
  return backend;
}

let onLocked: () => void = () => {};

/** La sessione registra qui cosa fare quando un comando trova l'archivio bloccato. */
export function setLockedHandler(handler: () => void) {
  onLocked = handler;
}

export function isCommandError(e: unknown): e is CommandError {
  return (
    typeof e === "object" &&
    e !== null &&
    "code" in e &&
    typeof e.code === "string" &&
    "message" in e &&
    typeof e.message === "string"
  );
}

const FALLBACK_MESSAGE = "Errore imprevisto durante l'operazione.";

/**
 * Testo da mostrare per qualsiasi cosa sia stata lanciata: errore di un comando, `Error` di
 * JavaScript, stringa (plugin di Tauri). Mai `JSON.stringify` dell'oggetto: potrebbe contenere
 * gli argomenti del comando, cioè dati del paziente.
 */
export function errorMessage(e: unknown): string {
  if (typeof e === "string") return e.trim() || FALLBACK_MESSAGE;
  if (e instanceof Error) return e.message.trim() || FALLBACK_MESSAGE;
  if (typeof e === "object" && e !== null && "message" in e && typeof e.message === "string" && e.message.trim()) {
    return e.message;
  }
  return FALLBACK_MESSAGE;
}

/** Qualsiasi errore nella forma `CommandError` (codice `INTERNAL` se non viene da Rust). */
export function toCommandError(e: unknown): CommandError {
  if (isCommandError(e)) return e.message.trim() ? e : { ...e, message: FALLBACK_MESSAGE };
  return { code: "INTERNAL", message: errorMessage(e) };
}

const normalize = toCommandError;

/** Comando Rust: nome, argomenti e risultato dalla mappa in `commandMap.ts`. */
export async function call<K extends Command>(cmd: K, ...args: CallArgs<K>): Promise<RetOf<K>> {
  const b = await getBackend();
  try {
    return await b.invoke(cmd, args[0]);
  } catch (raw) {
    const err = normalize(raw);
    if (err.code === "LOCKED") onLocked();
    throw err;
  }
}

export async function on<T>(event: string, handler: (payload: T) => void): Promise<UnlistenFn> {
  const b = await getBackend();
  return b.listen<T>(event, handler);
}
