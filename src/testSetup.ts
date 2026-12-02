// Preparazione comune dei test dei componenti (jsdom).
//
// jsdom non ha alcune API che la WebView2 ha: qui le versioni minime che servono ai
// componenti, senza pretendere di imitarle davvero (niente focus trap del <dialog>, niente
// misure reali per ResizeObserver).

import { cleanup } from "@testing-library/react";
import { afterEach, vi } from "vitest";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

if (typeof HTMLDialogElement !== "undefined" && !HTMLDialogElement.prototype.showModal) {
  HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) {
    this.setAttribute("open", "");
  };
  HTMLDialogElement.prototype.show = function (this: HTMLDialogElement) {
    this.setAttribute("open", "");
  };
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
    this.removeAttribute("open");
  };
}

if (!("ResizeObserver" in globalThis)) {
  globalThis.ResizeObserver = class {
    observe() {}
    unobserve() {}
    disconnect() {}
  } as unknown as typeof ResizeObserver;
}

// Sempre sostituito: quello di Node non accetta i Blob di jsdom. Ogni URL è diverso.
let blobUrls = 0;
URL.createObjectURL = () => `blob:test/${++blobUrls}`;
URL.revokeObjectURL = () => {};

if (!Element.prototype.scrollIntoView) {
  Element.prototype.scrollIntoView = () => {};
}
