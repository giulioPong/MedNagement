// Drag-and-drop NATIVO di Tauri: restituisce i percorsi reali su disco, che Rust legge e
// cifra in streaming. Non si usa il `drop` HTML5: i contenuti finirebbero in JavaScript
// (RAM della WebView, scan 3D da centinaia di MB) e `File.path` non è disponibile.
// Con il drag-and-drop nativo attivo la WebView non riceve comunque gli eventi HTML5.

import { isTauri } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";

/** `hovering` vero mentre si trascinano file sopra la finestra. Inattivo se `enabled` è falso. */
export function useFileDrop(enabled: boolean, onDrop: (paths: string[]) => void): { hovering: boolean } {
  const [hovering, setHovering] = useState(false);
  const onDropRef = useRef(onDrop);
  onDropRef.current = onDrop;

  useEffect(() => {
    if (!enabled || !isTauri()) return;
    let unlisten: (() => void) | null = null;
    let disposed = false;
    void import("@tauri-apps/api/webview").then(async ({ getCurrentWebview }) => {
      const u = await getCurrentWebview().onDragDropEvent((e) => {
        const p = e.payload;
        if (p.type === "enter" || p.type === "over") setHovering(true);
        else if (p.type === "leave") setHovering(false);
        else if (p.type === "drop") {
          setHovering(false);
          if (p.paths.length > 0) onDropRef.current(p.paths);
        }
      });
      if (disposed) u();
      else unlisten = u;
    });
    return () => {
      disposed = true;
      unlisten?.();
      setHovering(false);
    };
  }, [enabled]);

  return { hovering };
}
