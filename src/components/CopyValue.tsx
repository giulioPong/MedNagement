import { useEffect, useState } from "react";

/**
 * Valore che si copia negli appunti con un clic (cellulare, email). Dopo la copia mostra
 * "Copiato" per qualche secondo, annunciato anche ai lettori di schermo.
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
      await navigator.clipboard.writeText(value);
      setState("copied");
    } catch {
      setState("failed");
    }
  }

  return (
    <span className="copy-value">
      <button type="button" className="copy-button" onClick={copy} title={`Copia ${label.toLowerCase()}`} aria-label={`${label}: ${value}. Copia`}>
        <span>{value}</span>
        <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true" focusable="false">
          <rect x="8" y="8" width="12" height="12" rx="2" fill="none" stroke="currentColor" strokeWidth="2" />
          <path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2" fill="none" stroke="currentColor" strokeWidth="2" />
        </svg>
      </button>
      <span className={`copy-status ${state}`} role="status" aria-live="polite">
        {state === "copied" ? "Copiato" : state === "failed" ? "Copia non riuscita" : ""}
      </span>
    </span>
  );
}
