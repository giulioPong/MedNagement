// Pagina del telefono (vedi `phone/mod.rs`). La chiave arriva solo nel frammento dell'indirizzo
// (`#k=...`), che il browser non manda al server. Ogni foto viene ridimensionata in JPEG (questo
// toglie anche i dati nascosti, come la posizione) e cifrata con nacl.secretbox prima dell'invio.
"use strict";
(function () {
  var MAX_SIDE = 3500;
  var QUALITY = 0.85;

  var $ = function (id) {
    return document.getElementById(id);
  };
  var statusLine = $("status");
  var log = $("log");
  var inputs = [$("take"), $("pick")];
  var buttons = [$("take-button"), $("pick-button")];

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

  async function toJpeg(file) {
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
      canvas.toBlob(resolve, "image/jpeg", QUALITY);
    });
    canvas.width = 0;
    canvas.height = 0;
    if (!blob) throw new Error("jpeg");
    return new Uint8Array(await blob.arrayBuffer());
  }

  function seal(bytes) {
    var nonce = nacl.randomBytes(24);
    var box = nacl.secretbox(bytes, nonce, key);
    bytes.fill(0);
    var out = new Uint8Array(nonce.length + box.length);
    out.set(nonce, 0);
    out.set(box, nonce.length);
    return out;
  }

  function addRow(n) {
    var li = document.createElement("li");
    li.textContent = "Foto " + n + ": preparazione…";
    log.insertBefore(li, log.firstChild);
    return li;
  }

  var count = 0;

  async function sendOne(file) {
    count += 1;
    var row = addRow(count);
    var label = "Foto " + count;
    var jpeg;
    try {
      jpeg = await toJpeg(file);
    } catch (e) {
      row.className = "bad";
      row.textContent = label + ": il telefono non riesce ad aprire questa immagine.";
      return;
    }
    row.textContent = label + ": invio…";
    var res;
    try {
      res = await fetch("/foto", {
        method: "POST",
        body: seal(jpeg),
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
      var total = (await res.json()).photos;
      row.className = "ok";
      row.textContent = label + ": salvata nella scheda.";
      setStatus(total === 1 ? "1 foto salvata." : total + " foto salvate.", false);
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

  inputs.forEach(function (input) {
    input.addEventListener("change", function () {
      var files = Array.prototype.slice.call(input.files || []);
      input.value = "";
      files.forEach(function (f) {
        queue.push(f);
      });
      pump();
    });
  });
})();
