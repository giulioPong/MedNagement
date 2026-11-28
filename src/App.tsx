import { useState } from "react";
import type { Patient } from "./api/types";
import { AuditBanner, Notices } from "./components/Notices";
import { Home } from "./screens/Home";
import { ImportWizard } from "./screens/ImportWizard";
import { LockScreen } from "./screens/LockScreen";
import { PatientForm } from "./screens/PatientForm";
import { PatientScreen } from "./screens/PatientScreen";
import { SettingsScreen } from "./screens/SettingsScreen";
import { TrashScreen } from "./screens/TrashScreen";
import { SessionProvider, useSession } from "./session/SessionContext";

type View =
  | { kind: "home" }
  | { kind: "patient"; id: string }
  | { kind: "new" }
  | { kind: "edit"; patient: Patient }
  | { kind: "trash" }
  | { kind: "import" }
  | { kind: "settings" };

type Section = "patients" | "trash" | "import" | "settings";
const SECTIONS: { id: Section; label: string }[] = [
  { id: "patients", label: "Pazienti" },
  { id: "trash", label: "Cestino" },
  { id: "import", label: "Importa archivio" },
  { id: "settings", label: "Impostazioni" },
];

function sectionOf(v: View): Section {
  return v.kind === "trash" || v.kind === "import" || v.kind === "settings" ? v.kind : "patients";
}

/** Interfaccia dell'archivio aperto. Ricreata da zero a ogni sblocco (key = sessionKey). */
function UnlockedApp() {
  const { lock } = useSession();
  const [view, setView] = useState<View>({ kind: "home" });
  const [query, setQuery] = useState(""); // resta tornando dalla scheda alla ricerca

  const home = () => setView({ kind: "home" });
  const openPatient = (id: string) => setView({ kind: "patient", id });

  let content;
  switch (view.kind) {
    case "home":
      content = <Home query={query} onQueryChange={setQuery} onOpen={openPatient} onNew={() => setView({ kind: "new" })} />;
      break;
    case "patient":
      content = (
        <PatientScreen
          key={view.id}
          id={view.id}
          onBack={home}
          onEdit={(patient) => setView({ kind: "edit", patient })}
        />
      );
      break;
    case "new":
      content = <PatientForm onSaved={openPatient} onCancel={home} onOpenExisting={openPatient} />;
      break;
    case "edit":
      content = (
        <PatientForm
          patient={view.patient}
          onSaved={openPatient}
          onCancel={() => openPatient(view.patient.id)}
          onOpenExisting={openPatient}
        />
      );
      break;
    case "trash":
      content = <TrashScreen onOpenPatient={openPatient} />;
      break;
    case "import":
      content = <ImportWizard onOpenPatient={openPatient} />;
      break;
    case "settings":
      content = <SettingsScreen />;
      break;
  }
  const current = sectionOf(view);
  const go = (s: Section) => setView(s === "patients" ? { kind: "home" } : { kind: s });

  return (
    <div className="app">
      <header className="topbar">
        <span className="brand">Archivio dello studio</span>
        <nav aria-label="Sezioni">
          {SECTIONS.map((s) => (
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
        <button type="button" className="button lock-button" onClick={() => void lock()}>
          Blocca archivio
        </button>
      </header>
      <AuditBanner />
      <main className="content">
        <Notices />
        {content}
      </main>
    </div>
  );
}

function Root() {
  const { phase, sessionKey, startupError } = useSession();
  switch (phase) {
    case "loading":
      return <div className="splash" aria-busy="true" />;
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
      return <UnlockedApp key={sessionKey} />;
  }
}

export default function App() {
  return (
    <SessionProvider>
      <Root />
    </SessionProvider>
  );
}
