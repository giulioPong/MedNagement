// Pagina del telefono (vedi `phone/mod.rs`). La chiave arriva solo nel frammento dell'indirizzo
// (`#k=...`), che il browser non manda al server. Foto e documenti fotografati vengono
// ridimensionati in JPEG (questo toglie anche i dati nascosti, come la posizione), i PDF partono
// così come sono; tutto è cifrato con nacl.secretbox prima dell'invio, preceduto da un byte con
// il tipo (`Kind` in Rust).
"use strict";
(function () {
  var MAX_SIDE = 3500;
  var PHOTO = 1;
  var PAPER = 2;
  var PDF = 3;
  var QUALITY = { 1: 0.85, 2: 0.9 };
  var NAMES = { 1: "Foto", 2: "Documento", 3: "PDF" };
  var MAX_FILE = 50 * 1024 * 1024;

  var $ = function (id) {
    return document.getElementById(id);
  };
  var statusLine = $("status");
  var log = $("log");
  /** Ogni pulsante con il tipo dei file che sceglie (`null`: deciso dal file). */
  var sources = [
    [$("take"), PHOTO],
    [$("paper"), PAPER],
    [$("pick"), PHOTO],
    [$("file"), null],
  ];
  var inputs = sources.map(function (s) {
    return s[0];
  });
  var buttons = Array.prototype.slice.call(document.querySelectorAll(".button"));

  function setStatus(text, bad) {
    statusLine.textContent = text;
    statusLine.className = bad ? "bad" : "";
  }

  function disable(text) {
    buttons.forEach(function (b) {
      b.classList.add("off");
    });
    inputs.forEach(function (i) {
      i.disabled = true;
    });
    queue = [];
    setStatus(text, true);
  }

  function fromHex(h) {
    if (!/^[0-9a-f]{64}$/.test(h)) return null;
    var out = new Uint8Array(32);
    for (var i = 0; i < 32; i++) out[i] = parseInt(h.substr(i * 2, 2), 16);
    return out;
  }

  var fragment = new URLSearchParams(location.hash.slice(1));
  var key = fromHex(fragment.get("k") || "");
  var queue = [];
  var busy = false;

  if (!key || !window.nacl || !window.fetch) {
    disable("Apri questa pagina inquadrando il codice mostrato sul computer.");
    return;
  }
  var who = fragment.get("n");
  if (who) $("who").textContent = who;
  // il token del QR è già stato usato: la sessione ora è nel cookie
  if (location.search) history.replaceState(null, "", "/" + location.hash);

  function viaImg(file) {
    return new Promise(function (resolve, reject) {
      var url = URL.createObjectURL(file);
      var img = new Image();
      img.onload = function () {
        URL.revokeObjectURL(url);
        resolve(img);
      };
      img.onerror = function () {
        URL.revokeObjectURL(url);
        reject(new Error("decode"));
      };
      img.src = url;
    });
  }

  function loadImage(file) {
    if (window.createImageBitmap) {
      return createImageBitmap(file, { imageOrientation: "from-image" }).catch(function () {
        return viaImg(file);
      });
    }
    return viaImg(file);
  }

  async function toJpeg(file, kind) {
    var img = await loadImage(file);
    var w = img.width;
    var h = img.height;
    var s = Math.min(1, MAX_SIDE / Math.max(w, h));
    var canvas = document.createElement("canvas");
    canvas.width = Math.max(1, Math.round(w * s));
    canvas.height = Math.max(1, Math.round(h * s));
    canvas.getContext("2d").drawImage(img, 0, 0, canvas.width, canvas.height);
    if (img.close) img.close();
    var blob = await new Promise(function (resolve) {
      canvas.toBlob(resolve, "image/jpeg", QUALITY[kind]);
    });
    canvas.width = 0;
    canvas.height = 0;
    if (!blob) throw new Error("jpeg");
    return new Uint8Array(await blob.arrayBuffer());
  }

  function seal(kind, bytes) {
    var plain = new Uint8Array(1 + bytes.length);
    plain[0] = kind;
    plain.set(bytes, 1);
    bytes.fill(0);
    var nonce = nacl.randomBytes(24);
    var box = nacl.secretbox(plain, nonce, key);
    plain.fill(0);
    var out = new Uint8Array(nonce.length + box.length);
    out.set(nonce, 0);
    out.set(box, nonce.length);
    return out;
  }

  function addRow(label) {
    var li = document.createElement("li");
    li.textContent = label + ": preparazione…";
    log.insertBefore(li, log.firstChild);
    return li;
  }

  var count = 0;

  function isPdf(file) {
    return file.type === "application/pdf" || /\.pdf$/i.test(file.name || "");
  }

  async function prepare(file, kind) {
    if (kind === PDF) {
      if (file.size > MAX_FILE) throw new Error("Il PDF è troppo grande (massimo 50 MB).");
      return new Uint8Array(await file.arrayBuffer());
    }
    try {
      return await toJpeg(file, kind);
    } catch (e) {
      throw new Error("il telefono non riesce ad aprire questa immagine.");
    }
  }

  async function sendOne(item) {
    var file = item[0];
    var kind = item[1] || (isPdf(file) ? PDF : PHOTO);
    count += 1;
    if (kind !== PDF && !/^image\//.test(file.type || "image/")) {
      var refused = addRow(count + ". " + (file.name || "File"));
      refused.className = "bad";
      refused.textContent = count + ". " + (file.name || "File") + ": si possono caricare solo foto e PDF.";
      return;
    }
    var label = count + ". " + NAMES[kind];
    var row = addRow(label);
    var data;
    try {
      data = await prepare(file, kind);
    } catch (e) {
      row.className = "bad";
      row.textContent = label + ": " + e.message;
      return;
    }
    row.textContent = label + ": invio…";
    var res;
    try {
      res = await fetch("/file", {
        method: "POST",
        body: seal(kind, data),
        credentials: "same-origin",
        cache: "no-store",
        headers: { "Content-Type": "application/octet-stream" },
      });
    } catch (e) {
      row.className = "bad";
      row.textContent = label + ": non inviata.";
      disable("Il computer non risponde: il collegamento è stato chiuso, oppure il telefono non è sulla rete Wi-Fi dello studio.");
      return;
    }
    if (res.ok) {
      var answer = await res.json();
      row.className = "ok";
      row.textContent = label + ": salvato nella scheda (" + answer.category + ").";
      setStatus(answer.received === 1 ? "1 file salvato." : answer.received + " file salvati.", false);
      return;
    }
    var message = await res.text();
    row.className = "bad";
    row.textContent = label + ": " + message;
    if (res.status === 403 || res.status === 423) disable(message);
  }

  async function pump() {
    if (busy) return;
    busy = true;
    while (queue.length > 0) await sendOne(queue.shift());
    busy = false;
  }

  sources.forEach(function (source) {
    var input = source[0];
    input.addEventListener("change", function () {
      var files = Array.prototype.slice.call(input.files || []);
      input.value = "";
      files.forEach(function (f) {
        queue.push([f, source[1]]);
      });
      pump();
    });
  });
})();
