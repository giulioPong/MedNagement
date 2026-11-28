// Unico punto di contatto con Rust. Ogni chiamata passa da `call`, che:
// - restituisce sempre errori nella forma `CommandError`;
// - avvisa la sessione quando un comando risponde LOCKED (va trattato come `vault-locked`).
//
// Fuori da Tauri (solo `npm run dev` aperto in un browser) usa l'API simulata di `mock.ts`,
// per vedere le schermate senza avviare l'app; nella build non viene inclusa.

import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { CommandError } from "./types";

type Invoke = <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
type Listen = <T>(event: string, handler: (payload: T) => void) => Promise<UnlistenFn>;

let backend: { invoke: Invoke; listen: Listen } | null = null;

async function getBackend() {
  if (backend) return backend;
  if (isTauri()) {
    backend = {
      invoke: (cmd, args) => invoke(cmd, args),
      listen: (event, handler) => listen(event, (e) => handler(e.payload as never)),
    };
  } else if (import.meta.env.DEV) {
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
  return typeof e === "object" && e !== null && "code" in e && "message" in e;
}

function normalize(e: unknown): CommandError {
  if (isCommandError(e)) return e;
  return { code: "INTERNAL", message: typeof e === "string" ? e : "Errore imprevisto dell'applicazione." };
}

export async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const b = await getBackend();
  try {
    return await b.invoke<T>(cmd, args);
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
