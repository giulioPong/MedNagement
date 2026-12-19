import { useEffect, useState } from "react";

const read = () => new Date().getHours() * 60 + new Date().getMinutes();

/** Minuti dalla mezzanotte, aggiornati ogni minuto. */
export function useNowMin(): number {
  const [now, setNow] = useState(read);
  useEffect(() => {
    const t = setInterval(() => setNow(read()), 60_000);
    return () => clearInterval(t);
  }, []);
  return now;
}
