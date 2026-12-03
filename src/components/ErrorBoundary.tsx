import { Component, type ErrorInfo, type ReactNode } from "react";
import { reportError } from "../errorReporting";

/**
 * Un errore di rendering non deve lasciare una finestra bianca: si mostra cosa è successo e
 * come proseguire. I dati non sono in gioco (stanno in Rust); si perde solo la schermata.
 * Con `resetKey` diversa (es. cambio di schermata) il boundary riparte da zero.
 */
export class ErrorBoundary extends Component<
  { children: ReactNode; resetKey?: string; onReset?: () => void },
  { error: Error | null; key?: string }
> {
  state: { error: Error | null; key?: string } = { error: null, key: this.props.resetKey };

  static getDerivedStateFromError(error: Error) {
    return { error };
  }

  static getDerivedStateFromProps(props: { resetKey?: string }, state: { error: Error | null; key?: string }) {
    return props.resetKey !== state.key ? { error: null, key: props.resetKey } : null;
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
          Si è verificato un errore nell'interfaccia. I dati dell'archivio non sono stati toccati. Puoi riprovare o tornare
          alla ricerca dei pazienti.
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
            {this.props.onReset ? "Torna alla ricerca" : "Riprova"}
          </button>
        </div>
      </section>
    );
  }
}
