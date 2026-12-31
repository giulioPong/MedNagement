// Pagina del telefono (vedi `phone/mod.rs`). La chiave arriva solo nel frammento dell'indirizzo
// (`#k=...`), che il browser non manda al server. Foto e documenti fotografati vengono
// ridimensionati in JPEG (questo toglie anche i dati nascosti, come la posizione), gli altri
// file partono così come sono. Ogni invio è cifrato con nacl.secretbox: tipo (`Kind` in Rust),
// scheda, nome scelto qui e file. Nota di seduta, dati del paziente, anamnesi e appuntamenti passano da
// `/scheda` come JSON cifrato, e la risposta (i dati attuali) torna cifrata.
//
// La pagina segue la scheda aperta sul computer (`/paziente`, ogni pochi secondi). Se qui c'è
// qualcosa di non inviato NON cambia scheda da sola: avvisa e lascia scegliere. Ogni invio porta
// con sé la scheda per cui è stato preparato, mai quella aperta nel momento in cui parte.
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
  /** Ogni quanto si chiede la scheda aperta (il computer ci dà in pausa dopo 20 secondi). */
  var FOLLOW_EVERY = 2500;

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

  function setStatus(text, bad) {
    statusLine.textContent = text;
    statusLine.className = bad ? "bad" : "";
  }

  /**
   * Fine del collegamento: niente più invii, e nessun dato del paziente resta in questa pagina
   * (né a schermo né nei campi nascosti). Rimane solo quante cose non sono arrivate.
   */
  function disable(text, bad, locked) {
    if (ended) return;
    ended = true;
    remember(null);
    history.replaceState(null, "", "/");
    if (patient) lost = draftsLeft();
    wipe();
    Array.prototype.forEach.call(document.querySelectorAll("button, input, textarea, select"), function (el) {
      el.disabled = true;
    });
    $("offline").hidden = true;
    $("end").hidden = true;
    $("covered").hidden = true;
    $("waiting").hidden = false;
    $("waiting-title").textContent = locked ? "Archivio bloccato" : "Collegamento chiuso";
    $("waiting-text").textContent = text;
    statusLine.hidden = false;
    endBad = bad !== false;
    showLost();
  }

  /** Cosa è rimasto a metà, senza nomi: "1 nota", "2 file"... */
  var lost = [];
  var endBad = true;

  /** Foto scattate mentre il collegamento finiva: non si tengono, ma si dice che non sono partite. */
  function lateFiles(n) {
    lost.push({ op: "pending", text: n === 1 ? "1 file scelto" : n + " file scelti", unknown: false });
    showLost();
  }

  function draftsLeft() {
    var out = [];
    var add = function (op, text, written) {
      // `before`: un invio precedente era già rimasto senza risposta
      if (uncertain[op]) out.push({ op: op, text: text, unknown: true, before: !!uncertain[op].row });
      else if (written) out.push({ op: op, text: text, unknown: false });
    };
    add("note", "una nota", filled(["note-reason", "note-body", "note-next"]));
    add("contacts", "le modifiche ai dati", cardLoaded && !unchanged(CONTACTS, values(CONTACTS)));
    add("anamnesis", "le modifiche all'anamnesi", cardLoaded && !unchanged(ANAMNESIS, values(ANAMNESIS)));
    add("appointment", "un appuntamento", filled(AGENDA_FIELDS));
    if (pending) out.push({ op: "pending", text: pending.files.length === 1 ? "1 file scelto" : pending.files.length + " file scelti", unknown: false });
    return out;
  }

  /** Alla fine: cosa non è stato inviato e cosa non si sa. Un invio in corso può ancora chiarirsi. */
  function showLost() {
    var files = function (state) {
      var n = items.filter(function (i) {
        return i.state === state;
      }).length;
      return n === 0 ? [] : [n === 1 ? "1 file" : n + " file"];
    };
    var drafts = function (unknown) {
      return lost
        .filter(function (l) {
          return l.unknown === unknown;
        })
        .map(function (l) {
          return l.text;
        });
    };
    var no = files("waiting").concat(files("failed"), drafts(false));
    var maybe = files("sending").concat(files("unknown"), drafts(true));
    var parts = [];
    if (no.length > 0) parts.push("Non inviato: " + no.join(", ") + ".");
    if (maybe.length > 0) parts.push("Esito sconosciuto, controlla nella scheda sul computer: " + maybe.join(", ") + ".");
    setStatus(parts.join(" "), endBad || parts.length > 0);
  }

  /** Toglie dalla pagina tutto quello che riguarda un paziente. */
  function wipe() {
    if (pending) closeAsk();
    $("work").hidden = true;
    Array.prototype.forEach.call(document.querySelectorAll("#work input, #work textarea"), function (el) {
      el.value = "";
    });
    ["who", "who-birth", "who-allergies", "other-text", "other-go", "ag-busy", "contacts-conflict", "anamnesis-conflict", "confirm-what", "ext", "log"].forEach(
      function (id) {
        $(id).textContent = "";
      },
    );
    setStatus("", false);
    items.forEach(function (i) {
      i.file = i.name = i.label = i.patient = null;
    });
    queue = [];
    uncertain = {};
    patient = remote = saved = taken = null;
    cardLoaded = false;
  }

  /** Dopo tanto senza risposte non si sa più se l'archivio è aperto: si coprono i dati, senza perderli. */
  var COVER_AFTER = 60000;
  var lastContact = Date.now();
  var covered = false;
  /** Cambia ogni volta che la pagina si nasconde o ricompare: le risposte chieste prima non valgono più. */
  var epoch = 0;

  function cover(on) {
    if (ended) return;
    covered = on;
    $("work").hidden = on || !patient;
    log.hidden = on; // anche qui ci sono nomi
    statusLine.hidden = on;
    $("covered").hidden = !on || !(patient || log.firstChild);
  }

  /** Il computer non risponde: si continua a provare, quello che è scritto qui resta. */
  function setOffline(on) {
    if (!ended) $("offline").hidden = !on;
  }

  function fromHex(h, length) {
    if (h.length !== length * 2 || !/^[0-9a-f]+$/.test(h)) return null;
    var out = new Uint8Array(length);
    for (var i = 0; i < length; i++) out[i] = parseInt(h.substr(i * 2, 2), 16);
    return out;
  }

  function toHex(bytes) {
    return Array.prototype.map
      .call(bytes, function (b) {
        return (b < 16 ? "0" : "") + b.toString(16);
      })
      .join("");
  }

  // ───── accesso ─────
  //
  // `{ t: token del QR, k: chiave, a: codice di accesso di questo telefono }`, in esadecimale.
  // Arriva nell'indirizzo, dopo `#`, e passa subito nella memoria del browser per questa pagina:
  // così non resta in vista né nelle schede riaperte, e a collegamento finito si cancella (la
  // cronologia può comunque ricordare il link del QR). Riaprendo il browser, o di nuovo quel link,
  // lo stesso telefono rientra.

  var STORE = "collegamento";

  function remembered() {
    try {
      return JSON.parse(localStorage.getItem(STORE)) || {};
    } catch (e) {
      return {};
    }
  }

  function remember(value) {
    try {
      if (value) localStorage.setItem(STORE, JSON.stringify(value));
      else localStorage.removeItem(STORE);
    } catch (e) {
      // memoria non disponibile (navigazione privata): resta l'indirizzo
    }
  }

  var link = (function () {
    var fragment = new URLSearchParams(location.hash.slice(1));
    var here = { t: fragment.get("t") || "", k: fragment.get("k") || "", a: fragment.get("a") || "" };
    var old = remembered();
    if (!here.k) return old;
    if (!here.a && old.k === here.k) here.a = old.a;
    return here;
  })();
  var key = fromHex(link.k || "", 32);
  var queue = [];
  /** Tutti i file di questa pagina, con `state`: waiting, sending, saved, failed, unknown. */
  var items = [];
  /** File in attesa di conferma: `{ files: [{ file, url }], kind, camera }`. */
  var pending = null;
  /** Invii senza risposta, `{ id, text, row }` per tipo: forse salvati, forse no. */
  var uncertain = {};
  var busy = false;
  var ended = false;
  /** Scheda mostrata qui, `{ id, name }`: gli invii vanno a questa. */
  var patient = null;
  /** Scheda aperta adesso sul computer. */
  var remote = null;

  /** "Rossi Mario · 14/03/1958 (68 anni)": due pazienti possono avere lo stesso nome. */
  function birth(iso) {
    var d = (iso || "").split("-").map(Number);
    if (d.length !== 3 || !d[0]) return "";
    var now = new Date();
    var age = now.getFullYear() - d[0] - (now.getMonth() + 1 < d[1] || (now.getMonth() + 1 === d[1] && now.getDate() < d[2]) ? 1 : 0);
    return iso.split("-").reverse().join("/") + " (" + (age === 1 ? "1 anno" : age + " anni") + ")";
  }

  function identity(p) {
    var b = birth(p.birthDate);
    return p.name + (b ? " · " + b : "");
  }

  /** Chiesto, e non ne ha: diverso da un campo vuoto (come `src/allergies.ts`). */
  var NO_ALLERGIES = "Nessuna allergia nota";
  function noAllergies(text) {
    return text.trim().replace(/\s+/g, " ").replace(/\.$/, "").toLowerCase() === NO_ALLERGIES.toLowerCase();
  }

  /** Chi è e a cosa è allergico: sempre in alto, in ogni sezione. */
  function showWho() {
    $("who").textContent = patient.name;
    $("who-birth").textContent = birth(patient.birthDate);
    var allergies = (patient.allergies || "").trim();
    var none = noAllergies(allergies);
    $("who-allergies").textContent = none ? NO_ALLERGIES : allergies ? "Allergie: " + allergies : "Allergie non indicate";
    $("who-allergies").className = allergies && !none ? "some" : "";
  }

  /** Dati più nuovi per la stessa scheda. L'oggetto resta lo stesso: lo usano gli invii in corso. */
  function updateWho(next) {
    patient.name = next.name;
    patient.birthDate = next.birthDate;
    patient.allergies = next.allergies;
    showWho();
  }

  function cardWho(card) {
    updateWho({ name: (card.lastName + " " + card.firstName).trim(), birthDate: card.birthDate, allergies: card.allergies });
  }

  if (!key || !window.nacl || !window.fetch) {
    ended = true;
    $("end").hidden = true;
    $("waiting-title").textContent = "Telefono non collegato";
    $("waiting-text").textContent = "Apri questa pagina inquadrando il codice mostrato sul computer.";
    return;
  }
  // prima di usarlo si conserva: se la risposta si perde o il browser si chiude, vale ancora
  if (!fromHex(link.a || "", 16)) link.a = toHex(nacl.randomBytes(16));
  remember(link);
  // senza memoria (navigazione privata) l'indirizzo è l'unico posto: ci resta fino alla fine
  history.replaceState(null, "", remembered().k === link.k ? "/" : "/#t=" + link.t + "&k=" + link.k + "&a=" + link.a);

  // ───── sezioni ─────

  var tabs = ["files", "note", "card", "agenda"];

  function showTab(name) {
    tabs.forEach(function (t) {
      $(t).hidden = t !== name;
      $("tab-" + t).setAttribute("aria-selected", t === name ? "true" : "false");
      // con Tab si entra solo nella sezione scelta; tra le sezioni ci si muove con le frecce
      $("tab-" + t).tabIndex = t === name ? 0 : -1;
    });
    setStatus("", false);
    if (name === "card") loadCard();
    else follow();
  }

  tabs.forEach(function (t) {
    $("tab-" + t).addEventListener("click", function () {
      showTab(t);
    });
  });

  // frecce, Inizio e Fine tra le sezioni visibili, come nelle schede del computer
  document.querySelector(".tabs").addEventListener("keydown", function (e) {
    var shown = tabs.filter(function (t) {
      return !$("tab-" + t).hidden;
    });
    var at = shown.indexOf(String(e.target.id).replace("tab-", ""));
    if (at < 0) return;
    var to =
      e.key === "ArrowRight" ? (at + 1) % shown.length
      : e.key === "ArrowLeft" ? (at - 1 + shown.length) % shown.length
      : e.key === "Home" ? 0
      : e.key === "End" ? shown.length - 1
      : -1;
    if (to < 0) return;
    e.preventDefault();
    showTab(shown[to]);
    $("tab-" + shown[to]).focus();
  });

  // ───── cifratura ─────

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

  /** Apre `nonce || secretbox(JSON)` arrivato dal computer; `null` se non è autentico. */
  function openReply(bytes) {
    if (bytes.length < 24 + 16) return null;
    var plain = nacl.secretbox.open(bytes.subarray(24), bytes.subarray(0, 24), key);
    if (!plain) return null;
    try {
      return JSON.parse(new TextDecoder().decode(plain));
    } catch (e) {
      return null;
    } finally {
      plain.fill(0);
    }
  }

  async function post(path, body, signal) {
    var res = await fetch(path, {
      method: "POST",
      body: body,
      credentials: "same-origin",
      cache: "no-store",
      signal: signal,
      headers: { "Content-Type": "application/octet-stream", "X-Accesso": link.a },
    });
    // il browser l'ha rimandata da solo e la prima era arrivata: com'è andata non si sa
    if (res.status === 409) throw new Error("risposta persa");
    return res;
  }

  // ───── foto e file ─────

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

  /** Numero di un invio: riprovando resta lo stesso, così il computer non lo salva due volte. */
  function newId() {
    return nacl.randomBytes(16);
  }

  /** `numero || tipo || scheda || nome || file`. */
  function packItem(requestId, kind, patientId, name, data) {
    var id = nameBytes(patientId);
    var n = nameBytes(name);
    var all = new Uint8Array(19 + id.length + n.length + data.length);
    all.set(requestId, 0);
    var plain = all.subarray(16);
    plain[0] = kind;
    plain[1] = id.length;
    plain.set(id, 2);
    plain[2 + id.length] = n.length;
    plain.set(n, 3 + id.length);
    plain.set(data, 3 + id.length + n.length);
    data.fill(0);
    return seal(all);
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

  // ───── scelta del nome, con più scatti di fila ─────

  function ask(files, kind, camera) {
    pending = { files: [], kind: kind, camera: camera };
    nameInput.value = kind === FILE && files.length === 1 ? splitName(files[0].name || "")[0].slice(0, MAX_NAME) : "";
    addPending(files);
    choose.hidden = true;
    confirmBox.hidden = false;
    if (!camera) nameInput.focus();
  }

  function addPending(files) {
    files.forEach(function (f) {
      var url = pending.kind !== FILE && /^image\//.test(f.type || "") ? URL.createObjectURL(f) : null;
      pending.files.push({ file: f, url: url });
    });
    renderPending();
  }

  function renderPending() {
    var kind = pending.kind;
    var n = pending.files.length;
    var one = n === 1;
    var ext = kind === FILE ? (one ? splitName(pending.files[0].file.name || "")[1] : "") : ".jpg";
    $("ext").textContent = ext;
    $("ext").hidden = !ext;
    if (kind === FILE) {
      $("confirm-what").textContent = one ? pending.files[0].file.name || "1 file" : n + " file";
      nameInput.placeholder = one ? "Nome del file" : "Facoltativo";
      $("name-hint").textContent = one ? "" : "Se lo lasci vuoto, i file tengono i loro nomi.";
    } else {
      var paper = kind === PAPER;
      $("confirm-what").textContent = one ? (paper ? "Documento fotografato" : "Foto") : n + " " + (paper ? "documenti" : "foto");
      nameInput.placeholder = "Facoltativo";
      $("name-hint").textContent = 'Se lo lasci vuoto: "' + (paper ? "Documento" : "Foto") + ' dal telefono" con data e ora.';
    }
    $("confirm-many").hidden = one;
    // altri scatti con la fotocamera, o altri file dalla stessa fonte
    var more = $("more");
    more.multiple = !pending.camera;
    more.accept = kind === FILE ? "" : "image/*";
    if (pending.camera) more.setAttribute("capture", "environment");
    else more.removeAttribute("capture");
    $("more-label").textContent = pending.camera
      ? kind === PAPER
        ? "Fotografa un'altra pagina"
        : "Scatta un'altra"
      : kind === FILE
        ? "Aggiungi altri file"
        : "Aggiungi altre foto";
    $("send").textContent = one ? "Invia" : "Invia tutti (" + n + ")";

    var list = $("thumbs");
    list.textContent = "";
    pending.files.forEach(function (p, i) {
      var li = document.createElement("li");
      if (p.url) {
        var img = document.createElement("img");
        img.src = p.url;
        img.alt = (kind === PAPER ? "Documento " : "Foto ") + (i + 1);
        li.appendChild(img);
      } else {
        li.className = "file";
        li.textContent = p.file.name || "File " + (i + 1);
      }
      var x = document.createElement("button");
      x.type = "button";
      x.textContent = "✕";
      x.setAttribute("aria-label", "Togli " + (p.url ? (kind === PAPER ? "il documento " : "la foto ") + (i + 1) : p.file.name || "il file"));
      x.addEventListener("click", function () {
        removePending(i);
      });
      li.appendChild(x);
      list.appendChild(li);
    });
  }

  function removePending(i) {
    var gone = pending.files.splice(i, 1)[0];
    if (gone && gone.url) URL.revokeObjectURL(gone.url);
    if (pending.files.length === 0) closeAsk();
    else renderPending();
  }

  function closeAsk() {
    if (pending) {
      pending.files.forEach(function (p) {
        if (p.url) URL.revokeObjectURL(p.url);
      });
    }
    $("thumbs").textContent = "";
    pending = null;
    nameInput.blur(); // un campo nascosto con il cursore terrebbe ferma la scheda
    confirmBox.hidden = true;
    choose.hidden = false;
  }

  function confirmSend() {
    if (!pending || !patient) return;
    var to = patient;
    var files = pending.files.map(function (p) {
      return p.file;
    });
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
      enqueue({ file: f, kind: kind, name: name, patient: to, id: newId() });
    });
    closeAsk();
    pump();
    follow();
  }

  $("send").addEventListener("click", confirmSend);
  $("cancel").addEventListener("click", function () {
    closeAsk();
    follow();
  });
  nameInput.addEventListener("keydown", function (e) {
    if (e.key === "Enter") {
      e.preventDefault();
      confirmSend();
    }
  });

  // ───── invio dei file ─────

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

  /** In coda, con la sua riga: si vede da subito cosa deve ancora partire. */
  function enqueue(item) {
    count += 1;
    var shown = item.name ? item.name + (item.kind === FILE ? "" : ".jpg") : WHAT[item.kind];
    var label = count + ". " + shown + " (" + identity(item.patient) + ")";
    var row = addRow(label);
    row.textContent = label + ": in attesa…";
    item.label = label;
    item.row = row;
    item.state = "waiting";
    items.push(item);
    queue.push(item);
  }

  async function sendOne(item) {
    var label = item.label;
    var row = item.row;
    row.className = "";
    row.textContent = label + ": preparazione…";
    var data;
    try {
      data = await prepare(item);
    } catch (e) {
      item.state = "failed";
      if (ended) return;
      row.className = "bad";
      row.textContent = label + ": " + e.message;
      return;
    }
    if (ended) return; // resta "in attesa": lo conta `showLost`
    item.state = "sending";
    row.textContent = label + ": invio…";
    var res;
    var answer;
    var message;
    try {
      res = await post("/file", packItem(item.id, item.kind, item.patient.id, item.name, data));
      if (res.ok) answer = await res.json();
      else message = await res.text();
    } catch (e) {
      // può essere arrivato lo stesso: si è persa solo la risposta
      item.state = "unknown";
      if (ended) return;
      row.className = "bad";
      row.textContent = label + ": esito sconosciuto, il computer non ha risposto. Riprovando non si salva due volte.";
      setOffline(true);
      retryButton(row, item);
      return;
    }
    item.state = res.ok ? "saved" : "failed";
    if (ended) return;
    if (res.ok) {
      row.className = "ok";
      row.textContent = label + ": salvato in " + answer.category + ".";
      setStatus(answer.received === 1 ? "1 file salvato." : answer.received + " file salvati.", false);
      return;
    }
    row.className = "bad";
    row.textContent = label + ": " + message;
    if (res.status === 403 || res.status === 423) disable(message, true, res.status === 423);
    else if (res.status === 500) retryButton(row, item);
  }

  /** "Riprova" per un file non salvato: resta destinato alla sua scheda. */
  function retryButton(row, item) {
    var b = document.createElement("button");
    b.type = "button";
    b.className = "retry";
    b.textContent = "Riprova";
    b.addEventListener("click", function () {
      row.textContent = item.label + ": in attesa…";
      row.className = "";
      item.state = "waiting";
      queue.push(item);
      pump();
    });
    row.appendChild(b);
  }

  async function pump() {
    if (busy) return;
    busy = true;
    while (queue.length > 0 && !ended) await sendOne(queue.shift());
    busy = false;
    if (ended) showLost();
  }

  /** Fotocamera o scelta file aperta: la scheda non cambia finché non si torna qui. */
  var picking = false;
  document.addEventListener(
    "click",
    function () {
      picking = false;
    },
    true,
  );

  sources.forEach(function (source) {
    var input = source[0];
    input.addEventListener("click", function () {
      picking = true;
    });
    input.addEventListener("cancel", function () {
      picking = false;
      follow();
    });
    input.addEventListener("change", function () {
      picking = false;
      var files = Array.prototype.slice.call(input.files || []);
      input.value = "";
      if (files.length > 0 && ended) lateFiles(files.length);
      else if (files.length > 0) ask(files, source[1], input.hasAttribute("capture"));
    });
  });
  $("more").addEventListener("change", function () {
    var files = Array.prototype.slice.call($("more").files || []);
    $("more").value = "";
    if (files.length > 0 && ended) lateFiles(files.length);
    else if (files.length > 0 && pending) addPending(files);
  });

  // ───── nota di seduta, dati e anamnesi ─────

  var saving = false;
  /** Un salvataggio alla volta: mentre uno è in corso tutti i "Salva" sono spenti, così un
   * secondo tocco non va perso dietro il messaggio di riuscita del primo. */
  var SAVE_BUTTONS = ["note-send", "contacts-send", "anamnesis-send", "ag-send"];

  function setSaving(on) {
    saving = on;
    SAVE_BUTTONS.forEach(function (id) {
      $(id).disabled = on || ended;
    });
  }

  /** Le richieste che scrivono: i campi da tenere fermi e il nome per l'elenco in fondo. */
  var WRITES = {
    note: { fields: ["note-date", "note-reason", "note-body", "note-next"], label: "Nota" },
    contacts: { fields: ["c-last", "c-first", "c-phone", "c-email", "c-address"], label: "Dati del paziente" },
    anamnesis: { fields: ["a-allergies", "a-conditions", "a-medications", "a-notes"], label: "Anamnesi" },
    appointment: { fields: ["ag-day", "ag-time", "ag-duration", "ag-reason"], label: "Appuntamento" },
  };
  /** Mentre si salva i campi si leggono e basta: quello scritto dopo l'invio andrebbe perso. */
  function holdFields(op, on) {
    if (!WRITES[op]) return;
    WRITES[op].fields.forEach(function (id) {
      var el = $(id);
      if (el.tagName === "SELECT") el.disabled = on || ended;
      else el.readOnly = on;
    });
  }

  function settle(op) {
    if (uncertain[op] && uncertain[op].row) uncertain[op].row.remove();
    delete uncertain[op];
  }

  function lostReply(op) {
    if (ended) return; // già contato tra gli esiti sconosciuti
    setOffline(true);
    if (!WRITES[op]) {
      setStatus("Il computer non risponde: riprova.", true);
      return;
    }
    var last = uncertain[op];
    if (!last.row) {
      last.row = addRow(WRITES[op].label);
      last.row.className = "bad";
      last.row.textContent = WRITES[op].label + " (" + patient.name + "): esito sconosciuto, controlla nella scheda sul computer.";
    }
    setStatus(
      "Esito sconosciuto: il computer non ha risposto. Quello che hai scritto resta qui: premi di nuovo il pulsante, se era già salvato non si ripete.",
      true,
    );
  }

  /**
   * Numero dell'invio. Se il precedente è rimasto senza risposta: stesso testo, stesso numero;
   * testo cambiato, prima si chiede al computer se quello era arrivato, per non fare un doppione.
   * `null` se non si deve inviare.
   */
  async function requestId(op, text) {
    var last = uncertain[op];
    if (last && last.text === text) return last.id;
    if (last && (op === "note" || op === "appointment")) {
      var res = await post("/scheda", seal(new TextEncoder().encode(JSON.stringify({ outcomeOf: last.id }))));
      if (!res.ok) {
        var message = await res.text();
        if (res.status === 403 || res.status === 423) disable(message, true, res.status === 423);
        else setStatus(message, true);
        return null;
      }
      var answer = openReply(new Uint8Array(await res.arrayBuffer()));
      if (!answer) throw new Error("risposta");
      settle(op);
      if (
        answer.saved &&
        !window.confirm(
          "Il computer aveva già salvato la versione di prima, senza le ultime modifiche. Salvare anche questa, come una seconda voce?",
        )
      ) {
        setStatus("La versione di prima è già salvata: per correggerla usa il computer. Questa resta qui, non inviata.", true);
        return null;
      }
    }
    settle(op);
    var id = toHex(newId());
    uncertain[op] = { id: id, text: text, row: null };
    return id;
  }

  /** Richiesta cifrata per la scheda; i dati aggiornati, oppure `null` (messaggio già a schermo). */
  async function record(request) {
    if (ended || !patient) return null;
    if (saving) {
      setStatus("Aspetta che finisca il salvataggio in corso, poi riprova.", true);
      return null;
    }
    var op = request.op;
    setSaving(true);
    holdFields(op, true);
    try {
      var envelope = { patientId: patient.id, request: request };
      var res;
      var message;
      var card;
      try {
        if (WRITES[op]) {
          var id = await requestId(op, JSON.stringify(envelope));
          if (!id) return null;
          envelope.requestId = id;
        }
        res = await post("/scheda", seal(new TextEncoder().encode(JSON.stringify(envelope))));
        if (res.ok) card = openReply(new Uint8Array(await res.arrayBuffer()));
        else message = await res.text();
      } catch (e) {
        lostReply(op);
        return null;
      }
      if (ended) {
        // il collegamento è finito mentre si salvava, ma la risposta è arrivata: si sa com'è andata
        lost = lost.filter(function (l) {
          if (l.op === op && !res.ok && !l.before) l.unknown = false;
          return l.op !== op || !card;
        });
        showLost();
        return null;
      }
      if (!res.ok) {
        if (res.status === 403 || res.status === 423) {
          // rifiutata: non salvata, a meno che un invio di prima non sia rimasto senza risposta
          if (uncertain[op] && !uncertain[op].row) settle(op);
          disable(message, true, res.status === 423);
        } else {
          settle(op); // rifiutato o non riuscito: di sicuro non è salvato
          setStatus(message, true);
        }
        return null;
      }
      if (!card) {
        lostReply(op);
        return null;
      }
      settle(op);
      return card;
    } finally {
      setSaving(false);
      holdFields(op, false);
    }
  }

  function today() {
    var d = new Date();
    var pad = function (n) {
      return (n < 10 ? "0" : "") + n;
    };
    return d.getFullYear() + "-" + pad(d.getMonth() + 1) + "-" + pad(d.getDate());
  }
  $("note-date").value = today();
  $("note-date").max = today();

  $("note-send").addEventListener("click", async function () {
    var reason = $("note-reason").value.trim();
    var body = $("note-body").value.trim();
    if (!reason && !body) {
      setStatus("Scrivi il motivo o l'appunto.", true);
      return;
    }
    setStatus("Salvataggio…", false);
    var card = await record({
      op: "note",
      visitDate: $("note-date").value || today(),
      reason: reason,
      body: body,
      nextVisitDate: $("note-next").value || null,
    });
    if (!card) return;
    $("note-reason").value = "";
    $("note-body").value = "";
    $("note-next").value = "";
    setStatus("Nota salvata nel diario di " + identity(patient) + ".", false);
    var row = addRow("Nota");
    row.className = "ok";
    row.textContent = "Nota" + (reason ? " \"" + reason + "\"" : "") + " (" + identity(patient) + "): salvata nel diario.";
    follow();
  });

  /** Campi dei due moduli della scheda, con il nome nel JSON. */
  var CONTACTS = [
    ["c-last", "lastName"],
    ["c-first", "firstName"],
    ["c-phone", "phone"],
    ["c-email", "email"],
    ["c-address", "address"],
  ];
  var ANAMNESIS = [
    ["a-allergies", "allergies"],
    ["a-conditions", "conditions"],
    ["a-medications", "medications"],
    ["a-notes", "clinicalNotes"],
  ];
  /** Ultimi dati arrivati dal computer: per sapere se c'è qualcosa da salvare. */
  var saved = null;
  var cardLoaded = false;

  function fill(op, fields, card) {
    fields.forEach(function (f) {
      $(f[0]).value = card[f[1]] || "";
    });
    keep(op, fields, card);
    closeConflict(op);
  }

  function values(fields) {
    var out = {};
    fields.forEach(function (f) {
      out[f[1]] = $(f[0]).value.trim();
    });
    return out;
  }

  // Dati cambiati sul computer mentre qui si scriveva: il computer non salva e manda quelli di
  // adesso. I campi toccati solo di là si aggiornano; per quelli cambiati da tutti e due si
  // vedono le due versioni e si sceglie prima di salvare di nuovo.

  /** Campi ancora da scegliere per modulo (`contacts`, `anamnesis`). */
  var toChoose = { contacts: [], anamnesis: [] };

  function closeConflict(op) {
    toChoose[op] = [];
    $(op + "-conflict").hidden = true;
    $(op + "-conflict").textContent = "";
  }

  function line(box, text, strong) {
    var p = document.createElement("p");
    if (strong) {
      var s = document.createElement("strong");
      s.textContent = text;
      p.appendChild(s);
    } else p.textContent = text;
    box.appendChild(p);
    return p;
  }

  function openConflict(op, fields, card) {
    var box = $(op + "-conflict");
    closeConflict(op);
    line(box, "Non ancora salvato: questi dati sono stati cambiati sul computer.", true);
    var updated = [];
    fields.forEach(function (f) {
      var field = $(f[0]);
      var label = document.querySelector('label[for="' + f[0] + '"]').textContent;
      var before = (saved[f[1]] || "").trim();
      var mine = field.value.trim();
      var theirs = (card[f[1]] || "").trim();
      if (theirs === before || theirs === mine) return;
      if (mine === before) {
        field.value = theirs;
        updated.push(label);
        return;
      }
      toChoose[op].push(label);
      var item = document.createElement("div");
      item.className = "versions";
      line(item, label, true);
      line(item, "Sul computer: " + (theirs || "(vuoto)"));
      line(item, "Qui: " + (mine || "(vuoto)"));
      var choose = function (text, value) {
        var b = document.createElement("button");
        b.type = "button";
        b.className = "button";
        b.textContent = text;
        b.addEventListener("click", function () {
          if (ended || saving) return;
          if (value !== null) field.value = value;
          toChoose[op].splice(toChoose[op].indexOf(label), 1);
          item.remove();
          setStatus(toChoose[op].length > 0 ? "" : "Ora salva di nuovo.", false);
        });
        item.appendChild(b);
      };
      choose("Usa quella del computer", theirs);
      choose("Tieni la mia", null);
      if (op === "anamnesis" && mine && theirs) choose("Tieni tutte e due", f[1] !== "allergies" ? theirs + "\n" + mine : noAllergies(theirs) ? mine : noAllergies(mine) ? theirs : theirs + "\n" + mine);
      box.appendChild(item);
    });
    if (updated.length > 0) box.insertBefore(line(box, "Aggiornati con i dati del computer: " + updated.join(", ") + "."), box.children[1]);
    keep(op, fields, card);
    box.hidden = false;
    setStatus("Non ancora salvato: controlla le modifiche fatte sul computer.", true);
  }

  /** Ricorda i dati del computer e la loro versione, senza toccare i campi. */
  function keep(op, fields, card) {
    fields.forEach(function (f) {
      saved[f[1]] = card[f[1]] || "";
    });
    saved[op + "Version"] = card[op + "Version"];
  }

  function unchanged(fields, v) {
    return fields.every(function (f) {
      return v[f[1]] === (saved[f[1]] || "").trim();
    });
  }

  /** Scheda riaperta senza niente in sospeso: si rileggono i dati, che sul computer possono
   * essere cambiati (un'allergia nuova non deve restare invisibile qui). */
  async function refreshCard() {
    if (ended || saving || cardEdited()) return;
    var to = patient;
    var card = await record({ op: "read" });
    if (!card || patient !== to || cardEdited()) return;
    fill("contacts", CONTACTS, card);
    fill("anamnesis", ANAMNESIS, card);
  }

  function cardEdited() {
    return !(unchanged(CONTACTS, values(CONTACTS)) && unchanged(ANAMNESIS, values(ANAMNESIS)));
  }

  async function loadCard() {
    if (ended) return;
    if (cardLoaded) return refreshCard();
    $("card-wait").textContent = "Caricamento dei dati…";
    var to = patient;
    var card = await record({ op: "read" });
    if (patient !== to) return;
    if (!card) {
      $("card-wait").textContent = "Dati non disponibili. Riapri questa sezione per riprovare.";
      return;
    }
    saved = {};
    fill("contacts", CONTACTS, card);
    fill("anamnesis", ANAMNESIS, card);
    cardLoaded = true;
    $("card-wait").hidden = true;
    $("card-forms").hidden = false;
    follow();
  }

  async function saveForm(op, fields, done) {
    var v = values(fields);
    if (toChoose[op].length > 0) {
      setStatus("Scegli prima quale versione tenere: " + toChoose[op].join(", ") + ".", true);
      return;
    }
    if (unchanged(fields, v)) {
      closeConflict(op);
      setStatus("Nessuna modifica da salvare.", false);
      return;
    }
    v.op = op;
    v.base = saved[op + "Version"];
    setStatus("Salvataggio…", false);
    var to = patient;
    var card = await record(v);
    if (!card || patient !== to) return;
    if (card.conflict) {
      cardWho(card);
      openConflict(op, fields, card);
      return;
    }
    fill(op, fields, card);
    cardWho(card);
    setStatus(done + " (" + identity(patient) + ")", false);
    follow();
  }

  $("a-none").addEventListener("click", function () {
    if (ended || saving) return;
    if ($("a-allergies").value.trim()) setStatus("C'è già qualcosa scritto nelle allergie: cancellalo prima, se non è più vero.", true);
    else {
      $("a-allergies").value = NO_ALLERGIES;
      setStatus("Ora salva l'anamnesi.", false);
    }
  });
  $("contacts-send").addEventListener("click", function () {
    if (!$("c-last").value.trim() || !$("c-first").value.trim()) {
      setStatus("Cognome e nome non possono restare vuoti.", true);
      return;
    }
    saveForm("contacts", CONTACTS, "Dati salvati");
  });
  $("anamnesis-send").addEventListener("click", function () {
    saveForm("anamnesis", ANAMNESIS, "Anamnesi salvata");
  });

  // ───── appuntamento ─────

  var AGENDA_FIELDS = ["ag-day", "ag-time", "ag-reason"];
  /** Orari occupati del giorno scelto, `[inizio, fine]` in minuti; `null` se non si sanno. */
  var taken = null;
  $("ag-day").min = today();

  function clock(min) {
    var pad = function (n) {
      return (n < 10 ? "0" : "") + n;
    };
    return pad(Math.floor(min / 60)) + ":" + pad(min % 60);
  }

  /** Minuti dalla mezzanotte dell'ora scritta; `null` se manca. */
  function startMin() {
    var m = /^(\d\d):(\d\d)/.exec($("ag-time").value);
    return m ? Number(m[1]) * 60 + Number(m[2]) : null;
  }

  function showTaken() {
    var line = $("ag-busy");
    line.hidden = !taken;
    if (taken) {
      line.textContent = taken.length
        ? "Già occupato: " +
          taken
            .map(function (t) {
              return clock(t[0]) + "–" + clock(t[1]);
            })
            .join(", ") +
          "."
        : "Nessun appuntamento in questo giorno.";
    }
    var start = startMin();
    var end = start + Number($("ag-duration").value);
    $("ag-clash").hidden =
      !taken ||
      start === null ||
      !taken.some(function (t) {
        return t[0] < end && start < t[1];
      });
  }

  async function loadDay() {
    var day = $("ag-day").value;
    taken = null;
    showTaken();
    // se una lettura è già in corso, alla fine si accorge che il giorno è cambiato
    if (!day || day < today() || saving) return;
    var to = patient;
    var answer = await record({ op: "day", day: day });
    if (patient !== to) return;
    if ($("ag-day").value !== day) return loadDay();
    taken = answer ? answer.busy : null;
    showTaken();
  }

  function clearAgenda() {
    AGENDA_FIELDS.forEach(function (id) {
      $(id).value = "";
    });
    $("ag-duration").value = "30";
    taken = null;
    showTaken();
  }

  $("ag-day").addEventListener("change", loadDay);
  $("ag-time").addEventListener("input", showTaken);
  $("ag-duration").addEventListener("change", showTaken);

  $("ag-send").addEventListener("click", async function () {
    var day = $("ag-day").value;
    var start = startMin();
    if (!day || start === null) {
      setStatus("Scegli il giorno e l'ora.", true);
      return;
    }
    if (day < today()) {
      setStatus("Questo giorno è già passato.", true);
      return;
    }
    setStatus("Salvataggio…", false);
    var to = patient;
    var card = await record({
      op: "appointment",
      day: day,
      startMin: start,
      durationMin: Number($("ag-duration").value),
      reason: $("ag-reason").value.trim(),
    });
    if (!card || patient !== to) return;
    clearAgenda();
    var when = day.split("-").reverse().join("/") + ", ore " + clock(start);
    setStatus("Appuntamento fissato: " + when + ".", false);
    var row = addRow("Appuntamento");
    row.className = "ok";
    row.textContent = "Appuntamento " + when + " (" + identity(to) + "): fissato.";
    follow();
  });

  /** L'agenda si può disattivare dalle Impostazioni del computer, anche a telefono collegato. */
  function setAgenda(on) {
    $("tab-agenda").hidden = !on;
    if (on) return;
    if (!$("agenda").hidden) showTab("files");
    clearAgenda();
  }

  // ───── scheda aperta sul computer ─────

  function filled(ids) {
    return ids.some(function (id) {
      return $(id).value.trim() !== "";
    });
  }

  /** Qualcosa di scritto o scelto e non ancora inviato per la scheda mostrata. */
  function unsent() {
    return (
      pending !== null ||
      filled(["note-reason", "note-body", "note-next"].concat(AGENDA_FIELDS)) ||
      (cardLoaded && cardEdited())
    );
  }

  /** Chi sta per scrivere (cursore in un campo) o ha la fotocamera aperta non cambia scheda. */
  function occupied() {
    var el = document.activeElement;
    return picking || saving || unsent() || (!!el && /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName) && el.type !== "file");
  }

  function show(next) {
    var changed = patient !== null && next !== null && patient.id !== next.id;
    if (pending) closeAsk();
    ["note-reason", "note-body", "note-next"].concat(
      CONTACTS.concat(ANAMNESIS).map(function (f) {
        return f[0];
      }),
    ).forEach(function (id) {
      $(id).value = "";
    });
    $("note-date").value = today();
    uncertain = {}; // le righe "esito sconosciuto" restano nell'elenco
    clearAgenda();
    closeConflict("contacts");
    closeConflict("anamnesis");
    saved = null;
    cardLoaded = false;
    $("card-forms").hidden = true;
    $("card-wait").hidden = false;
    patient = next && { id: next.id, name: next.name, birthDate: next.birthDate, allergies: next.allergies };
    $("other").hidden = true;
    $("work").hidden = covered || !patient;
    $("waiting").hidden = !!patient;
    if (!patient) {
      $("waiting-title").textContent = "Telefono collegato";
      $("waiting-text").textContent = "Apri la scheda di un paziente sul computer: comparirà qui da sola.";
      if (statusLine.textContent.indexOf("Ora sei") === 0) setStatus("", false);
      return;
    }
    var who = $("who");
    showWho();
    who.classList.remove("changed");
    if (changed) {
      void who.offsetWidth; // fa ripartire l'animazione
      who.classList.add("changed");
      setStatus("Ora sei sulla scheda di " + identity(patient) + ".", false);
    }
    if (!$("card").hidden) loadCard();
  }

  /** Allinea la pagina alla scheda aperta sul computer, se qui non c'è niente in sospeso. */
  function follow() {
    if (ended || !synced) return;
    if (patient && remote && patient.id === remote.id) {
      updateWho(remote);
      $("other").hidden = true;
      return;
    }
    if (!patient || !occupied()) {
      show(remote);
      return;
    }
    $("other-text").textContent = remote
      ? "Sul computer ora è aperta la scheda di " + identity(remote) + ". Quello che invii da qui va ancora a " + identity(patient) + "."
      : "Sul computer la scheda di " + identity(patient) + " è stata chiusa. Puoi comunque finire e inviare.";
    $("other-go").hidden = !remote;
    if (remote) $("other-go").textContent = "Passa a " + identity(remote);
    $("other").hidden = false;
  }

  $("other-go").addEventListener("click", function () {
    if (!remote || saving) return;
    if (
      unsent() &&
      !window.confirm("Quello che non hai inviato per " + identity(patient) + " andrà perso. Passare a " + identity(remote) + "?")
    )
      return;
    show(remote);
  });
  document.addEventListener("focusout", function () {
    setTimeout(follow, 0);
  });

  /** Vero dopo la prima risposta del computer. */
  var synced = false;
  var asking = false;
  var paired = false;

  /** A ogni apertura della pagina: la prima volta abbina, poi conferma che è lo stesso telefono. */
  /** Oltre questo tempo il controllo si rifà: dopo una sospensione può restare appeso per minuti. */
  var ASK_TIMEOUT = 10000;

  async function pair(signal) {
    var plain = new Uint8Array(32);
    plain.set(fromHex(link.t || "", 16) || new Uint8Array(16), 0);
    plain.set(fromHex(link.a, 16), 16);
    var res = await post("/abbina", seal(plain), signal);
    if (ended) return;
    if (res.ok) paired = true;
    else disable(await res.text());
  }

  async function askPatient() {
    if (asking || ended || document.hidden) return;
    asking = true;
    var mine = epoch;
    var stop = new AbortController();
    var timer = setInterval(function () {
      if (!busy && !saving) stop.abort(); // durante un invio lungo il computer risponde dopo
    }, ASK_TIMEOUT);
    try {
      if (!paired) await pair(stop.signal);
      if (!paired || mine !== epoch) return;
      var res = await post("/paziente", seal(new Uint8Array(0)), stop.signal);
      if (!res.ok) {
        var message = await res.text();
        if (res.status === 403 || res.status === 423) disable(message, true, res.status === 423);
        return;
      }
      var answer = openReply(new Uint8Array(await res.arrayBuffer()));
      // chiesto prima che lo schermo si spegnesse: intanto l'archivio può essere stato bloccato
      if (!answer || ended || mine !== epoch) return;
      lastContact = Date.now();
      setOffline(false);
      cover(false);
      waitForEnd();
      setAgenda(answer.agenda);
      remote = answer.patient;
      synced = true;
      follow();
    } catch (e) {
      if (mine === epoch) setOffline(true);
    } finally {
      clearInterval(timer);
      if (mine === epoch) asking = false;
    }
  }

  /** La richiesta aperta, `{ epoch, stop }`. */
  var waiter = null;
  /** Richiesta che il computer lascia aperta e chiude quando finisce il collegamento: i dati
   * spariscono da qui appena l'archivio si blocca, non al prossimo controllo. A schermo spento il
   * telefono può averla interrotta senza dirlo: quando la pagina ricompare si rifà. */
  async function waitForEnd() {
    if (ended || (waiter && waiter.epoch === epoch)) return;
    if (waiter) waiter.stop.abort();
    var mine = (waiter = { epoch: epoch, stop: new AbortController() });
    try {
      var res = await post("/attesa", seal(new Uint8Array(0)), mine.stop.signal);
      var message = await res.text();
      if (res.status === 403 || res.status === 423) disable(message, true, res.status === 423);
    } catch (e) {
      // rete caduta: la rifà `askPatient` appena il computer risponde
    } finally {
      if (waiter === mine) waiter = null;
    }
  }

  setInterval(function () {
    if (!covered && Date.now() - lastContact > COVER_AFTER) cover(true);
    askPatient();
  }, FOLLOW_EVERY);

  /** Si copre già quando la pagina si nasconde, così al ritorno non si vede nemmeno per un attimo
   * la scheda di prima: ricompare solo con una risposta chiesta da adesso in poi. */
  function recheck() {
    if (ended) return;
    epoch++;
    asking = false;
    cover(true);
    askPatient(); // non fa nulla finché la pagina è nascosta
  }
  document.addEventListener("visibilitychange", recheck);
  window.addEventListener("pageshow", function (e) {
    if (e.persisted) recheck(); // pagina ripresa com'era, senza ricaricarla
  });
  askPatient();

  // ───── fine ─────

  async function finish(lock) {
    if (busy || queue.length > 0 || saving) {
      setStatus("Aspetta che finiscano gli invii, poi disconnetti.", true);
      return;
    }
    if (unsent() && !window.confirm("Quello che non hai inviato" + (covered ? "" : " per " + identity(patient)) + " andrà perso. Disconnettere?")) return;
    if (lock && !window.confirm("Bloccare l'archivio sul computer? Quello che sul computer non è ancora salvato andrà perso, e per riaprirlo servirà la password.")) return;
    if (document.querySelector("#log .retry") && !window.confirm("Ci sono file non inviati o con esito sconosciuto: dopo non si potrà più riprovare. Disconnettere?"))
      return;
    var res;
    try {
      res = await post("/fine", seal(new Uint8Array([lock ? 1 : 0])));
    } catch (e) {
      setOffline(true);
      setStatus("Non disconnesso: il computer non risponde. Puoi disconnettere dal computer.", true);
      return;
    }
    if (!res.ok) {
      var message = await res.text();
      if (res.status === 403) disable(message, true, false);
      else setStatus(message, true);
      return;
    }
    disable(
      lock ? "Disconnesso e archivio bloccato sul computer. Puoi chiudere questa pagina." : "Disconnesso. Puoi chiudere questa pagina.",
      false,
      lock,
    );
  }

  $("finish").addEventListener("click", function () {
    finish(false);
  });
  $("finish-lock").addEventListener("click", function () {
    finish(true);
  });
})();
