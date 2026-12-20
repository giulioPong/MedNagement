import { formatBirth } from "../format";

/**
 * Nome e data di nascita insieme, ovunque si scelga o si riconosca un paziente: due omonimi
 * della stessa età hanno lo stesso nome e la stessa età. `birthDate` manca solo per gli
 * appuntamenti senza scheda.
 */
export function PatientIdentity({ name, birthDate }: { name: string; birthDate: string | null }) {
  return (
    <>
      {name}
      {birthDate && (
        <>
          {" "}
          <span className="patient-birth">· {formatBirth(birthDate)}</span>
        </>
      )}
    </>
  );
}
