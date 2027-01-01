import { useEffect, useRef, useState } from "react";
import type { Patient } from "./api/types";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { PhoneButton, PhoneDialog } from "./components/PhoneDialog";
import { RecoveryKeyDialog } from "./components/RecoveryKeyDialog";
import { AuditBanner, Notices } from "./components/Notices";
import { AgendaScreen } from "./screens/AgendaScreen";
import { Home } from "./screens/Home";
import { ImportWizard } from "./screens/ImportWizard";
import { ExternalLinkDialog } from "./components/ExternalLinkDialog";
import { IdleWarning } from "./components/IdleWarning";
import { LockScreen } from "./screens/LockScreen";
import { PatientForm } from "./screens/PatientForm";
import { PatientScreen } from "./screens/PatientScreen";
import { SettingsScreen } from "./screens/SettingsScreen";
import { StatsScreen } from "./screens/StatsScreen";
import { TrashScreen } from "./screens/TrashScreen";
import { PhoneProvider, usePhone } from "./session/PhoneContext";
import { SessionProvider, useSession } from "./session/SessionContext";
import { NO_FILTERS } from "./filters";
import { useAgendaOn, useStudioName } from "./preferences";
import { confirmDiscard } from "./unsaved";

// "stats" è la pagina iniziale (si apre dopo lo sblocco, e dal logo); "home" è la ricerca
// dei pazienti, la sezione "Pazienti".
type View =
  | { kind: "home" }
  | { kind: "patient"; id: string }
  | { kind: "new" }
  | { kind: "edit"; patient: Patient }
  | { kind: "agenda" }
  | { kind: "trash" }
  | { kind: "stats" }
  | { kind: "import" }
  | { kind: "settings" };

type Section = "patients" | "agenda" | "trash" | "settings";
const SECTIONS: { id: Section; label: string }[] = [
  { id: "agenda", label: "Agenda" },
  { id: "patients", label: "Pazienti" },
  { id: "trash", label: "Cestino" },
  { id: "settings", label: "Impostazioni" },
];

/** Sezione evidenziata nella barra; nessuna sulla pagina iniziale (lì è il logo). */
function sectionOf(v: View): Section | null {
  if (v.kind === "stats") return null;
  // l'importazione si apre dalle Impostazioni: resta evidenziata quella sezione
  if (v.kind === "import") return "settings";
  return v.kind === "agenda" || v.kind === "trash" || v.kind === "settings" ? v.kind : "patients";
}

/** Pulsante del telefono e, quando serve, la sua finestra. */
function PhoneLinkControl() {
  const { dialogOpen } = usePhone();
  return (
    <>
      <PhoneButton />
      {dialogOpen && <PhoneDialog />}
    </>
  );
}

/** Interfaccia dell'archivio aperto. Ricreata da zero a ogni sblocco (key = sessionKey). */
function UnlockedApp() {
  const { lock, hasRecovery, pendingRecoveryKey, confirmRecoveryKey } = useSession();
  const studioName = useStudioName();
  const agendaOn = useAgendaOn();
  const [view, setView] = useState<View>({ kind: "stats" });
  const [query, setQuery] = useState(""); // resta tornando dalla scheda alla ricerca
  const [filters, setFilters] = useState(NO_FILTERS); // come la ricerca; spenti a ogni sblocco
  const [focusSearch, setFocusSearch] = useState(0); // cambia → la ricerca prende il focus
  const mainRef = useRef<HTMLElement>(null);

  // Ogni cambio di schermata smonta quella attuale: con una bozza aperta si chiede prima.
  // Fanno eccezione il salvataggio riuscito (la bozza è salvata) e il ripristino dopo un errore.
  const navigate = (next: View) => {
    void confirmDiscard().then((ok) => ok && setView(next));
  };
  const home = () => navigate({ kind: "home" });

  // Ctrl+F da qualsiasi schermata: torna alla ricerca, con il testo selezionato. Non con una
  // finestra modale aperta (viewer, caricamento, conferme): lì il tasto non deve portare via.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.key.toLowerCase() !== "f" || e.altKey) return;
      e.preventDefault(); // niente barra di ricerca della WebView
      if (document.querySelector("dialog[open]")) return;
      void confirmDiscard().then((ok) => {
        if (!ok) return;
        setView({ kind: "home" });
        setFocusSearch((n) => n + 1);
      });
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  // Ogni schermata nuova parte dall'alto: con la barra a scomparsa si può cambiare sezione anche
  // a metà pagina, e la schermata nuova non deve aprirsi alla stessa altezza della precedente.
  const screenKey = view.kind === "patient" ? `patient-${view.id}` : view.kind;
  useEffect(() => {
    document.documentElement.scrollTop = 0;
  }, [screenKey]);
  const openPatient = (id: string) => navigate({ kind: "patient", id });
  /** Dopo il salvataggio del modulo: niente domanda, le modifiche sono salvate. */
  const showSaved = (id: string) => setView({ kind: "patient", id });

  let content;
  switch (view.kind) {
    case "home":
      content = (
        <Home
          query={query}
          onQueryChange={setQuery}
          filters={filters}
          onFiltersChange={setFilters}
          onOpen={openPatient}
          onNew={() => navigate({ kind: "new" })}
          focusSignal={focusSearch}
        />
      );
      break;
    case "patient":
      content = (
        <PatientScreen
          key={view.id}
          id={view.id}
          onBack={home}
          onEdit={(patient) => navigate({ kind: "edit", patient })}
        />
      );
      break;
    case "new":
      content = <PatientForm onSaved={showSaved} onCancel={home} onOpenExisting={openPatient} />;
      break;
    case "edit":
      content = (
        <PatientForm
          patient={view.patient}
          onSaved={showSaved}
          onCancel={() => openPatient(view.patient.id)}
          onOpenExisting={openPatient}
        />
      );
      break;
    case "agenda":
      content = <AgendaScreen onOpenPatient={openPatient} />;
      break;
    case "trash":
      content = <TrashScreen onOpenPatient={openPatient} />;
      break;
    case "stats":
      content = (
        <StatsScreen
          onSearch={() => {
            navigate({ kind: "home" });
            setFocusSearch((n) => n + 1);
          }}
          onNew={() => navigate({ kind: "new" })}
          onOpenPatient={openPatient}
          onAgenda={agendaOn ? () => navigate({ kind: "agenda" }) : undefined}
        />
      );
      break;
    case "import":
      content = <ImportWizard onOpenPatient={openPatient} onBack={() => navigate({ kind: "settings" })} />;
      break;
    case "settings":
      content = <SettingsScreen onOpenPatient={openPatient} onImport={() => navigate({ kind: "import" })} />;
      break;
  }
  const current = sectionOf(view);
  // la scheda che il telefono collegato segue: resta quella anche mentre se ne modificano i dati
  const openId = view.kind === "patient" ? view.id : view.kind === "edit" ? view.patient.id : null;
  const go = (s: Section) => navigate(s === "patients" ? { kind: "home" } : { kind: s });

  return (
    <PhoneProvider patientId={openId} screen={view.kind}>
      <ExternalLinkDialog />
      <div className="app">
        <a
          href="#contenuto"
          className="skip-link"
          onClick={(e) => {
            e.preventDefault();
            mainRef.current?.focus();
          }}
        >
          Salta al contenuto
        </a>
        <div className="peek-zone" aria-hidden="true" />
        <header className="topbar">
          <button
            type="button"
            className="brand"
            title="Pagina iniziale"
            aria-current={view.kind === "stats" ? "page" : undefined}
            onClick={() => navigate({ kind: "stats" })}
          >
            MedNagement
            {studioName && <span className="brand-studio">{studioName}</span>}
          </button>
          <nav aria-label="Sezioni">
            {SECTIONS.filter((s) => agendaOn || s.id !== "agenda").map((s) => (
              <button
                key={s.id}
                type="button"
                className="nav-link"
                aria-current={current === s.id ? "page" : undefined}
                onClick={() => go(s.id)}
              >
                {s.label}
              </button>
            ))}
          </nav>
          <PhoneLinkControl />
          <button type="button" className="button lock-button" onClick={() => void confirmDiscard().then((ok) => (ok ? lock() : undefined))}>
            <svg className="bar-icon" viewBox="0 0 16 16" aria-hidden="true">
              <rect x="3" y="7" width="10" height="7.5" rx="1.75" />
              <path d="M5.25 7V4.5a2.75 2.75 0 0 1 5.5 0V7" />
            </svg>
            Blocca archivio
          </button>
        </header>
        <AuditBanner />
        <main className="content" id="contenuto" tabIndex={-1} ref={mainRef}>
          <Notices />
          <ErrorBoundary resetKey={screenKey} onReset={() => setView({ kind: "stats" })}>
            {/* la chiave rimonta il contenitore a ogni schermata nuova: così parte la sua entrata */}
            <div className="screen" key={screenKey}>
              {content}
            </div>
          </ErrorBoundary>
        </main>
        {pendingRecoveryKey && <RecoveryKeyDialog recoveryKey={pendingRecoveryKey} replaces={hasRecovery} onConfirm={confirmRecoveryKey} />}
      </div>
    </PhoneProvider>
  );
}

function Root() {
  const { phase, sessionKey, startupError } = useSession();
  switch (phase) {
    case "loading":
      return (
        <div className="splash" role="status" aria-live="polite">
          <p className="brand">MedNagement</p>
          <p>
            <span className="spinner" aria-hidden="true" /> Apertura dell'archivio…
          </p>
        </div>
      );
    case "unavailable":
      return (
        <div className="lock">
          <div className="lock-panel">
            <h1>Archivio non disponibile</h1>
            <p className="callout danger">{startupError}</p>
          </div>
        </div>
      );
    case "setup":
      return <LockScreen key={`setup-${sessionKey}`} mode="setup" />;
    case "locked":
      return <LockScreen key={`lock-${sessionKey}`} mode="unlock" />;
    case "unlocked":
      return (
        <>
          <UnlockedApp key={sessionKey} />
          <IdleWarning />
        </>
      );
  }
}

export default function App() {
  return (
    <ErrorBoundary>
      <SessionProvider>
        <Root />
      </SessionProvider>
    </ErrorBoundary>
  );
}
