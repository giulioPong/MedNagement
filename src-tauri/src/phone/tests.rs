use super::*;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};

/// Lo stesso calcolo fatto con tweetnacl 1.0.3 (`nacl.secretbox`), copiato anche in
/// `src/phone.test.ts`: chiave 0..31, nonce 100..123, un piccolo "JPEG".
const VEC_KEY: [u8; 32] = {
    let mut k = [0u8; 32];
    let mut i = 0;
    while i < 32 {
        k[i] = i as u8;
        i += 1;
    }
    k
};
const VEC_NONCE: [u8; 24] = {
    let mut n = [0u8; 24];
    let mut i = 0;
    while i < 24 {
        n[i] = 100 + i as u8;
        i += 1;
    }
    n
};
const VEC_PLAIN: [u8; 14] = [0xff, 0xd8, 0xff, 0xe0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
const VEC_BOX: &str = "6af564e115bf3f4dc426feec27b23953fd6166293bb4cdedb5fb249c3e8e";

#[test]
fn stessa_cifratura_di_tweetnacl() {
    let cipher = XSalsa20Poly1305::new(Key::from_slice(&VEC_KEY));
    let sealed = cipher.encrypt(Nonce::from_slice(&VEC_NONCE), &VEC_PLAIN[..]).unwrap();
    assert_eq!(hex(&sealed), VEC_BOX);
    let boxed = unhex::<30>(VEC_BOX).unwrap();
    assert_eq!(cipher.decrypt(Nonce::from_slice(&VEC_NONCE), &boxed[..]).unwrap(), VEC_PLAIN);
}

#[test]
fn esadecimale() {
    assert_eq!(hex(&[0, 15, 255]), "000fff");
    assert_eq!(&unhex::<3>("000fff").unwrap()[..], &[0, 15, 255]);
    assert!(unhex::<3>("000ff").is_none());
    assert!(unhex::<3>("000ffg").is_none());
    assert!(unhex::<2>("é0ff").is_none());
}

// ───── server vero su 127.0.0.1 ─────

/// Scheda aperta sul PC nei test.
const PAT: &str = "paziente-1";

fn target(id: &str, name: &str) -> Option<Target> {
    Some(Target { id: id.into(), name: name.into() })
}

/// Un file salvato: tipo, nome e contenuto.
type Saved = (Kind, String, Vec<u8>);

struct Test {
    bridge: PhoneBridge,
    link: Link,
    saved: Arc<Mutex<Vec<Saved>>>,
    alive: Arc<AtomicBool>,
    fail_save: Arc<Mutex<Option<SaveError>>>,
    changes: Arc<Mutex<Vec<Snapshot>>>,
    /// Il telefono ha chiesto di bloccare l'archivio.
    locked: Arc<AtomicBool>,
    /// Richieste per la scheda arrivate (JSON decifrato).
    records: Arc<Mutex<Vec<String>>>,
}

/// Categoria finta, come la sceglierebbe l'archivio.
fn category(kind: Kind) -> &'static str {
    match kind {
        Kind::Photo => "Foto",
        Kind::Paper => "Documenti cartacei",
        Kind::File => "Altro",
    }
}

fn start(limits: Limits) -> Test {
    let bridge = PhoneBridge::default();
    let saved = Arc::new(Mutex::new(Vec::new()));
    let alive = Arc::new(AtomicBool::new(true));
    let fail_save = Arc::new(Mutex::new(None));
    let changes = Arc::new(Mutex::new(Vec::new()));
    let locked = Arc::new(AtomicBool::new(false));
    let records = Arc::new(Mutex::new(Vec::new()));
    let (s, a, f, c, l) = (saved.clone(), alive.clone(), fail_save.clone(), changes.clone(), locked.clone());
    let (r, rf) = (records.clone(), fail_save.clone());
    let hooks = Hooks {
        // finta scheda: "leggi" non cambia nulla, il resto sì; risponde con la richiesta
        record: Box::new(move |json| {
            if let Some(e) = guard(&rf).take() {
                return Err(e);
            }
            let text = String::from_utf8(json.to_vec()).unwrap();
            let changed = (!text.contains("\"read\"")).then(|| PAT.to_string());
            guard(&r).push(text.clone());
            Ok(RecordReply { json: Zeroizing::new(format!("{{\"echo\":{text}}}").into_bytes()), changed })
        }),
        save: Box::new(move |item| match guard(&f).take() {
            Some(e) => Err(e),
            None => {
                assert_eq!(item.patient, PAT);
                guard(&s).push((item.kind, item.name.to_string(), item.file.to_vec()));
                Ok(category(item.kind))
            }
        }),
        lock: Box::new(move || l.store(true, Ordering::SeqCst)),
        alive: Box::new(move || a.load(Ordering::SeqCst)),
        on_change: Box::new(move |snap| guard(&c).push(snap)),
    };
    let link = {
        bridge.set_target(target(PAT, "Rossi Mario"));
        bridge.start(Ipv4Addr::LOCALHOST, limits, hooks)
    }.unwrap();
    Test { bridge, link, saved, alive, fail_save, changes, locked, records }
}

fn quick() -> Limits {
    Limits { pairing: Duration::from_secs(30), online: Duration::from_secs(30) }
}

impl Test {
    fn token(&self) -> String {
        self.link.url.split("?t=").nth(1).unwrap().split('#').next().unwrap().to_string()
    }
    fn key(&self) -> [u8; 32] {
        let k = self.link.url.split("#k=").nth(1).unwrap().split('&').next().unwrap();
        *unhex::<32>(k).unwrap()
    }
    fn get(&self, target: &str, cookie: Option<&str>) -> Resp {
        let c = cookie.map(|c| format!("Cookie: s={c}\r\n")).unwrap_or_default();
        send(&self.link.address, format!("GET {target} HTTP/1.1\r\nHost: {}\r\n{c}\r\n", self.link.address).as_bytes())
    }
    fn post(&self, cookie: Option<&str>, body: &[u8]) -> Resp {
        self.post_to("/file", cookie, body)
    }
    fn post_to(&self, path: &str, cookie: Option<&str>, body: &[u8]) -> Resp {
        let c = cookie.map(|c| format!("Cookie: s={c}\r\n")).unwrap_or_default();
        let mut req = format!("POST {path} HTTP/1.1\r\nHost: {}\r\n{c}Content-Length: {}\r\n\r\n", self.link.address, body.len())
            .into_bytes();
        req.extend_from_slice(body);
        send(&self.link.address, &req)
    }
    /// Abbina e restituisce il cookie.
    fn pair(&self) -> String {
        let r = self.get(&format!("/?t={}", self.token()), None);
        assert_eq!(r.status, 200, "{}", r.text());
        let set = r.header("set-cookie").expect("cookie di sessione");
        assert!(set.contains("HttpOnly") && set.contains("SameSite=Strict"), "{set}");
        set.split(';').next().unwrap().strip_prefix("s=").unwrap().to_string()
    }
    fn wait_end(&self) -> End {
        for _ in 0..100 {
            if let Some(Snapshot { ended: Some(e), .. }) = self.bridge.snapshot() {
                return e;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("il server non si è fermato");
    }
}

fn seal(key: &[u8; 32], nonce: [u8; 24], plain: &[u8]) -> Vec<u8> {
    let sealed = XSalsa20Poly1305::new(Key::from_slice(key)).encrypt(Nonce::from_slice(&nonce), plain).unwrap();
    [&nonce[..], &sealed].concat()
}

const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F', 0, 1, 2, 3];
const PDF: &[u8] = b"%PDF-1.7\n1 0 obj\n";

/// Contenuto da cifrare: tipo (`Kind`), file e nessun nome.
fn item(kind: Kind, file: &[u8]) -> Vec<u8> {
    named(kind, "", file)
}

/// Contenuto da cifrare: tipo, scheda, nome e file.
fn named(kind: Kind, name: &str, file: &[u8]) -> Vec<u8> {
    [&[kind as u8, PAT.len() as u8][..], PAT.as_bytes(), &[name.len() as u8], name.as_bytes(), file].concat()
}

struct Resp {
    status: u16,
    head: String,
    body: Vec<u8>,
}

impl Resp {
    fn header(&self, name: &str) -> Option<String> {
        self.head.lines().find_map(|l| {
            let (n, v) = l.split_once(':')?;
            n.eq_ignore_ascii_case(name).then(|| v.trim().to_string())
        })
    }
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

fn send(addr: &str, req: &[u8]) -> Resp {
    let mut s = TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    s.write_all(req).unwrap();
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out); // il server chiude dopo la risposta
    let end = out.windows(4).position(|w| w == b"\r\n\r\n").expect("risposta HTTP");
    let head = String::from_utf8(out[..end].to_vec()).unwrap();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    Resp { status, head, body: out[end + 4..].to_vec() }
}

#[test]
fn qr_con_token_e_chiave_solo_dopo_il_cancelletto() {
    let t = start(quick());
    let (before, after) = t.link.url.split_once('#').unwrap();
    assert!(before.starts_with(&format!("http://{}/?t=", t.link.address)));
    assert!(after.starts_with("k=") && after.len() == 66, "solo la chiave, non il nome del paziente: {after}");
    assert_eq!(t.token().len(), 32);
    assert_eq!(t.link.qr_modules.len(), t.link.qr_size * t.link.qr_size);
    t.bridge.stop(End::Disconnected);
    assert_eq!(t.wait_end(), End::Disconnected);
}

#[test]
fn abbinamento_una_volta_poi_foto_cifrate() {
    let t = start(quick());
    // senza token: rifiutato, ma non conta come tentativo
    assert_eq!(t.get("/", None).status, 403);
    // script pubblici, la pagina no
    assert_eq!(t.get("/app.js", None).status, 200);
    assert_eq!(t.get("/nacl.js", None).status, 200);

    let cookie = t.pair();
    assert_eq!(t.bridge.snapshot().unwrap(), Snapshot { session: 1, paired: true, online: true, ..Snapshot::default() });
    // il token del QR è consumato: chi l'ha fotografato non entra
    assert_eq!(t.get(&format!("/?t={}", t.token()), None).status, 403);
    // il telefono abbinato ricarica la pagina con il cookie
    let page = t.get("/", Some(&cookie));
    assert_eq!(page.status, 200);
    assert!(page.header("content-security-policy").unwrap().contains("default-src 'none'"));
    assert_eq!(page.header("cache-control").as_deref(), Some("no-store"));

    let body = seal(&t.key(), [7; 24], &item(Kind::Photo, JPEG));
    let r = t.post(Some(&cookie), &body);
    assert_eq!((r.status, r.text().as_str()), (200, "{\"received\":1,\"category\":\"Foto\"}"));
    assert_eq!(*guard(&t.saved), vec![(Kind::Photo, String::new(), JPEG.to_vec())]);

    // la stessa foto cifrata ripetuta da chi ascolta la rete
    assert_eq!(t.post(Some(&cookie), &body).status, 409);
    // senza la chiave non si decifra
    assert_eq!(t.post(Some(&cookie), &seal(&[9; 32], [8; 24], &item(Kind::Photo, JPEG))).status, 400);
    // senza cookie non si legge nemmeno il corpo
    assert_eq!(t.post(None, &seal(&t.key(), [10; 24], &item(Kind::Photo, JPEG))).status, 403);
    // decifrato, ma una foto che non è JPEG, un tipo che non esiste, un nome che sfora o non
    // è UTF-8
    assert_eq!(t.post(Some(&cookie), &seal(&t.key(), [11; 24], &item(Kind::Photo, PDF))).status, 415);
    assert_eq!(t.post(Some(&cookie), &seal(&t.key(), [12; 24], &item(Kind::Paper, PDF))).status, 415);
    assert_eq!(t.post(Some(&cookie), &seal(&t.key(), [13; 24], &[9, 0, 0, 0xFF, 0xD8, 0xFF])).status, 400);
    assert_eq!(t.post(Some(&cookie), &seal(&t.key(), [14; 24], &[])).status, 400);
    assert_eq!(t.post(Some(&cookie), &seal(&t.key(), [17; 24], &[3, 0, 10, b'a'])).status, 400);
    assert_eq!(t.post(Some(&cookie), &seal(&t.key(), [18; 24], &[3, 0, 2, 0xC3, 0x28, 1])).status, 400);
    // un documento fotografato con un nome e un file qualsiasi, così com'è
    let r = t.post(Some(&cookie), &seal(&t.key(), [15; 24], &named(Kind::Paper, "Impegnativa", JPEG)));
    assert_eq!((r.status, r.text().as_str()), (200, "{\"received\":2,\"category\":\"Documenti cartacei\"}"));
    let r = t.post(Some(&cookie), &seal(&t.key(), [16; 24], &named(Kind::File, "caffè.zip", b"PK\x03\x04 dati")));
    assert_eq!((r.status, r.text().as_str()), (200, "{\"received\":3,\"category\":\"Altro\"}"));
    let saved: Vec<(Kind, String)> = guard(&t.saved).iter().map(|(k, n, _)| (*k, n.clone())).collect();
    assert_eq!(
        saved,
        vec![(Kind::Photo, String::new()), (Kind::Paper, "Impegnativa".into()), (Kind::File, "caffè.zip".into())]
    );
    assert_eq!(guard(&t.saved)[2].2, b"PK\x03\x04 dati");
    let snap = t.bridge.snapshot().unwrap();
    assert_eq!((snap.received, snap.patient.as_deref()), (3, Some(PAT)));
    let changes = guard(&t.changes).clone();
    assert_eq!(changes.last().unwrap().received, 3);
    t.bridge.stop(End::Disconnected);
    assert_eq!(t.wait_end(), End::Disconnected);
}

#[test]
fn telefono_con_il_cookie_di_un_codice_precedente() {
    // i cookie valgono per l'indirizzo, non per la porta: il telefono rimanda il vecchio `s`
    let old = start(quick());
    let old_cookie = old.pair();
    old.bridge.stop(End::Disconnected);
    let t = start(quick());
    let r = t.get(&format!("/?t={}", t.token()), Some(&old_cookie));
    assert_eq!(r.status, 200, "{}", r.text());
    let cookie = r.header("set-cookie").unwrap().split(';').next().unwrap().strip_prefix("s=").unwrap().to_string();
    assert_ne!(cookie, old_cookie);
    assert_eq!(t.get("/", Some(&cookie)).status, 200);
    // il vecchio cookie da solo resta fuori, e il token non vale una seconda volta
    assert_eq!(t.get("/", Some(&old_cookie)).status, 403);
    assert_eq!(t.get(&format!("/?t={}", t.token()), Some(&old_cookie)).status, 403);
    assert_eq!(t.post(Some(&cookie), &seal(&t.key(), [1; 24], &item(Kind::Photo, JPEG))).status, 200);
}

#[test]
fn host_diverso_rifiutato() {
    let t = start(quick());
    let r = send(&t.link.address, format!("GET /?t={} HTTP/1.1\r\nHost: evil.example\r\n\r\n", t.token()).as_bytes());
    assert_eq!(r.status, 421);
    // il token non è stato consumato
    t.pair();
    t.bridge.stop(End::Disconnected);
}

#[test]
fn troppi_tentativi_spengono_il_server() {
    let t = start(quick());
    for _ in 0..MAX_FAILURES {
        assert_eq!(t.get("/?t=00000000000000000000000000000000", None).status, 403);
    }
    assert_eq!(t.wait_end(), End::TooManyFailures);
    assert!(TcpStream::connect(&t.link.address).is_err(), "porta ancora aperta");
}

#[test]
fn senza_abbinamento_scade() {
    let t = start(Limits { pairing: Duration::from_millis(200), online: Duration::from_secs(30) });
    assert_eq!(t.wait_end(), End::PairingExpired);
}

fn wait_online(t: &Test, online: bool) {
    for _ in 0..100 {
        if t.bridge.snapshot().unwrap().online == online {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("online != {online}");
}

#[test]
fn senza_notizie_va_in_pausa_ma_resta_collegato_e_il_telefono_rientra() {
    let t = start(Limits { pairing: Duration::from_secs(30), online: Duration::from_millis(300) });
    let r = t.get(&format!("/?t={}", t.token()), None);
    let set = r.header("set-cookie").unwrap();
    assert!(set.contains("Max-Age="), "resta dopo la chiusura del browser: {set}");
    let cookie = set.split(';').next().unwrap().strip_prefix("s=").unwrap().to_string();
    wait_online(&t, false);
    assert_eq!(t.bridge.snapshot().unwrap().ended, None);
    // browser riaperto, anche dall'indirizzo completo del QR: il cookie basta
    assert_eq!(t.get(&format!("/?t={}", t.token()), Some(&cookie)).status, 200);
    assert_eq!(t.post_to("/paziente", Some(&cookie), &seal(&t.key(), [1; 24], &[])).status, 200);
    wait_online(&t, true);
    assert!(guard(&t.changes).iter().any(|s| s.paired && !s.online && s.ended.is_none()), "il PC lo sa");
    t.bridge.stop(End::Disconnected);
    assert_eq!(t.wait_end(), End::Disconnected);
    assert!(!t.bridge.snapshot().unwrap().online);
}

#[test]
fn il_telefono_segue_la_scheda_aperta() {
    let t = start(quick());
    let cookie = t.pair();
    let key = t.key();
    let mut n = 0;
    let mut ask = || {
        n += 1;
        let r = t.post_to("/paziente", Some(&cookie), &seal(&key, [n; 24], &[]));
        assert_eq!(r.status, 200, "{}", r.text());
        assert!(!r.text().contains("Rossi"), "in chiaro sulla rete");
        open_reply(&key, &r.body)
    };
    assert_eq!(ask(), r#"{"patient":{"id":"paziente-1","name":"Rossi Mario"}}"#);
    t.bridge.set_target(target("paziente-2", "Bianchi Anna"));
    assert_eq!(ask(), r#"{"patient":{"id":"paziente-2","name":"Bianchi Anna"}}"#);
    t.bridge.rename_target(PAT, "Altro Nome"); // non è quella aperta
    t.bridge.rename_target("paziente-2", "Bianchi Anna Maria");
    assert_eq!(ask(), r#"{"patient":{"id":"paziente-2","name":"Bianchi Anna Maria"}}"#);
    t.bridge.set_target(None);
    assert_eq!(ask(), r#"{"patient":null}"#);
    // si può finire nelle schede aperte durante il collegamento, non in altre
    assert!(t.bridge.was_opened(PAT) && t.bridge.was_opened("paziente-2"));
    assert!(!t.bridge.was_opened("paziente-3"));
    // senza cookie o senza chiave non si sa quale scheda è aperta
    assert_eq!(t.post_to("/paziente", None, &seal(&key, [90; 24], &[])).status, 403);
    assert_eq!(t.post_to("/paziente", Some(&cookie), &seal(&[9; 32], [91; 24], &[])).status, 400);
    assert_eq!(t.bridge.snapshot().unwrap().received, 0);
    t.bridge.forget_targets();
    assert!(!t.bridge.was_opened(PAT));
    t.bridge.stop(End::Disconnected);
}

#[test]
fn archivio_bloccato_chiude_il_collegamento() {
    let t = start(quick());
    let cookie = t.pair();
    // bloccato durante il salvataggio: la foto non c'è e il server si ferma
    *guard(&t.fail_save) = Some(SaveError::Locked);
    assert_eq!(t.post(Some(&cookie), &seal(&t.key(), [1; 24], &item(Kind::Photo, JPEG))).status, 423);
    assert_eq!(t.wait_end(), End::Locked);

    let t = start(quick());
    t.alive.store(false, Ordering::SeqCst);
    assert_eq!(t.wait_end(), End::Locked);
}

#[test]
fn salvataggio_non_riuscito_si_puo_riprovare() {
    let t = start(quick());
    let cookie = t.pair();
    *guard(&t.fail_save) = Some(SaveError::Failed);
    assert_eq!(t.post(Some(&cookie), &seal(&t.key(), [1; 24], &item(Kind::Photo, JPEG))).status, 500);
    // nuova cifratura (nuovo nonce), come fa il telefono riprovando
    assert_eq!(t.post(Some(&cookie), &seal(&t.key(), [2; 24], &item(Kind::Photo, JPEG))).status, 200);
    t.bridge.stop(End::Disconnected);
}

#[test]
fn disconnetti_dal_telefono_con_o_senza_blocco() {
    let fine = |t: &Test, cookie: Option<&str>, body: &[u8]| {
        let c = cookie.map(|c| format!("Cookie: s={c}\r\n")).unwrap_or_default();
        let mut req =
            format!("POST /fine HTTP/1.1\r\nHost: {}\r\n{c}Content-Length: {}\r\n\r\n", t.link.address, body.len()).into_bytes();
        req.extend_from_slice(body);
        send(&t.link.address, &req).status
    };
    let t = start(quick());
    let cookie = t.pair();
    // senza cookie, senza chiave o con un comando sconosciuto non chiude nulla
    assert_eq!(fine(&t, None, &seal(&t.key(), [1; 24], &[1])), 403);
    assert_eq!(fine(&t, Some(&cookie), &seal(&[9; 32], [2; 24], &[1])), 400);
    assert_eq!(fine(&t, Some(&cookie), &seal(&t.key(), [3; 24], &[5])), 400);
    assert_eq!(fine(&t, Some(&cookie), &seal(&t.key(), [4; 24], &[1, 1])), 413);
    assert_eq!(t.bridge.snapshot().unwrap().ended, None);
    assert!(!t.locked.load(Ordering::SeqCst));
    assert_eq!(fine(&t, Some(&cookie), &seal(&t.key(), [5; 24], &[0])), 200);
    assert_eq!(t.wait_end(), End::PhoneDisconnected);
    assert!(!t.locked.load(Ordering::SeqCst), "solo disconnesso");

    let t = start(quick());
    let cookie = t.pair();
    assert_eq!(fine(&t, Some(&cookie), &seal(&t.key(), [1; 24], &[1])), 200);
    assert_eq!(t.wait_end(), End::PhoneLocked);
    assert!(t.locked.load(Ordering::SeqCst));
}

/// Apre una risposta cifrata del server: `nonce || secretbox(JSON)`.
fn open_reply(key: &[u8; 32], body: &[u8]) -> String {
    let (nonce, sealed) = body.split_at(NONCE_LEN);
    let plain = XSalsa20Poly1305::new(Key::from_slice(key)).decrypt(Nonce::from_slice(nonce), sealed).unwrap();
    String::from_utf8(plain).unwrap()
}

#[test]
fn scheda_dal_telefono_con_risposta_cifrata() {
    let t = start(quick());
    let cookie = t.pair();
    let key = t.key();
    let read = br#"{"op":"read"}"#;

    // lettura: risposta cifrata con la chiave del QR, nessuna modifica contata
    let r = t.post_to("/scheda", Some(&cookie), &seal(&key, [1; 24], read));
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.header("content-type").as_deref(), Some("application/octet-stream"));
    assert!(!r.text().contains("read"), "la risposta non viaggia in chiaro");
    assert_eq!(open_reply(&key, &r.body), r#"{"echo":{"op":"read"}}"#);
    assert_eq!(t.bridge.snapshot().unwrap().updates, 0);

    // una nota: contata, e il PC lo sa
    let note = br#"{"op":"note","body":"Controllo"}"#;
    let r = t.post_to("/scheda", Some(&cookie), &seal(&key, [2; 24], note));
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(t.bridge.snapshot().unwrap().updates, 1);
    assert!(guard(&t.changes).iter().any(|s| s.updates == 1));
    assert_eq!(guard(&t.records).len(), 2);

    // dato non accettato: il messaggio arriva al telefono, il collegamento resta
    *guard(&t.fail_save) = Some(SaveError::Invalid("Email non valida.".into()));
    let r = t.post_to("/scheda", Some(&cookie), &seal(&key, [3; 24], note));
    assert_eq!((r.status, r.text().as_str()), (422, "Email non valida."));

    // senza cookie, con un'altra chiave o ripetuta: rifiutata e nulla arriva alla scheda
    assert_eq!(t.post_to("/scheda", None, &seal(&key, [4; 24], read)).status, 403);
    assert_eq!(t.post_to("/scheda", Some(&cookie), &seal(&[9; 32], [5; 24], read)).status, 400);
    assert_eq!(t.post_to("/scheda", Some(&cookie), &seal(&key, [2; 24], note)).status, 409);
    assert_eq!(guard(&t.records).len(), 2);
    assert_eq!(t.bridge.snapshot().unwrap().updates, 1);

    // l'archivio si è bloccato mentre salvava: collegamento chiuso
    *guard(&t.fail_save) = Some(SaveError::Locked);
    assert_eq!(t.post_to("/scheda", Some(&cookie), &seal(&key, [6; 24], note)).status, 423);
    assert_eq!(t.wait_end(), End::Locked);
}

#[test]
fn nuovo_collegamento_chiude_il_precedente() {
    let t = start(quick());
    let old = t.link.address.clone();
    let hooks = Hooks {
        save: Box::new(|_| Ok("Foto")),
        record: Box::new(|_| Err(SaveError::Failed)),
        lock: Box::new(|| {}),
        alive: Box::new(|| true),
        on_change: Box::new(|_| {}),
    };
    let link = {
        t.bridge.set_target(target("paziente-2", "B. A."));
        t.bridge.start(Ipv4Addr::LOCALHOST, quick(), hooks).unwrap()
    };
    assert_ne!(link.address, old);
    // le schede aperte durante il collegamento di prima non valgono per il nuovo
    assert!(t.bridge.was_opened("paziente-2") && !t.bridge.was_opened(PAT));
    for _ in 0..100 {
        if TcpStream::connect(&old).is_err() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(TcpStream::connect(&old).is_err(), "il vecchio collegamento è ancora aperto");
    t.bridge.stop(End::Disconnected);
}

// ───── HTTP ─────

fn head(raw: &str) -> Result<http::Head, http::HttpError> {
    http::read_head(&mut raw.as_bytes(), Instant::now() + Duration::from_secs(5))
}

#[test]
fn http_rifiuta_richieste_ambigue() {
    use http::HttpError::*;
    assert_eq!(head("GET / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n").unwrap_err(), Malformed);
    assert_eq!(head("POST /file HTTP/1.1\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\n").unwrap_err(), Malformed);
    assert_eq!(head("GET http://altro/ HTTP/1.1\r\n\r\n").unwrap_err(), Malformed);
    assert_eq!(head("GET / HTTP/2\r\n\r\n").unwrap_err(), Malformed);
    assert_eq!(head("GET /  HTTP/1.1\r\n\r\n").unwrap_err(), Malformed);
    assert_eq!(head(&format!("GET / HTTP/1.1\r\nX: {}\r\n\r\n", "a".repeat(9000))).unwrap_err(), HeadTooLarge);
    assert_eq!(head("GET / HTTP/1.1\r\nHost: x\r\n").unwrap_err(), Io); // interrotta

    let h = head("GET /?t=ab&x=1 HTTP/1.1\r\nHOST: x:1\r\nCookie: a=1; s=ff\r\n\r\n").unwrap();
    assert_eq!((h.path.as_str(), h.query_param("t"), h.query_param("x")), ("/", Some("ab"), Some("1")));
    assert_eq!((h.header("host"), h.cookie("s"), h.cookie("a")), (Some("x:1"), Some("ff"), Some("1")));

    let mut raw = &b"POST /file HTTP/1.1\r\nContent-Length: 5\r\n\r\nabcde"[..];
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut h = http::read_head(&mut raw, deadline).unwrap();
    assert_eq!(http::read_body(&mut raw, &mut h, 10, deadline).unwrap(), b"abcde");
    let mut raw = &b"POST /file HTTP/1.1\r\nContent-Length: 50\r\n\r\nabcde"[..];
    let mut h = http::read_head(&mut raw, deadline).unwrap();
    assert_eq!(http::read_body(&mut raw, &mut h, 10, deadline).unwrap_err(), BodyTooLarge);
}
