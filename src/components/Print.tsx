import { allergyState } from "../allergies";
import { useEffect, type ReactNode } from "react";
import { createPortal } from "react-dom";
import type { DocumentInfo, Patient, PatientNote } from "../api/types";
import { formatAge, formatDate } from "../format";
import { guardianText } from "../printTemplates";
import { printPage } from "../print";
import { CONDITION_LABELS, formatTeeth } from "../teeth";

/**
 * Stampa: il contenuto va in `#print-root`, visibile solo sulla carta (vedi `@media print`
 * in styles.css), e si apre la finestra di stampa di Windows. Da lì si sceglie la stampante
 * o "Microsoft Print to PDF" per un PDF.
 *
 * Il contenuto RESTA montato dopo `window.print()`: in WebView2 la chiamata non aspetta la
 * finestra di stampa (a differenza di Chrome) e l'anteprima viene disegnata un attimo dopo;
 * toglierlo subito dava un foglio bianco. Sullo schermo è invisibile; lo sostituisce la stampa
 * successiva. `job` cambia a ogni richiesta di stampa.
 */
export function PrintArea({ children, job }: { children: ReactNode; job: number }) {
  useEffect(() => {
    // un attimo per il disegno del contenuto, poi la finestra di stampa
    const t = setTimeout(() => printPage("sheet"), 150);
    return () => clearTimeout(t);
  }, [job]);
  let root = document.getElementById("print-root");
  if (!root) {
    root = document.createElement("div");
    root.id = "print-root";
    document.body.appendChild(root);
  }
  return createPortal(<div className="print-page">{children}</div>, root);
}

function PrintHeader({ studio, title }: { studio: string; title: string }) {
  return (
    <header className="print-head">
      {studio && <p className="print-studio">{studio}</p>}
      <h1>{title}</h1>
    </header>
  );
}

/** Modulo da firmare (consenso, informativa): testo già compilato. */
export function FormSheet({ studio, title, text }: { studio: string; title: string; text: string }) {
  return (
    <article>
      {studio && <p className="print-studio">{studio}</p>}
      <div className="print-text" aria-label={title}>
        {text}
      </div>
    </article>
  );
}

/** Scheda del paziente: anagrafica, anamnesi, odontogramma, informativa e (se scelto) il diario. */
export function PatientSheet(props: { studio: string; patient: Patient; notes: PatientNote[] | null; docs: DocumentInfo[] }) {
  const p = props.patient;
  const a = p.anamnesis;
  const docName = (id: string) => props.docs.find((d) => d.id === id)?.originalFilename;
  const row = (label: string, value: string | null) => (
    <tr>
      <th>{label}</th>
      <td>{value?.trim() ? value : "—"}</td>
    </tr>
  );
  return (
    <article>
      <PrintHeader studio={props.studio} title="Scheda del paziente" />
      <h2>
        {p.lastName} {p.firstName}
      </h2>
      <table className="print-table">
        <tbody>
          {row("Data di nascita", `${formatDate(p.birthDate)} (${formatAge(p.birthDate)})`)}
          {row("Luogo di nascita", p.birthPlace ?? p.birthPlaceCode)}
          {row("Sesso", p.sex === "M" ? "maschio" : p.sex === "F" ? "femmina" : null)}
          {p.guardian && row("Genitore o tutore", [guardianText(p), p.guardian.phone, p.guardian.email].filter(Boolean).join(" · "))}
          {row("Codice fiscale", p.fiscalCode)}
          {row("Cellulare", p.phone)}
          {row("Email", p.email)}
          {row("Indirizzo", p.address)}
          {row("Informativa privacy", p.privacy.signedOn ? `firmata il ${formatDate(p.privacy.signedOn)}` : "non registrata")}
        </tbody>
      </table>

      <h3>Anamnesi</h3>
      {allergyState(a.allergies) === "known" && <p className="print-alert">ALLERGIE: {a.allergies.trim()}</p>}
      <table className="print-table">
        <tbody>
          {row("Allergie", a.allergies.trim() || "non indicate")}
          {row("Patologie rilevanti", a.conditions)}
          {row("Terapie in corso", a.medications)}
          {row("Note cliniche", a.clinicalNotes)}
        </tbody>
      </table>

      <h3>Odontogramma (FDI)</h3>
      {p.chart.length === 0 ? (
        <p>Nessuna condizione registrata.</p>
      ) : (
        <table className="print-table">
          <tbody>
            {p.chart.map((t) => (
              <tr key={t.tooth}>
                <th>Dente {t.tooth}</th>
                <td>{t.conditions.map((c) => CONDITION_LABELS[c]).join(", ")}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}

      {props.notes && (
        <>
          <h3>Diario clinico</h3>
          {props.notes.length === 0 && <p>Nessuna visita registrata.</p>}
          {props.notes.map((n) => (
            <div key={n.id} className="print-visit">
              <p>
                <strong>{formatDate(n.visitDate)}</strong>
                {n.reason && ` · ${n.reason}`}
                {n.teeth.length > 0 && ` · denti ${formatTeeth(n.teeth)}`}
              </p>
              {n.body && <p className="print-text">{n.body}</p>}
              {n.nextVisitDate && <p>Richiamo: {formatDate(n.nextVisitDate)}</p>}
              {n.documentIds.length > 0 && (
                <p>Documenti: {n.documentIds.map(docName).filter(Boolean).join(", ")}</p>
              )}
            </div>
          ))}
        </>
      )}
      <p className="print-foot">Stampata il {new Date().toLocaleDateString("it-IT", { day: "numeric", month: "long", year: "numeric" })} da MedNagement</p>
    </article>
  );
}
