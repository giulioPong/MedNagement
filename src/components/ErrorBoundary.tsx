import { Component, type ErrorInfo, type ReactNode } from "react";
import { reportError, scrub } from "../errorReporting";
import { ReportProblemDialog } from "./ReportProblem";

/**
 * Un errore di rendering non deve lasciare una finestra bianca: si mostra cosa è successo e
 * come proseguire. I dati non sono in gioco (stanno in Rust); si perde solo la schermata.
 * Con `resetKey` diversa (es. cambio di schermata) il boundary riparte da zero.
 */
export class ErrorBoundary extends Component<
  { children: ReactNode; resetKey?: string; onReset?: () => void },
  { error: Error | null; key?: string; reporting?: boolean }
> {
  state: { error: Error | null; key?: string; reporting?: boolean } = {
    error: null,
    key: this.props.resetKey,
  };

  static getDerivedStateFromError(error: Error) {
    return { error };
  }

  static getDerivedStateFromProps(
    props: { resetKey?: string },
    state: { error: Error | null; key?: string },
  ) {
    return props.resetKey !== state.key
      ? { error: null, key: props.resetKey, reporting: false }
      : null;
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("Errore nell'interfaccia:", error, info.componentStack);
    reportError("react", error, info.componentStack);
  }

  render() {
    if (!this.state.error) return this.props.children;
    return (
      <section className="crash" role="alert">
        <h1>Questa schermata non si è caricata</h1>
        <p>
          Si è verificato un errore nell'interfaccia. I dati dell'archivio non
          sono stati toccati.{" "}
          {this.props.onReset ? "Puoi tornare alla pagina iniziale e riaprire da lì quello che stavi facendo." : "Puoi riprovare."}
        </p>
        <p className="hint">Dettaglio tecnico: {this.state.error.message}</p>
        <div className="row">
          <button
            type="button"
            className="button primary"
            onClick={() => {
              this.setState({ error: null });
              this.props.onReset?.();
            }}
          >
            {this.props.onReset ? "Torna alla pagina iniziale" : "Riprova"}
          </button>
          <button
            type="button"
            className="button"
            onClick={() => this.setState({ reporting: true })}
          >
            Segnala il problema…
          </button>
        </div>
        {this.state.reporting && (
          <ReportProblemDialog
            // il messaggio dell'errore, ripulito come nei log: niente dati dei pazienti
            initialText={`Si è aperta la schermata "Questa schermata non si è caricata" (${scrub(this.state.error.message, 300)}).\nStavo: `}
            onClose={() => this.setState({ reporting: false })}
          />
        )}
      </section>
    );
  }
}
