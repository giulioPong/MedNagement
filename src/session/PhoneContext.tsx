// Collegamento con il telefono ("Collega telefono", in alto): uno solo, per tutto l'archivio
// aperto. Il telefono segue la scheda aperta qui (`patientId`) senza un nuovo codice. Vive
// finché non si preme "Disconnetti", qui o sul telefono, o finché l'archivio non si blocca.

import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { errorMessage, on } from "../api/client";
import { api, EVENTS } from "../api/commands";
import type { PhoneLink, PhoneStatus } from "../api/types";

/** Quante cose sono arrivate dal telefono in una scheda: quando cambia, la scheda si ricarica. */
export interface PhoneArrivals {
  files: number;
  updates: number;
}
const NO_ARRIVALS: PhoneArrivals = { files: 0, updates: 0 };

interface Phone {
  link: PhoneLink | null;
  status: PhoneStatus | null;
  error: string | null;
  /** Nome della scheda mostrata sul telefono; null se qui non ce n'è una aperta. */
  patientName: string | null;
  arrivals: Record<string, PhoneArrivals>;
  dialogOpen: boolean;
  openDialog: () => void;
  closeDialog: () => void;
  /** Codice nuovo (chiude l'eventuale collegamento precedente). */
  start: () => void;
  disconnect: () => void;
  /** La scheda aperta è cambiata senza cambiare schermata (ripristinata dal cestino). */
  refreshPatient: () => void;
}

const PhoneContext = createContext<Phone | null>(null);

interface Live {
  status: PhoneStatus | null;
  arrivals: Record<string, PhoneArrivals>;
}

/** Gli avvisi di un collegamento vecchio, arrivati in ritardo, si ignorano. */
function receive(prev: Live, next: PhoneStatus): Live {
  if (prev.status && next.session < prev.status.session) return prev;
  const same = prev.status?.session === next.session ? prev.status : null;
  const files = next.received - (same?.received ?? 0);
  const updates = next.updates - (same?.updates ?? 0);
  if (!next.patientId || (files <= 0 && updates <= 0)) return { ...prev, status: next };
  const before = prev.arrivals[next.patientId] ?? NO_ARRIVALS;
  return {
    status: next,
    arrivals: { ...prev.arrivals, [next.patientId]: { files: before.files + files, updates: before.updates + updates } },
  };
}

/** `screen`: schermata attuale; tornando dalla modifica dei dati il nome può essere cambiato. */
export function PhoneProvider(props: { patientId: string | null; screen: string; children: ReactNode }) {
  const [link, setLink] = useState<PhoneLink | null>(null);
  const [live, setLive] = useState<Live>({ status: null, arrivals: {} });
  const [error, setError] = useState<string | null>(null);
  const [patientName, setPatientName] = useState<string | null>(null);
  const [dialogOpen, setDialogOpen] = useState(false);
  const starting = useRef(false);
  const { status, arrivals } = live;

  useEffect(() => {
    let off: (() => void) | null = null;
    let gone = false;
    void on<PhoneStatus>(EVENTS.phoneStatus, (s) => {
      setLive((prev) => receive(prev, s));
      // qualcosa non va: si dice subito, anche con la finestra chiusa
      if (s.ended === "tooManyFailures" || s.ended === "failed") setDialogOpen(true);
    }).then((u) => (gone ? u() : (off = u)));
    return () => {
      gone = true;
      off?.();
    };
  }, []);

  // Una alla volta e in ordine: cambiando scheda in fretta, l'ultima aperta deve restare l'ultima.
  const queue = useRef<Promise<unknown>>(Promise.resolve());
  const wanted = useRef(0);
  const [refresh, setRefresh] = useState(0);
  const refreshPatient = useCallback(() => setRefresh((n) => n + 1), []);
  const updates = status?.updates ?? 0; // dal telefono si correggono anche nome e cognome
  useEffect(() => {
    const mine = ++wanted.current;
    queue.current = queue.current.then(async () => {
      if (mine !== wanted.current) return;
      const name = await api.phonePatient(props.patientId).catch(() => null);
      if (mine === wanted.current) setPatientName(name);
    });
  }, [props.patientId, props.screen, refresh, updates]);

  const start = useCallback(() => {
    if (starting.current) return;
    starting.current = true;
    setError(null);
    setLink(null);
    void (async () => {
      try {
        const l = await api.phoneStart();
        setLink(l);
        setLive((prev) =>
          prev.status?.session === l.session
            ? prev
            : { ...prev, status: { session: l.session, active: true, paired: false, online: false, patientId: null, received: 0, updates: 0, ended: null } },
        );
      } catch (e) {
        setError(errorMessage(e));
      } finally {
        starting.current = false;
      }
    })();
  }, []);

  const session = status?.session ?? null;
  const active = status?.active ?? false;
  const paired = status?.paired ?? false;
  const disconnect = useCallback(() => {
    setDialogOpen(false);
    if (session !== null) void api.phoneStop(session).catch(() => {});
  }, [session]);
  const openDialog = useCallback(() => {
    setDialogOpen(true);
    if (!active) start();
  }, [active, start]);
  // chiudere prima che un telefono si colleghi annulla il codice; dopo, il collegamento resta
  const closeDialog = useCallback(() => {
    if (active && !paired) disconnect();
    else setDialogOpen(false);
  }, [active, paired, disconnect]);

  // codice arrivato dopo che la finestra è già stata chiusa: non resta acceso da solo
  useEffect(() => {
    if (active && !paired && !dialogOpen) disconnect();
  }, [active, paired, dialogOpen, disconnect]);

  const value = useMemo(
    () => ({ link, status, error, patientName, arrivals, dialogOpen, openDialog, closeDialog, start, disconnect, refreshPatient }),
    [link, status, error, patientName, arrivals, dialogOpen, openDialog, closeDialog, start, disconnect, refreshPatient],
  );
  return <PhoneContext.Provider value={value}>{props.children}</PhoneContext.Provider>;
}

export function usePhone(): Phone {
  const p = useContext(PhoneContext);
  if (!p) throw new Error("usePhone fuori da PhoneProvider");
  return p;
}

/** Cambia a ogni modifica salvata dal telefono, in qualunque scheda: per chi mostra l'agenda. */
export function usePhoneUpdates(): number {
  return useContext(PhoneContext)?.status?.updates ?? 0;
}

/** Chiama `onFiles` e `onUpdates` quando dal telefono arriva qualcosa per quella scheda. */
export function usePhoneArrivals(patientId: string, onFiles: () => void, onUpdates: () => void) {
  const now = usePhone().arrivals[patientId] ?? NO_ARRIVALS;
  const seen = useRef(now);
  const run = useRef({ onFiles, onUpdates });
  run.current = { onFiles, onUpdates };
  useEffect(() => {
    const before = seen.current;
    seen.current = now;
    if (now.files > before.files) run.current.onFiles();
    if (now.updates > before.updates) run.current.onUpdates();
  }, [now]);
}
