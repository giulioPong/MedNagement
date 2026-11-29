// Cartelle sincronizzate con un servizio cloud. Su Windows 10/11 Desktop e Documenti sono
// spesso spostati dentro OneDrive senza che l'utente lo sappia: un export dei dati di un
// paziente lì finirebbe su un server esterno. Si riconoscono dai nomi delle cartelle.

const PROVIDERS: [RegExp, string][] = [
  [/^onedrive( - .+)?$/i, "OneDrive"],
  [/^dropbox( \(.+\))?$/i, "Dropbox"],
  [/^(google drive|my drive|il mio drive|shared drives|drive condivisi)$/i, "Google Drive"],
  [/^(icloud ?drive|icloud)$/i, "iCloud"],
  [/^box( sync)?$/i, "Box"],
  [/^(mega|megasync)$/i, "MEGA"],
];

/** Nome del servizio cloud se il percorso sta in una sua cartella sincronizzata, altrimenti `null`. */
export function cloudProvider(path: string): string | null {
  for (const segment of path.split(/[\\/]+/)) {
    const name = segment.trim();
    for (const [re, provider] of PROVIDERS) {
      if (re.test(name)) return provider;
    }
  }
  return null;
}
