import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { pickSavePath } from "../api/dialogs";
import { cloudProvider } from "../cloud";

type Choice = "other" | "save" | "cancel";

interface Ask {
  path: string;
  provider: string;
  resolve: (c: Choice) => void;
}

/**
 * Come `pickSavePath`, ma se la cartella scelta è sincronizzata con un servizio cloud
 * (OneDrive, Dropbox, Google Drive…) avvisa prima di salvare: i dati dei pazienti
 * finirebbero su un server esterno. `dialog` va messo nella pagina.
 */
export function useSafeSavePath(): {
  pick: (defaultName: string, ext: string, label: string) => Promise<string | null>;
  dialog: ReactNode;
} {
  const [ask, setAsk] = useState<Ask | null>(null);

  const pick = useCallback(async (defaultName: string, ext: string, label: string) => {
    for (;;) {
      const path = await pickSavePath(defaultName, ext, label);
      if (!path) return null;
      const provider = cloudProvider(path);
      if (!provider) return path;
      const choice = await new Promise<Choice>((resolve) => setAsk({ path, provider, resolve }));
      setAsk(null);
      if (choice === "save") return path;
      if (choice === "cancel") return null;
      // "other": si riapre la finestra di Windows
    }
  }, []);

  const dialog = ask ? <CloudWarningDialog ask={ask} /> : null;
  return { pick, dialog };
}

function CloudWarningDialog({ ask }: { ask: Ask }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const d = ref.current;
    if (d && !d.open) d.showModal();
    return () => d?.close();
  }, []);
  return (
    <dialog
      ref={ref}
      className="dialog"
      aria-labelledby="cloud-title"
      onCancel={(e) => {
        e.preventDefault();
        ask.resolve("cancel");
      }}
    >
      <h2 id="cloud-title">Questa cartella è sincronizzata con {ask.provider}</h2>
      <div className="dialog-body">
        <p className="callout warning">
          Il file verrebbe copiato automaticamente su internet, nei server di {ask.provider}, con i dati del paziente in
          chiaro. Per i dati sanitari è meglio una cartella che resta solo su questo computer, per esempio Download o una
          chiavetta USB.
        </p>
        <p className="cloud-path">{ask.path}</p>
      </div>
      <div className="dialog-actions">
        <button type="button" className="button quiet" onClick={() => ask.resolve("cancel")}>
          Annulla
        </button>
        <button type="button" className="button" onClick={() => ask.resolve("save")}>
          Salva comunque
        </button>
        <button type="button" className="button primary" onClick={() => ask.resolve("other")} autoFocus>
          Scegli un'altra cartella
        </button>
      </div>
    </dialog>
  );
}
