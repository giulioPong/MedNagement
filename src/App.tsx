import { useState } from "react";
import type { DocumentInfo, Patient } from "./api/types";
import { AuditBanner, Notices } from "./components/Notices";
import { Home } from "./screens/Home";
import { LockScreen } from "./screens/LockScreen";
import { PatientForm } from "./screens/PatientForm";
import { PatientScreen } from "./screens/PatientScreen";
import { SessionProvider, useSession } from "./session/SessionContext";

type View =
  | { kind: "home" }
  | { kind: "patient"; id: string }
  | { kind: "new" }
  | { kind: "edit"; patient: Patient }
  | { kind: "document"; doc: DocumentInfo; patientId: string };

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
          onOpenDocument={(doc) => setView({ kind: "document", doc, patientId: view.id })}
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
    case "document":
      content = (
        <section className="placeholder">
          <p>Il visualizzatore di “{view.doc.originalFilename}” arriva nel prossimo passo.</p>
          <button type="button" className="button" onClick={() => openPatient(view.patientId)} autoFocus>
            Torna alla scheda
          </button>
        </section>
      );
      break;
  }

  return (
    <div className="app">
      <header className="topbar">
        <span className="brand">Archivio dello studio</span>
        <nav aria-label="Sezioni">
          <button type="button" className="nav-link" aria-current="page" onClick={home}>
            Pazienti
          </button>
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
