import { useId } from "react";
import { passwordStrength } from "../passwordStrength";

/**
 * Barra con il livello di sicurezza di una password nuova e "?" con i criteri rispettati e no
 * (passandoci sopra, o con Tab). Non impedisce nulla: una password semplice è una scelta di chi la imposta.
 */
export function PasswordStrength({ password }: { password: string }) {
  const tipId = useId();
  const { level, label, checks } = passwordStrength(password);
  return (
    <div className="pw-strength">
      <span className="pw-strength-bar" data-level={level} aria-hidden="true">
        {[1, 2, 3, 4].map((i) => (
          <span key={i} className={i <= level ? "on" : undefined} />
        ))}
      </span>
      <span className="pw-strength-label" role="status">
        <span className="visually-hidden">Sicurezza della password: </span>
        {label || "Sicurezza"}
      </span>
      <span className="pw-strength-help">
        <button type="button" aria-label="Criteri di sicurezza della password" aria-describedby={tipId}>
          ?
        </button>
        <span role="tooltip" id={tipId} className="pw-strength-tip">
          <strong>Una password sicura ha:</strong>
          <ul>
            {checks.map((c) => (
              <li key={c.label} className={c.ok ? "ok" : undefined}>
                <span aria-hidden="true">{c.ok ? "✓" : "✗"}</span>
                <span className="visually-hidden">{c.ok ? "Rispettato: " : "Non rispettato: "}</span>
                <span>{c.label}</span>
              </li>
            ))}
          </ul>
          <span>È un consiglio: puoi usare anche una password più semplice.</span>
        </span>
      </span>
    </div>
  );
}
