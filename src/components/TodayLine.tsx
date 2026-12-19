import { useEffect, useState } from "react";
import { formatTime, isBusy } from "../agenda";
import { api } from "../api/commands";
import type { Appointment } from "../api/types";
import { todayIso } from "../dates";
import { plural } from "../format";

/**
 * Riga "Oggi" della pagina iniziale: quanti appuntamenti e il prossimo. Un clic apre l'agenda.
 * Senza appuntamenti non c'è: chi non usa l'agenda non vede nulla in più.
 */
export function TodayLine({ onOpen }: { onOpen: () => void }) {
  const [list, setList] = useState<Appointment[]>([]);
  useEffect(() => {
    let current = true;
    api.listAppointments(todayIso()).then(
      (l) => current && setList(l.filter(isBusy)),
      () => {}, // l'errore lo mostra l'agenda
    );
    return () => {
      current = false;
    };
  }, []);

  if (list.length === 0) return null;
  const now = new Date();
  const minute = now.getHours() * 60 + now.getMinutes();
  const next = list.find((a) => a.status === "fissato" && a.startMin + a.durationMin > minute);
  return (
    <button type="button" className="today-line" onClick={onOpen}>
      <strong>Oggi:</strong> {plural(list.length, "appuntamento", "appuntamenti")}
      {next && (
        <>
          {" · "}Prossimo: {formatTime(next.startMin)} {next.name}
          {next.reason && ` (${next.reason})`}
        </>
      )}
    </button>
  );
}
