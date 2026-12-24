// Radiografia endorale della demo: è DISEGNATA (nessun paziente, nessuna immagine di altri).
// La usa mock.ts, quindi resta fuori dalla build dell'app.

/** Molare inferiore: corona in alto, due radici. `w` è la larghezza, `cx` il centro. */
function molar(cx: number, w: number, tilt: number, restoration: string, apex: string) {
  const h = w / 2;
  const x = (k: number) => cx + k * h;
  const outline = `M${x(-0.8)} 430C${x(-0.98)} 375 ${x(-1.04)} 320 ${x(-0.92)} 262C${x(-0.84)} 222 ${x(-0.6)} 208 ${x(-0.42)} 226C${x(-0.28)} 240 ${x(-0.14)} 250 ${x(0)} 246C${x(0.16)} 246 ${x(0.3)} 232 ${x(0.46)} 220C${x(0.68)} 206 ${x(0.88)} 226 ${x(0.94)} 268C${x(1.04)} 322 ${x(0.98)} 376 ${x(0.8)} 430C${x(0.86)} 520 ${x(0.84)} 610 ${x(0.76)} 690C${x(0.72)} 742 ${x(0.58)} 752 ${x(0.5)} 706C${x(0.4)} 640 ${x(0.28)} 570 ${x(0.02)} 528C${x(-0.2)} 572 ${x(-0.3)} 640 ${x(-0.38)} 716C${x(-0.44)} 768 ${x(-0.6)} 764 ${x(-0.66)} 710C${x(-0.78)} 620 ${x(-0.84)} 520 ${x(-0.8)} 430Z`;
  const enamel = `M${x(-0.8)} 428C${x(-0.98)} 375 ${x(-1.04)} 320 ${x(-0.92)} 262C${x(-0.84)} 222 ${x(-0.6)} 208 ${x(-0.42)} 226C${x(-0.28)} 240 ${x(-0.14)} 250 ${x(0)} 246C${x(0.16)} 246 ${x(0.3)} 232 ${x(0.46)} 220C${x(0.68)} 206 ${x(0.88)} 226 ${x(0.94)} 268C${x(1.04)} 322 ${x(0.98)} 376 ${x(0.8)} 428C${x(0.82)} 380 ${x(0.76)} 330 ${x(0.62)} 290C${x(0.4)} 270 ${x(0.2)} 296 ${x(0)} 296C${x(-0.2)} 296 ${x(-0.4)} 268 ${x(-0.62)} 288C${x(-0.76)} 330 ${x(-0.82)} 380 ${x(-0.8)} 428Z`;
  const pulp = `M${x(-0.42)} 372C${x(-0.3)} 352 ${x(-0.14)} 384 ${x(0)} 382C${x(0.14)} 384 ${x(0.3)} 352 ${x(0.42)} 372C${x(0.5)} 420 ${x(0.5)} 450 ${x(0.56)} 520C${x(0.62)} 590 ${x(0.64)} 640 ${x(0.63)} 700C${x(0.58)} 640 ${x(0.5)} 560 ${x(0.3)} 450C${x(0.1)} 436 ${x(-0.1)} 436 ${x(-0.3)} 450C${x(-0.46)} 560 ${x(-0.52)} 640 ${x(-0.53)} 712C${x(-0.58)} 640 ${x(-0.6)} 560 ${x(-0.5)} 440Z`;
  return tooth(cx, tilt, outline, enamel, pulp, restoration, apex);
}

function premolar(cx: number, w: number, tilt: number, restoration = "") {
  const h = w / 2;
  const x = (k: number) => cx + k * h;
  const crown = `C${x(-0.98)} 370 ${x(-1.02)} 310 ${x(-0.82)} 262C${x(-0.6)} 226 ${x(-0.3)} 206 ${x(-0.08)} 206C${x(0.24)} 210 ${x(0.6)} 236 ${x(0.84)} 270C${x(1.02)} 316 ${x(0.98)} 372 ${x(0.74)} 428`;
  const outline = `M${x(-0.74)} 430${crown}C${x(0.74)} 530 ${x(0.6)} 630 ${x(0.34)} 716C${x(0.2)} 752 ${x(-0.06)} 752 ${x(-0.16)} 712C${x(-0.5)} 620 ${x(-0.72)} 530 ${x(-0.74)} 430Z`;
  const enamel = `M${x(-0.74)} 428${crown}C${x(0.76)} 376 ${x(0.68)} 330 ${x(0.5)} 296C${x(0.2)} 262 ${x(-0.2)} 260 ${x(-0.48)} 292C${x(-0.68)} 330 ${x(-0.76)} 376 ${x(-0.74)} 428Z`;
  const pulp = `M${x(-0.2)} 350C${x(-0.06)} 326 ${x(0.08)} 326 ${x(0.18)} 350C${x(0.26)} 450 ${x(0.22)} 580 ${x(0.12)} 716C${x(-0.06)} 600 ${x(-0.22)} 460 ${x(-0.2)} 350Z`;
  return tooth(cx, tilt, outline, enamel, pulp, restoration, "");
}

function tooth(cx: number, tilt: number, outline: string, enamel: string, pulp: string, restoration: string, apex: string) {
  return `<g transform="rotate(${tilt} ${cx} 480)">${apex}
    <g clip-path="url(#socket)"><path d="${outline}" fill="none" stroke="#c4c4c4" stroke-width="21" opacity=".5" filter="url(#b3)"/><path d="${outline}" fill="none" stroke="#262626" stroke-width="11" filter="url(#b2)"/></g>
    <path d="${outline}" fill="url(#dentin)" filter="url(#b2)"/>
    <path d="${pulp}" fill="#4c4c4c" opacity=".8" filter="url(#b5)"/>
    <path d="${enamel}" fill="#e2e2e2" filter="url(#b3)"/>${restoration}</g>`;
}

export const DEMO_XRAY = `<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="900" viewBox="0 0 1200 900"><defs>
  <linearGradient id="dentin" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#b4b4b4"/><stop offset=".42" stop-color="#9c9c9c"/><stop offset="1" stop-color="#8e8e8e"/></linearGradient>
  <linearGradient id="bone" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#7c7c7c"/><stop offset=".5" stop-color="#6b6b6b"/><stop offset=".8" stop-color="#5a5a5a"/><stop offset="1" stop-color="#878787"/></linearGradient>
  <linearGradient id="air" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#050505"/><stop offset=".3" stop-color="#101010"/><stop offset=".5" stop-color="#3a3a3a"/></linearGradient>
  <radialGradient id="edge" r=".75"><stop offset=".62" stop-opacity="0"/><stop offset="1" stop-opacity=".6"/></radialGradient>
  <radialGradient id="lesion"><stop offset="0" stop-color="#0c0c0c" stop-opacity=".85"/><stop offset=".6" stop-color="#141414" stop-opacity=".62"/><stop offset="1" stop-color="#141414" stop-opacity="0"/></radialGradient>
  <filter id="b2" x="-20%" y="-20%" width="140%" height="140%"><feGaussianBlur stdDeviation="2.2"/></filter><filter id="b3" x="-20%" y="-20%" width="140%" height="140%"><feGaussianBlur stdDeviation="3.5"/></filter>
  <filter id="b5" x="-40%" y="-20%" width="180%" height="140%"><feGaussianBlur stdDeviation="6"/></filter><filter id="b9" filterUnits="userSpaceOnUse" x="-100" y="600" width="1400" height="400"><feGaussianBlur stdDeviation="9"/></filter>
  <filter id="trab"><feTurbulence type="fractalNoise" baseFrequency=".062 .05" numOctaves="3" seed="11"/><feColorMatrix values="0 0 0 0 .86  0 0 0 0 .86  0 0 0 0 .86  3.4 0 0 0 -1.6"/><feGaussianBlur stdDeviation="1.4"/></filter>
  <filter id="void"><feTurbulence type="fractalNoise" baseFrequency=".045 .038" numOctaves="3" seed="5"/><feColorMatrix values="0 0 0 0 .06  0 0 0 0 .06  0 0 0 0 .06  3.4 0 0 0 -1.6"/><feGaussianBlur stdDeviation="2"/></filter>
  <filter id="grain"><feTurbulence type="fractalNoise" baseFrequency=".7" numOctaves="2" seed="3"/><feColorMatrix values=".6 .6 0 0 -.1  .6 .6 0 0 -.1  .6 .6 0 0 -.1  0 0 0 0 1"/></filter>
  <filter id="b9b" filterUnits="userSpaceOnUse" x="-100" y="600" width="1400" height="400"><feGaussianBlur stdDeviation="3"/></filter>
  <clipPath id="b"><path d="M-10 474Q50 500 97 462Q184 520 271 462Q420 545 568 462Q716 545 865 466Q1010 545 1152 476Q1185 474 1210 486V910H-10Z"/></clipPath><clipPath id="socket"><path d="M0 462H1200V900H0Z"/></clipPath></defs>
  <rect width="1200" height="900" fill="url(#air)"/>
  <path d="M-10 474Q50 500 97 462Q184 520 271 462Q420 545 568 462Q716 545 865 466Q1010 545 1152 476Q1185 474 1210 486V910H-10Z" fill="url(#bone)" filter="url(#b5)"/>
  <g clip-path="url(#b)"><rect width="1200" height="900" filter="url(#void)" opacity=".5"/><rect width="1200" height="900" filter="url(#trab)" opacity=".34"/>
    <path d="M-10 826Q600 770 1210 812" fill="none" stroke="#1d1d1d" stroke-width="34" opacity=".5" filter="url(#b9)"/><path d="M-10 802Q600 746 1210 788M-10 850Q600 796 1210 838" fill="none" stroke="#c8c8c8" stroke-width="4" opacity=".4" filter="url(#b9b)"/></g>
  ${premolar(10, 176, -1)}
  ${premolar(184, 176, 1)}
  ${molar(420, 290, 0, `<path d="M340 216Q372 240 420 246Q464 246 494 220L498 298Q478 330 446 322L394 326Q356 326 344 294Z" fill="#fbfbfb" filter="url(#b1)"/>`, `<ellipse cx="338" cy="752" rx="70" ry="60" fill="url(#lesion)"/>`)}
  ${molar(716, 290, 1, `<path d="M574 338C600 326 632 346 630 374C624 400 594 402 576 388Z" fill="#2c2c2c" opacity=".85" filter="url(#b5)"/>`, "")}
  ${molar(1010, 284, 3, "", "")}
  <filter id="b1"><feGaussianBlur stdDeviation="1.1"/></filter>
  <rect width="1200" height="900" fill="url(#edge)"/><rect width="1200" height="900" filter="url(#grain)" opacity=".07"/></svg>`;
