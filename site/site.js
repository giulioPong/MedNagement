// I video partono quando si vedono davvero e si fermano quando escono dallo schermo o finiscono
// sotto un'altra cartella. Con il movimento ridotto di sistema restano fermi finché non si
// preme il video. Senza JavaScript restano i comandi del browser (attributo `controls`).
const reduced = matchMedia("(prefers-reduced-motion: reduce)");

// Dal telefono: il foglio di condivisione del sistema; senza, il link apre un'email già scritta.
if (navigator.share) {
  for (const a of document.querySelectorAll("[data-share]")) {
    a.addEventListener("click", (e) => {
      e.preventDefault();
      navigator.share({ title: "MedNagement", url: new URL("./", location.href).href }).catch(() => {});
    });
  }
}

// Menu sul telefono: una voce porta a un punto della stessa pagina, quindi il pannello va chiuso.
const menu = document.getElementById("menu");
menu.addEventListener("click", (e) => { if (e.target.closest("a") && menu.hidePopover) menu.hidePopover(); });

const close = matchMedia("(max-width: 720px)").matches; // come nei <source> della pagina

const demos = [...document.querySelectorAll(".demo")].map((demo) => {
  const video = demo.querySelector("video");
  const button = demo.querySelector("button");
  if (close) video.poster = video.poster.replace(/\.jpg$/, "-vicino.jpg");
  let wanted = !reduced.matches; // cosa vuole chi guarda: fermato a mano, non riparte da solo

  const sync = () => {
    const r = video.getBoundingClientRect();
    const x = r.left + r.width / 2;
    const visible = [0.3, 0.7].some((k) => demo.contains(document.elementFromPoint(x, r.top + r.height * k)));
    button.setAttribute("aria-label", wanted ? "Ferma il video" : "Avvia il video");
    demo.classList.toggle("stopped", !wanted);
    if (!wanted || !visible) video.pause();
    else if (video.paused) video.play().catch((e) => { if (e.name === "NotAllowedError") { wanted = false; sync(); } });
  };

  video.controls = false;
  button.hidden = false;
  button.addEventListener("click", () => { wanted = !wanted; sync(); });
  return sync;
});

// Schedario: l'altezza di ogni cartella serve a style.css per sapere dove fermarla.
const folders = [...document.querySelectorAll(".folder")];
// Quelle che vengono coperte sono alte uguali, così le linguette restano allineate.
const measure = new ResizeObserver(() => {
  const heights = folders.map((f) => f.querySelector(".row").offsetHeight + f.querySelector(".tab").offsetHeight);
  const tallest = Math.max(...heights.slice(0, -1));
  folders.forEach((f, i) => f.style.setProperty("--h", `${i < folders.length - 1 ? tallest : heights[i]}px`));
});
folders.forEach((f) => measure.observe(f.querySelector(".row")));
const stack = () => folders.forEach((f, i) => {
  const next = folders[i + 1];
  f.classList.toggle("behind", !!next && next.getBoundingClientRect().top < f.getBoundingClientRect().top + 24);
});

let queued = false;
const update = () => {
  if (queued) return;
  queued = true;
  requestAnimationFrame(() => { queued = false; stack(); demos.forEach((sync) => sync()); });
};
addEventListener("scroll", update, { passive: true });
addEventListener("resize", update);
addEventListener("load", update);
update();

// Da tastiera: se il fuoco entra in una cartella coperta da un'altra, la si riporta davanti.
for (const folder of folders) {
  folder.addEventListener("focusin", (e) => {
    if (e.target.matches(".tab") || !e.target.matches(":focus-visible")) return;
    const r = e.target.getBoundingClientRect();
    const top = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
    if (!folder.contains(top)) folder.previousElementSibling.scrollIntoView();
  });
}
