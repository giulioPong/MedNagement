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
import { errorMessage, toCommandError, setLockedHandler, on } from "../api/client";
import { api, EVENTS } from "../api/commands";
import type { MaintenanceReport, PhoneStatus, UnlockInfo } from "../api/types";
import { hasUnsavedChanges } from "../unsaved";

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
  /** Secondi al blocco per inattività, solo nell'ultimo minuto. */
  idleSeconds: number | null;
  startupError: string | null;
  /** Esiste una chiave di recupero per questo archivio. */
  hasRecovery: boolean;
  /** Chiave di recupero appena generata, da mostrare (una volta). Vale solo dopo la conferma. */
  pendingRecoveryKey: string | null;
  /** `confirm`: cosa attiva la chiave, se non è una semplice rigenerazione. */
  showRecoveryKey: (key: string, confirm?: () => Promise<void>) => void;
  confirmRecoveryKey: () => Promise<void>;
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
  const [idleSeconds, setIdleSeconds] = useState<number | null>(null);
  /** Bozze perse con l'ultimo blocco: `asked` se è stato l'utente a bloccare, e quindi lo sa già. */
  /** Una chiave di recupero era a schermo, non confermata, quando l'archivio si è bloccato. */
  const keyShown = useRef(false);
  const keyDropped = useRef(false);
  const confirmKey = useRef<() => Promise<void>>(() => api.confirmRecoveryKey());
  const isUnlocked = useRef(false);
  // il controllo in sottofondo può finire prima che arrivi la risposta dello sblocco
  const lateAudit = useRef<UnlockInfo | null>(null);
  const draftLoss = useRef<"none" | "lost" | "asked">("none");

  const pushNotice = useCallback((tone: Notice["tone"], text: string) => {
    const id = nextNotice.current++;
    setNotices((n) => [...n, { id, tone, text }]);
  }, []);

  const goLocked = useCallback(() => {
    if (draftLoss.current === "none" && hasUnsavedChanges()) draftLoss.current = "lost";
    setIdleSeconds(null);
    setAudit(null);
    lateAudit.current = null;
    if (keyShown.current) keyDropped.current = true;
    keyShown.current = false;
    setPendingRecoveryKey(null); // mai a schermo ad archivio bloccato
    setPhase((p) => (p === "setup" ? p : "locked"));
    // il blocco si annuncia anche più volte (pulsante, evento, risposte LOCKED in ritardo): solo la
    // prima rifà la schermata, le altre cancellerebbero la password che si sta già scrivendo
    if (isUnlocked.current) setSessionKey((k) => k + 1);
    isUnlocked.current = false;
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
        setStartupError(errorMessage(e));
        setPhase("unavailable");
        return;
      }
      unlisten.push(await on(EVENTS.vaultLocked, goLocked));
      // il telefono si accorge del blocco per primo: la scheda sparisce senza aspettare l'altro avviso
      unlisten.push(
        await on<PhoneStatus>(EVENTS.phoneStatus, (s) => {
          if (s.ended === "locked") goLocked();
        }),
      );
      unlisten.push(await on<number | null>(EVENTS.idleWarning, setIdleSeconds));
      unlisten.push(
        await on<{ message: string }>(EVENTS.backupError, (p) =>
          pushNotice("warning", `Copia di sicurezza del database non salvata: ${p.message}`),
        ),
      );
      unlisten.push(
        await on<MaintenanceReport>(EVENTS.maintenanceReport, (r) => {
          if (r.autoPurged > 0)
            pushNotice(
              "info",
              `Svuotamento automatico del cestino: ${r.autoPurged === 1 ? "eliminato 1 elemento" : `eliminati ${r.autoPurged} elementi`} rimasti nel cestino oltre il tempo scelto.`,
            );
        }),
      );
      unlisten.push(
        await on<{ message: string }>(EVENTS.maintenanceError, (p) => pushNotice("warning", `Manutenzione non riuscita: ${p.message}`)),
      );
      unlisten.push(
        await on<UnlockInfo>(EVENTS.auditWarning, (info) => {
          lateAudit.current = info;
          setAudit(info);
        }),
      );
    })();
    return () => {
      alive = false;
      unlisten.forEach((u) => u());
    };
  }, [goLocked, pushNotice]);

  // il conto alla rovescia scorre qui; Rust lo corregge ogni pochi secondi e decide il blocco
  const counting = idleSeconds !== null;
  useEffect(() => {
    if (!counting) return;
    const t = setInterval(() => setIdleSeconds((s) => (s === null ? s : Math.max(0, s - 1))), 1000);
    return () => clearInterval(t);
  }, [counting]);

  // keep_alive su input reale, mai su timer fisso
  useEffect(() => {
    if (phase !== "unlocked") return;
    let last = 0;
    const onInput = () => {
      const now = Date.now();
      // con l'avviso a schermo si rinnova subito, anche se l'ultimo rinnovo è recente
      if (now - last < (counting ? 1000 : KEEP_ALIVE_EVERY_MS)) return;
      last = now;
      api.keepAlive().then(
        () => setIdleSeconds(null),
        () => {}, // LOCKED è già gestito da `call`
      );
    };
    const evs = ["pointermove", "pointerdown", "keydown", "wheel"] as const;
    evs.forEach((e) => window.addEventListener(e, onInput, { passive: true }));
    return () => evs.forEach((e) => window.removeEventListener(e, onInput));
  }, [phase, sessionKey, counting]);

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
    (info: UnlockInfo, recovery = hasRecovery) => {
      setAudit(lateAudit.current ?? info);
      setSessionKey((k) => k + 1);
      isUnlocked.current = true;
      setPhase("unlocked");
      checkUpdatesOnce();
      if (draftLoss.current === "lost")
        pushNotice("warning", "L'archivio si è bloccato mentre c'erano modifiche non salvate, che sono andate perse. Controlla l'ultima cosa che stavi scrivendo.");
      draftLoss.current = "none";
      if (keyDropped.current)
        pushNotice(
          "warning",
          "La chiave di recupero mostrata prima del blocco non era stata confermata e non vale: se l'hai stampata, butta il foglio. " +
            (recovery
              ? "Vale ancora quella di prima; per cambiarla generane un'altra in Impostazioni."
              : "L'archivio non ha una chiave di recupero: creala in Impostazioni, così potrai rientrare anche se dimentichi la password."),
        );
      else if (!info.recoveryKey && !recovery)
        pushNotice("warning", "Questo archivio non ha una chiave di recupero: creala in Impostazioni, così potrai rientrare anche se dimentichi la password.");
      keyDropped.current = false;
    },
    [checkUpdatesOnce, pushNotice, hasRecovery],
  );

  const showRecoveryKey = useCallback((key: string, confirm: () => Promise<void> = () => api.confirmRecoveryKey()) => {
    confirmKey.current = confirm;
    keyShown.current = true;
    setPendingRecoveryKey(key);
  }, []);

  const setup = useCallback(
    async (password: string) => {
      const info = await api.setupVault(password);
      afterUnlock(info);
      if (info.recoveryKey) showRecoveryKey(info.recoveryKey);
    },
    [afterUnlock, showRecoveryKey],
  );
  const unlock = useCallback(
    async (password: string) => {
      // l'archivio può essere cambiato dopo l'avvio (ripristino da una copia): si rilegge se ha
      // una chiave di recupero, anche per "Password dimenticata?" se la password è sbagliata
      const recovery = await api.status().then((s) => s.hasRecovery, () => hasRecovery);
      setHasRecovery(recovery);
      afterUnlock(await api.unlock(password), recovery);
    },
    [afterUnlock, hasRecovery],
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
  const confirmRecoveryKey = useCallback(async () => {
    await confirmKey.current();
    // anche se intanto l'archivio si è bloccato: la conferma è arrivata, la chiave vale
    keyShown.current = false;
    keyDropped.current = false;
    setHasRecovery(true);
    setPendingRecoveryKey(null);
  }, []);

  const lock = useCallback(async () => {
    draftLoss.current = "asked"; // la domanda sulle bozze c'è già stata
    goLocked(); // prima si nasconde tutto, poi si chiede a Rust di chiudere
    try {
      await api.lock();
    } catch (e) {
      const err = toCommandError(e);
      if (err.code !== "LOCKED") pushNotice("warning", `Archivio bloccato, ma: ${err.message}`);
    }
  }, [goLocked, pushNotice]);

  const dismissNotice = useCallback((id: number) => setNotices((n) => n.filter((x) => x.id !== id)), []);

  const value = useMemo(
    () => ({
      phase, sessionKey, audit, notices, idleSeconds, startupError, hasRecovery, pendingRecoveryKey,
      showRecoveryKey, confirmRecoveryKey, setup, unlock, recover, lock, dismissNotice,
    }),
    [
      phase, sessionKey, audit, notices, idleSeconds, startupError, hasRecovery, pendingRecoveryKey,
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
