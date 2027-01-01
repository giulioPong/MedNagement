import { useEffect, useId, useRef, useState } from "react";
import { CATEGORY_TAGS, type CategoryTag } from "../api/types";

/** Classe CSS del colore di una categoria (`tag-panoramica`, `tag-scan3d`…). */
export function tagClass(tag: string): string {
  return `tag tag-${tag.toLowerCase().replace(/[^a-z0-9]/g, "")}`;
}

/** Etichetta colorata, solo da leggere. */
export function TagBadge({ tag }: { tag: string }) {
  return <span className={tagClass(tag)}>{tag}</span>;
}

/**
 * Etichetta colorata che, cliccata, apre l'elenco delle categorie per cambiarla.
 * Esc o un clic fuori chiudono senza cambiare nulla; frecce su e giù scorrono le voci.
 */
export function TagPicker(props: {
  /** `null`: categoria ancora da scegliere. */
  tag: CategoryTag | null;
  label: string;
  onChange: (tag: CategoryTag) => void;
  disabled?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const menuId = useId();

  useEffect(() => {
    if (!open) return;
    const onDown = (e: PointerEvent) => {
      if (!rootRef.current?.contains(e.target as Node)) setOpen(false);
    };
    window.addEventListener("pointerdown", onDown);
    // al momento dell'apertura il fuoco va sulla categoria attuale
    rootRef.current?.querySelector<HTMLButtonElement>('[aria-checked="true"]')?.focus();
    return () => window.removeEventListener("pointerdown", onDown);
  }, [open]);

  function close() {
    setOpen(false);
    buttonRef.current?.focus();
  }

  function onMenuKey(e: React.KeyboardEvent) {
    const items = [...(rootRef.current?.querySelectorAll<HTMLButtonElement>(".tag-menu button") ?? [])];
    const i = items.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      close();
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      items[(i + 1) % items.length]?.focus();
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      items[(i - 1 + items.length) % items.length]?.focus();
    }
  }

  return (
    <div className="tag-picker-wrap" ref={rootRef}>
      <button
        ref={buttonRef}
        type="button"
        className={props.tag ? `${tagClass(props.tag)} tag-button` : "tag tag-button tag-unset"}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={open ? menuId : undefined}
        aria-label={props.tag ? `${props.label}: ${props.tag}. Cambia categoria` : `${props.label}: da scegliere`}
        title={props.tag ? "Cambia categoria" : "Scegli la categoria"}
        disabled={props.disabled}
        onClick={() => setOpen((o) => !o)}
      >
        {props.tag ?? "Scegli categoria"}
        <span className="tag-caret" aria-hidden="true">
          ▾
        </span>
      </button>
      {open && (
        <div className="tag-menu" id={menuId} role="menu" onKeyDown={onMenuKey}>
          {CATEGORY_TAGS.map((t) => (
            <button
              key={t}
              type="button"
              role="menuitemradio"
              aria-checked={t === props.tag}
              className={tagClass(t)}
              onClick={() => {
                setOpen(false);
                buttonRef.current?.focus();
                if (t !== props.tag) props.onChange(t);
              }}
            >
              {t}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

/** Icone a tratto (24×24), del colore del testo. */
export function DownloadIcon() {
  return (
    <svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true" focusable="false">
      <path
        d="M12 3v12m0 0l-5-5m5 5l5-5M4 19h16"
        fill="none"
        stroke="currentColor"
        strokeWidth="2.2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

export function TrashIcon() {
  return (
    <svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true" focusable="false">
      <path
        d="M4 7h16M9 7V4.5h6V7m-8 0l1 12.5h8L17 7M10 11v5.5M14 11v5.5"
        fill="none"
        stroke="currentColor"
        strokeWidth="2.2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

/** Dente (molare), per i denti collegati a un documento. */
export function ToothIcon() {
  return (
    <svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true" focusable="false">
      <path
        d="M8 3.5C5.5 3.5 4 5.3 4 7.8c0 2.2 1 3.6 1.6 5.6.5 1.8.7 4.2 1.3 6 .4 1.1 1.6 1.1 2 0 .6-1.6.9-4.4 2.1-4.4h2c1.2 0 1.5 2.8 2.1 4.4.4 1.1 1.6 1.1 2 0 .6-1.8.8-4.2 1.3-6 .6-2 1.6-3.4 1.6-5.6 0-2.5-1.5-4.3-4-4.3-1.8 0-2.4 1-4 1s-2.2-1-4-1z"
        fill="none"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinejoin="round"
      />
    </svg>
  );
}

export function PrintIcon() {
  return (
    <svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true" focusable="false">
      <path
        d="M7 8V3h10v5M7 17H4V8h16v9h-3M7 14h10v7H7z"
        fill="none"
        stroke="currentColor"
        strokeWidth="2.2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

/** Freccia circolare, nel verso della rotazione. */
export function RotateIcon({ dir }: { dir: "left" | "right" }) {
  return (
    <svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true" focusable="false" style={dir === "left" ? { transform: "scaleX(-1)" } : undefined}>
      <path d="M20 4v6h-6M19.5 10A8 8 0 1 0 20 14" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}
