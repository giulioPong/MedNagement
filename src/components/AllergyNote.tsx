import { allergyState, NO_ALLERGIES, NOT_ASKED } from "../allergies";

/** Le allergie per intero, mai accorciate; se non ci sono, si dice se è stato chiesto. */
export function AllergyNote({ allergies }: { allergies: string | null }) {
  const state = allergyState(allergies);
  return (
    <p className={`allergy-note ${state}`}>
      {state === "known" ? (
        <>
          <strong>Allergie:</strong> {allergies!.trim()}
        </>
      ) : state === "none" ? (
        NO_ALLERGIES
      ) : (
        NOT_ASKED
      )}
    </p>
  );
}

/** Chi è e a cosa è allergico: resta in cima mentre la scheda, o la sua modifica, scorre. */
export function PatientBar(props: { title: string; birth: string; allergies: string }) {
  return (
    <div className="patient-bar">
      <div className="patient-bar-who">
        <h1>{props.title}</h1>
        <span className="patient-bar-birth">{props.birth}</span>
      </div>
      <AllergyNote allergies={props.allergies} />
    </div>
  );
}
