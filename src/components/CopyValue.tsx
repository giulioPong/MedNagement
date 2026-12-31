import { useEffect, useState } from "react";
import { api } from "../api/commands";

/**
 * Valore che si copia negli appunti con un clic (cellulare, email). Dopo la copia l'icona
 * diventa una spunta verde per qualche secondo (senza testo che sposti il resto); "Copiato"
 * lo sentono i lettori di schermo.
 */
export function CopyValue({ value, label }: { value: string; label: string }) {
  const [state, setState] = useState<"idle" | "copied" | "failed">("idle");

  useEffect(() => {
    if (state === "idle") return;
    const t = setTimeout(() => setState("idle"), 2000);
    return () => clearTimeout(t);
  }, [state]);

  async function copy() {
    try {
      await api.copyPrivate(value);
      setState("copied");
    } catch {
      setState("failed");
    }
  }

  return (
    <span className="copy-value">
      <button
        type="button"
        className={`copy-button ${state}`}
        onClick={copy}
        title={state === "copied" ? "Copiato" : `Copia ${label.toLowerCase()}`}
        aria-label={`${label}: ${value}. Copia`}
      >
        <span>{value}</span>
        {/* stessa misura in ogni stato: niente si sposta */}
        <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true" focusable="false">
          {state === "copied" ? (
            <path d="M5 12.5l4.5 4.5L19 7.5" fill="none" stroke="currentColor" strokeWidth="2.6" strokeLinecap="round" strokeLinejoin="round" />
          ) : state === "failed" ? (
            <path d="M6 6l12 12M18 6L6 18" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" />
          ) : (
            <>
              <rect x="8" y="8" width="12" height="12" rx="2" fill="none" stroke="currentColor" strokeWidth="2" />
              <path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2" fill="none" stroke="currentColor" strokeWidth="2" />
            </>
          )}
        </svg>
      </button>
      <span className="visually-hidden" role="status" aria-live="polite">
        {state === "copied" ? "Copiato" : state === "failed" ? "Copia non riuscita" : ""}
      </span>
    </span>
  );
}
