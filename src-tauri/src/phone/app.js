// Pagina del telefono (vedi `phone/mod.rs`). La chiave arriva solo nel frammento dell'indirizzo
// (`#k=...`), che il browser non manda al server. Foto e documenti fotografati vengono
// ridimensionati in JPEG (questo toglie anche i dati nascosti, come la posizione), gli altri
// file partono così come sono. Ogni invio è cifrato con nacl.secretbox: tipo (`Kind` in Rust),
// lunghezza del nome, nome scelto qui e file.
"use strict";
(function () {
  var MAX_SIDE = 3500;
  var PHOTO = 1;
  var PAPER = 2;
  var FILE = 3;
  var QUALITY = { 1: 0.85, 2: 0.9 };
  var WHAT = { 1: "Foto", 2: "Documento", 3: "File" };
  var MAX_FILE = 50 * 1024 * 1024;
  /** Caratteri del nome scritto qui (il computer ne tiene al massimo 120, estensione compresa). */
  var MAX_NAME = 100;

  var $ = function (id) {
    return document.getElementById(id);
  };
  var statusLine = $("status");
  var log = $("log");
  var choose = $("choose");
  var confirmBox = $("confirm");
  var nameInput = $("name");
  /** Ogni pulsante con il tipo dei file che sceglie. */
  var sources = [
    [$("take"), PHOTO],
    [$("paper"), PAPER],
    [$("pick"), PHOTO],
    [$("file"), FILE],
  ];
  var inputs = sources.map(function (s) {
    return s[0];
  });
  var controls = Array.prototype.slice.call(document.querySelectorAll(".button"));

  function setStatus(text, bad) {
    statusLine.textContent = text;
    statusLine.className = bad ? "bad" : "";
  }

  /** Fine del collegamento: niente più invii da questa pagina. */
  function disable(text, bad) {
    controls.forEach(function (b) {
      b.classList.add("off");
      if (b.tagName === "BUTTON") b.disabled = true;
    });
    inputs.forEach(function (i) {
      i.disabled = true;
    });
    confirmBox.hidden = true;
    queue = [];
    setStatus(text, bad !== false);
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
  var ended = false;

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

  /** `nonce || secretbox(plain)`; azzera `plain`. */
  function seal(plain) {
    var nonce = nacl.randomBytes(24);
    var box = nacl.secretbox(plain, nonce, key);
    plain.fill(0);
    var out = new Uint8Array(nonce.length + box.length);
    out.set(nonce, 0);
    out.set(box, nonce.length);
    return out;
  }

  /** Nome in UTF-8, al massimo 255 byte (un byte ne dice la lunghezza). */
  function nameBytes(name) {
    var enc = new TextEncoder();
    var chars = Array.from(name);
    var bytes = enc.encode(name);
    while (bytes.length > 255) {
      chars.pop();
      bytes = enc.encode(chars.join(""));
    }
    return bytes;
  }

  function packItem(kind, name, data) {
    var n = nameBytes(name);
    var plain = new Uint8Array(2 + n.length + data.length);
    plain[0] = kind;
    plain[1] = n.length;
    plain.set(n, 2);
    plain.set(data, 2 + n.length);
    data.fill(0);
    return seal(plain);
  }

  function addRow(label) {
    var li = document.createElement("li");
    li.textContent = label + ": preparazione…";
    log.insertBefore(li, log.firstChild);
    return li;
  }

  /** "referto.panoramica.pdf" → ["referto.panoramica", ".pdf"]. */
  function splitName(name) {
    var dot = name.lastIndexOf(".");
    if (dot <= 0 || name.length - dot > 10) return [name, ""];
    return [name.slice(0, dot), name.slice(dot)];
  }

  // ───── scelta del nome ─────

  var pending = null;

  function ask(files, kind) {
    pending = { files: files, kind: kind };
    var one = files.length === 1;
    var ext = kind === FILE ? (one ? splitName(files[0].name || "")[1] : "") : ".jpg";
    $("ext").textContent = ext;
    $("ext").hidden = !ext;
    nameInput.value = kind === FILE && one ? splitName(files[0].name || "")[0].slice(0, MAX_NAME) : "";
    if (kind === FILE) {
      $("confirm-what").textContent = one ? files[0].name || "1 file" : files.length + " file";
      nameInput.placeholder = one ? "Nome del file" : "Facoltativo";
      $("name-hint").textContent = one ? "" : "Se lo lasci vuoto, i file tengono i loro nomi.";
    } else {
      $("confirm-what").textContent = one ? (kind === PAPER ? "Documento fotografato" : "Foto") : files.length + " " + (kind === PAPER ? "documenti" : "foto");
      nameInput.placeholder = "Facoltativo";
      $("name-hint").textContent = 'Se lo lasci vuoto: "' + (kind === PAPER ? "Documento" : "Foto") + ' dal telefono" con data e ora.';
    }
    $("confirm-many").hidden = one;
    var preview = $("preview");
    if (preview.src) URL.revokeObjectURL(preview.src);
    preview.removeAttribute("src");
    preview.hidden = true;
    if (one && /^image\//.test(files[0].type || "")) {
      preview.src = URL.createObjectURL(files[0]);
      preview.hidden = false;
    }
    choose.hidden = true;
    confirmBox.hidden = false;
    nameInput.focus();
  }

  function closeAsk() {
    var preview = $("preview");
    if (preview.src) URL.revokeObjectURL(preview.src);
    preview.removeAttribute("src");
    pending = null;
    confirmBox.hidden = true;
    choose.hidden = false;
  }

  function confirmSend() {
    if (!pending) return;
    var files = pending.files;
    var kind = pending.kind;
    var typed = nameInput.value.replace(/\s+/g, " ").trim().slice(0, MAX_NAME);
    files.forEach(function (f, i) {
      var base = typed;
      if (base && files.length > 1) base += " (" + (i + 1) + ")";
      var name = base;
      if (kind === FILE) {
        var parts = splitName(f.name || "");
        name = (base || parts[0]) + parts[1];
      }
      queue.push({ file: f, kind: kind, name: name });
    });
    closeAsk();
    pump();
  }

  $("send").addEventListener("click", confirmSend);
  $("cancel").addEventListener("click", closeAsk);
  nameInput.addEventListener("keydown", function (e) {
    if (e.key === "Enter") {
      e.preventDefault();
      confirmSend();
    }
  });

  // ───── invio ─────

  var count = 0;

  async function prepare(item) {
    if (item.file.size > MAX_FILE) throw new Error("file troppo grande (massimo 50 MB).");
    if (item.kind === FILE) return new Uint8Array(await item.file.arrayBuffer());
    try {
      return await toJpeg(item.file, item.kind);
    } catch (e) {
      throw new Error("il telefono non riesce ad aprire questa immagine.");
    }
  }

  async function sendOne(item) {
    count += 1;
    var shown = item.name ? item.name + (item.kind === FILE ? "" : ".jpg") : WHAT[item.kind];
    var label = count + ". " + shown;
    var row = addRow(label);
    var data;
    try {
      data = await prepare(item);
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
        body: packItem(item.kind, item.name, data),
        credentials: "same-origin",
        cache: "no-store",
        headers: { "Content-Type": "application/octet-stream" },
      });
    } catch (e) {
      row.className = "bad";
      row.textContent = label + ": non inviato.";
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
    while (queue.length > 0 && !ended) await sendOne(queue.shift());
    busy = false;
  }

  sources.forEach(function (source) {
    var input = source[0];
    input.addEventListener("change", function () {
      var files = Array.prototype.slice.call(input.files || []);
      input.value = "";
      if (files.length > 0) ask(files, source[1]);
    });
  });

  // ───── fine ─────

  async function finish(lock) {
    if (busy || queue.length > 0) {
      setStatus("Aspetta che finiscano gli invii, poi disconnetti.", true);
      return;
    }
    if (lock && !window.confirm("Bloccare l'archivio sul computer? Per riaprirlo servirà la password.")) return;
    var res;
    try {
      res = await fetch("/fine", {
        method: "POST",
        body: seal(new Uint8Array([lock ? 1 : 0])),
        credentials: "same-origin",
        cache: "no-store",
        headers: { "Content-Type": "application/octet-stream" },
      });
    } catch (e) {
      disable("Il computer non risponde: il collegamento è già chiuso.");
      return;
    }
    if (!res.ok) {
      var message = await res.text();
      if (res.status === 403) disable(message);
      else setStatus(message, true);
      return;
    }
    ended = true;
    disable(
      lock ? "Disconnesso e archivio bloccato sul computer. Puoi chiudere questa pagina." : "Disconnesso. Puoi chiudere questa pagina.",
      false,
    );
  }

  $("finish").addEventListener("click", function () {
    finish(false);
  });
  $("finish-lock").addEventListener("click", function () {
    finish(true);
  });
})();
