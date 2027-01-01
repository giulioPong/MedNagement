import { useEffect, useState } from "react";
import { errorMessage, on } from "../api/client";
import { api, EVENTS } from "../api/commands";
import { ConfirmDialog } from "./ConfirmDialog";

/** Un link verso l'esterno (per esempio dentro un PDF): prima di aprirlo si vede dove porta. */
export function ExternalLinkDialog() {
  const [url, setUrl] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    let stop = () => {};
    void on<string>(EVENTS.externalLink, (u) => {
      setError(null);
      setUrl(u);
    }).then((unlisten) => (alive ? (stop = unlisten) : unlisten()));
    return () => {
      alive = false;
      stop();
    };
  }, []);

  if (url === null) return null;
  const mail = url.startsWith("mailto:");
  return (
    <ConfirmDialog
      title={mail ? "Apri il programma di posta" : "Apri un sito esterno"}
      confirmLabel="Prosegui"
      onConfirm={() => void api.openExternalLink(url).then(() => setUrl(null), (e: unknown) => setError(errorMessage(e)))}
      onCancel={() => setUrl(null)}
    >
      <p>{mail ? "Stai per scrivere a questo indirizzo:" : "Stai per essere reindirizzato a questa pagina:"}</p>
      <p className="external-url">{mail ? decodeMail(url) : url}</p>
      <p>Si apre {mail ? "nel programma di posta" : "nel browser"} del computer, fuori da MedNagement.</p>
      {error && (
        <p className="callout danger" role="alert">
          {error}
        </p>
      )}
    </ConfirmDialog>
  );
}

function decodeMail(url: string): string {
  const address = url.slice("mailto:".length).split("?")[0];
  try {
    return decodeURIComponent(address);
  } catch {
    return address;
  }
}
