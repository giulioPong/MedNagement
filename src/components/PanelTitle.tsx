import type { ReactNode } from "react";

/** Icone a tratto dei riquadri della Panoramica, 24×24. Decorative: conta il titolo. */
const ICONS = {
  contacts: (
    <>
      <path d="M5 4h3.5l1.8 4.5-2.3 1.4a11 11 0 0 0 6.1 6.1l1.4-2.3L20 15.5V19a1.5 1.5 0 0 1-1.6 1.5A16.5 16.5 0 0 1 3.5 5.6 1.5 1.5 0 0 1 5 4z" />
    </>
  ),
  person: (
    <>
      <rect x="3" y="5" width="18" height="14" rx="2.5" />
      <circle cx="9" cy="11" r="2.3" />
      <path d="M5.5 16.5c.6-1.6 2-2.5 3.5-2.5s2.9.9 3.5 2.5M15 10h3.5M15 13.5h3.5" />
    </>
  ),
  health: (
    <>
      <path d="M12 20s-7.5-4.4-7.5-10A4.2 4.2 0 0 1 12 7.6 4.2 4.2 0 0 1 19.5 10c0 5.6-7.5 10-7.5 10z" />
      <path d="M8 12.5h2.2l1.2-2.2 1.8 4 1.1-1.8H16" />
    </>
  ),
  privacy: (
    <>
      <path d="M12 3l7.5 3v5.5c0 4.6-3.2 8.3-7.5 9.5-4.3-1.2-7.5-4.9-7.5-9.5V6z" />
      <path d="M9 12l2.2 2.2L15.5 10" />
    </>
  ),
};

export type PanelIconName = keyof typeof ICONS;

/** Titolo di un riquadro della Panoramica: icona tonda e testo, come nella pagina iniziale. */
export function PanelTitle({ id, icon, children }: { id: string; icon: PanelIconName; children: ReactNode }) {
  return (
    <h2 id={id} className="panel-title">
      <span className="panel-icon" aria-hidden="true">
        <svg className="icon" viewBox="0 0 24 24" focusable="false">
          {ICONS[icon]}
        </svg>
      </span>
      {children}
    </h2>
  );
}
