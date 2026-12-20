// Stessi dati cambiati da due parti (PC e telefono): chi salva per secondo riceve STALE_DATA e
// qui si confrontano tre versioni, quella di partenza, la propria e quella salvata dall'altro.
// I campi toccati da uno solo si sistemano da sé; quelli cambiati da tutti e due li sceglie
// chi sta salvando. Niente React: lo stesso ragionamento è in `phone/app.js`.

export interface Merged<K> {
  /** Cambiati da tutti e due in modo diverso: serve una scelta. */
  conflicts: K[];
  /** Cambiati solo dall'altro: valgono i suoi. */
  updated: K[];
}

/** `text(v, k)`: il campo come testo da confrontare (vuoto se non compilato). */
export function compareVersions<V, K extends string>(
  keys: readonly K[],
  text: (v: V, k: K) => string,
  base: V,
  mine: V,
  theirs: V,
): Merged<K> {
  const out: Merged<K> = { conflicts: [], updated: [] };
  for (const k of keys) {
    const [b, m, t] = [text(base, k), text(mine, k), text(theirs, k)];
    if (t === b || t === m) continue;
    (m === b ? out.updated : out.conflicts).push(k);
  }
  return out;
}

/** I due testi uno sotto l'altro: prima quello salvato. */
export const joinTexts = (theirs: string, mine: string) => [theirs.trim(), mine.trim()].filter(Boolean).join("\n");
