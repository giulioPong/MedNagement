// Stato della sessione: è l'unica fonte di verità su "bloccato o sbloccato".
//
// Il blocco arriva da tre parti e ha sempre lo stesso effetto (si torna alla schermata di
// blocco e TUTTA l'interfaccia sbloccata viene smontata, modali e moduli compresi):
// - il pulsante "Blocca";
// - l'evento `vault-locked` di Rust (timer di inattività, chiusura della sessione);
// - un qualsiasi comando che risponde LOCKED.
//
// Il timer di inattività vive in Rust e si rinnova solo con i comandi: qui `keep_alive`
// lo rinnova quando c'è input (mouse, tastiera), al più una volta al minuto.

import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { setLockedHandler, on } from "../api/client";
import { api, EVENTS } from "../api/commands";
import type { CommandError, MaintenanceReport, UnlockInfo } from "../api/types";

export type Phase = "loading" | "setup" | "locked" | "unlocked" | "unavailable";

export interface Notice {
  id: number;
  tone: "warning" | "danger" | "info";
  text: string;
}

interface Session {
  phase: Phase;
  /** Cambia a ogni sblocco: usato come `key` per ricreare da zero l'interfaccia. */
  sessionKey: number;
  /** Esito della verifica del registro allo sblocco (null finché bloccato). */
  audit: UnlockInfo | null;
  notices: Notice[];
  startupError: string | null;
  /** Esiste una chiave di recupero per questo archivio. */
  hasRecovery: boolean;
  /** Chiave di recupero appena generata, da mostrare (una volta) finché non è confermata. */
  pendingRecoveryKey: string | null;
  showRecoveryKey: (key: string) => void;
  confirmRecoveryKey: () => void;
  setup: (password: string) => Promise<void>;
  unlock: (password: string) => Promise<void>;
  recover: (recoveryKey: string, newPassword: string) => Promise<void>;
  lock: () => Promise<void>;
  dismissNotice: (id: number) => void;
}

const SessionContext = createContext<Session | null>(null);

const KEEP_ALIVE_EVERY_MS = 60_000;

export function SessionProvider({ children }: { children: ReactNode }) {
  const [phase, setPhase] = useState<Phase>("loading");
  const [sessionKey, setSessionKey] = useState(0);
  const [audit, setAudit] = useState<UnlockInfo | null>(null);
  const [notices, setNotices] = useState<Notice[]>([]);
  const [startupError, setStartupError] = useState<string | null>(null);
  const [hasRecovery, setHasRecovery] = useState(false);
  const [pendingRecoveryKey, setPendingRecoveryKey] = useState<string | null>(null);
  const nextNotice = useRef(1);

  const pushNotice = useCallback((tone: Notice["tone"], text: string) => {
    const id = nextNotice.current++;
    setNotices((n) => [...n, { id, tone, text }]);
  }, []);

  const goLocked = useCallback(() => {
    setAudit(null);
    setPendingRecoveryKey(null); // mai a schermo ad archivio bloccato
    setPhase((p) => (p === "setup" ? p : "locked"));
    setSessionKey((k) => k + 1);
  }, []);

  // stato iniziale ed eventi di Rust
  useEffect(() => {
    setLockedHandler(goLocked);
    let alive = true;
    const unlisten: (() => void)[] = [];
    (async () => {
      try {
        const s = await api.status();
        if (!alive) return;
        setPhase(!s.initialized ? "setup" : "locked");
        setHasRecovery(s.hasRecovery);
        if (s.unlocked) await api.lock().catch(() => {}); // riavvio della finestra: si riparte bloccati
      } catch (e) {
        if (!alive) return;
        setStartupError((e as CommandError).message);
        setPhase("unavailable");
        return;
      }
      unlisten.push(await on(EVENTS.vaultLocked, goLocked));
      unlisten.push(
        await on<{ message: string }>(EVENTS.backupError, (p) =>
          pushNotice("warning", `Copia di sicurezza del database non salvata: ${p.message}`),
        ),
      );
      unlisten.push(
        await on<MaintenanceReport>(EVENTS.maintenanceReport, (r) => {
          const pending = r.failedFiles + r.deferredFiles;
          if (pending > 0)
            pushNotice(
              "warning",
              `Pulizia del cestino: ${pending === 1 ? "1 file non ancora eliminato" : `${pending} file non ancora eliminati`}, verrà completata al prossimo sblocco.`,
            );
        }),
      );
      unlisten.push(
        await on<{ message: string }>(EVENTS.maintenanceError, (p) => pushNotice("warning", `Manutenzione non riuscita: ${p.message}`)),
      );
    })();
    return () => {
      alive = false;
      unlisten.forEach((u) => u());
    };
  }, [goLocked, pushNotice]);

  // keep_alive su input reale, mai su timer fisso
  useEffect(() => {
    if (phase !== "unlocked") return;
    let last = 0;
    const onInput = () => {
      const now = Date.now();
      if (now - last < KEEP_ALIVE_EVERY_MS) return;
      last = now;
      api.keepAlive().catch(() => {}); // LOCKED è già gestito da `call`
    };
    const evs = ["pointermove", "pointerdown", "keydown", "wheel"] as const;
    evs.forEach((e) => window.addEventListener(e, onInput, { passive: true }));
    return () => evs.forEach((e) => window.removeEventListener(e, onInput));
  }, [phase, sessionKey]);

  // aggiornamenti: un controllo per avvio dell'app, dopo il primo sblocco, in background.
  // Offline o server lento: nessun messaggio (il controllo a mano è in Impostazioni).
  const updateChecked = useRef(false);
  const checkUpdatesOnce = useCallback(() => {
    if (updateChecked.current) return;
    updateChecked.current = true;
    void (async () => {
      try {
        if (!(await api.getPreferences()).checkUpdatesOnStart) return;
        const u = await api.checkUpdate();
        if (u)
          pushNotice(
            "info",
            `È disponibile la versione ${u.version} di MedNagement (ora c'è la ${u.currentVersion}). Per installarla: Impostazioni → Aggiornamenti.`,
          );
      } catch {
        // silenzioso: non deve mai disturbare il lavoro
      }
    })();
  }, [pushNotice]);

  const afterUnlock = useCallback(
    (info: UnlockInfo) => {
      setAudit(info);
      setSessionKey((k) => k + 1);
      setPhase("unlocked");
      checkUpdatesOnce();
    },
    [checkUpdatesOnce],
  );

  const setup = useCallback(
    async (password: string) => {
      const info = await api.setupVault(password);
      afterUnlock(info);
      if (info.recoveryKey) {
        setHasRecovery(true);
        setPendingRecoveryKey(info.recoveryKey);
      }
    },
    [afterUnlock],
  );
  const unlock = useCallback(
    async (password: string) => {
      afterUnlock(await api.unlock(password));
      if (!hasRecovery)
        pushNotice("warning", "Questo archivio non ha una chiave di recupero: creala in Impostazioni, così potrai rientrare anche se dimentichi la password.");
    },
    [afterUnlock, hasRecovery, pushNotice],
  );
  const recover = useCallback(
    async (recoveryKey: string, newPassword: string) => {
      afterUnlock(await api.recoverVault(recoveryKey, newPassword));
      pushNotice(
        "info",
        "Password cambiata con la chiave di recupero. La chiave resta valida: se qualcun altro può averla vista, generane una nuova in Impostazioni.",
      );
    },
    [afterUnlock, pushNotice],
  );
  const showRecoveryKey = useCallback((key: string) => {
    setHasRecovery(true);
    setPendingRecoveryKey(key);
  }, []);
  const confirmRecoveryKey = useCallback(() => setPendingRecoveryKey(null), []);

  const lock = useCallback(async () => {
    goLocked(); // prima si nasconde tutto, poi si chiede a Rust di chiudere
    try {
      await api.lock();
    } catch (e) {
      const err = e as CommandError;
      if (err.code !== "LOCKED") pushNotice("warning", `Archivio bloccato, ma: ${err.message}`);
    }
  }, [goLocked, pushNotice]);

  const dismissNotice = useCallback((id: number) => setNotices((n) => n.filter((x) => x.id !== id)), []);

  const value = useMemo(
    () => ({
      phase, sessionKey, audit, notices, startupError, hasRecovery, pendingRecoveryKey,
      showRecoveryKey, confirmRecoveryKey, setup, unlock, recover, lock, dismissNotice,
    }),
    [
      phase, sessionKey, audit, notices, startupError, hasRecovery, pendingRecoveryKey,
      showRecoveryKey, confirmRecoveryKey, setup, unlock, recover, lock, dismissNotice,
    ],
  );
  return <SessionContext.Provider value={value}>{children}</SessionContext.Provider>;
}

export function useSession(): Session {
  const s = useContext(SessionContext);
  if (!s) throw new Error("useSession fuori da SessionProvider");
  return s;
}
