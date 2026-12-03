import { useEffect, useRef, useState, type KeyboardEvent } from "react";

export type PrintKind = "sheet" | "sheet-diary" | "consent" | "privacy";

const ITEMS: { id: PrintKind; label: string }[] = [
  { id: "sheet", label: "Scheda del paziente" },
  { id: "sheet-diary", label: "Scheda con il diario clinico" },
  { id: "consent", label: "Consenso informato" },
  { id: "privacy", label: "Informativa privacy" },
];

/**
 * Pulsante "Stampa" con il menu dei fogli. Come un menu di Windows: all'apertura il fuoco va
 * sulla prima voce, frecce su e giù (Home/Fine) scorrono, Esc chiude e torna al pulsante
 * SENZA uscire dalla scheda; un clic fuori o il Tab chiudono.
 */
export function PrintMenu({ onPrint }: { onPrint: (kind: PrintKind) => void }) {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLSpanElement>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!open) return;
    rootRef.current?.querySelector<HTMLButtonElement>('[role="menuitem"]')?.focus();
    const onDown = (e: PointerEvent) => {
      if (!rootRef.current?.contains(e.target as Node)) setOpen(false);
    };
    window.addEventListener("pointerdown", onDown);
    return () => window.removeEventListener("pointerdown", onDown);
  }, [open]);

  function close() {
    setOpen(false);
    buttonRef.current?.focus();
  }

  function onMenuKey(e: KeyboardEvent) {
    const items = [...(rootRef.current?.querySelectorAll<HTMLButtonElement>('[role="menuitem"]') ?? [])];
    const i = items.indexOf(document.activeElement as HTMLButtonElement);
    let next: number | null = null;
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation(); // l'Esc della scheda (torna alla ricerca) non deve vederlo
      close();
    } else if (e.key === "Tab") {
      setOpen(false);
    } else if (e.key === "ArrowDown") next = (i + 1) % items.length;
    else if (e.key === "ArrowUp") next = (i - 1 + items.length) % items.length;
    else if (e.key === "Home") next = 0;
    else if (e.key === "End") next = items.length - 1;
    if (next !== null) {
      e.preventDefault();
      items[next]?.focus();
    }
  }

  return (
    <span className="print-menu-wrap" ref={rootRef}>
      <button
        ref={buttonRef}
        type="button"
        className="button"
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
      >
        Stampa ▾
      </button>
      {open && (
        <span className="print-menu" role="menu" aria-label="Cosa stampare" onKeyDown={onMenuKey}>
          {ITEMS.map((it) => (
            <button
              key={it.id}
              type="button"
              role="menuitem"
              tabIndex={-1}
              onClick={() => {
                setOpen(false);
                onPrint(it.id);
              }}
            >
              {it.label}
            </button>
          ))}
        </span>
      )}
    </span>
  );
}
