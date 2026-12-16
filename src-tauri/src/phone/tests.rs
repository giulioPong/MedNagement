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
fn esadecimale_e_frammento() {
    assert_eq!(hex(&[0, 15, 255]), "000fff");
    assert_eq!(&unhex::<3>("000fff").unwrap()[..], &[0, 15, 255]);
    assert!(unhex::<3>("000ff").is_none());
    assert!(unhex::<3>("000ffg").is_none());
    assert!(unhex::<2>("é0ff").is_none());
    assert_eq!(percent_encode("R. M."), "R.%20M.");
    assert_eq!(percent_encode("À. #&"), "%C3%80.%20%23%26");
}

// ───── server vero su 127.0.0.1 ─────

/// Un file salvato: tipo e contenuto.
type Saved = (Kind, Vec<u8>);

struct Test {
    bridge: PhoneBridge,
    link: Link,
    saved: Arc<Mutex<Vec<Saved>>>,
    alive: Arc<AtomicBool>,
    fail_save: Arc<Mutex<Option<SaveError>>>,
    changes: Arc<Mutex<Vec<Snapshot>>>,
}

fn start(limits: Limits) -> Test {
    let bridge = PhoneBridge::default();
    let saved = Arc::new(Mutex::new(Vec::new()));
    let alive = Arc::new(AtomicBool::new(true));
    let fail_save = Arc::new(Mutex::new(None));
    let changes = Arc::new(Mutex::new(Vec::new()));
    let (s, a, f, c) = (saved.clone(), alive.clone(), fail_save.clone(), changes.clone());
    let hooks = Hooks {
        save: Box::new(move |kind, file| match guard(&f).take() {
            Some(e) => Err(e),
            None => {
                guard(&s).push((kind, file.to_vec()));
                Ok(())
            }
        }),
        alive: Box::new(move || a.load(Ordering::SeqCst)),
        on_change: Box::new(move |snap| guard(&c).push(snap)),
    };
    let link = bridge.start("paziente-1", Ipv4Addr::LOCALHOST, "R. M.", limits, hooks).unwrap();
    Test { bridge, link, saved, alive, fail_save, changes }
}

fn quick() -> Limits {
    Limits { pairing: Duration::from_secs(30), idle: Duration::from_secs(30) }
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
        let c = cookie.map(|c| format!("Cookie: s={c}\r\n")).unwrap_or_default();
        let mut req =
            format!("POST /file HTTP/1.1\r\nHost: {}\r\n{c}Content-Length: {}\r\n\r\n", self.link.address, body.len()).into_bytes();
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
            if let Some((_, Snapshot { ended: Some(e), .. })) = self.bridge.snapshot() {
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

/// Contenuto da cifrare: tipo (`Kind`) e file.
fn item(kind: Kind, file: &[u8]) -> Vec<u8> {
    [&[kind as u8][..], file].concat()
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
    assert!(after.starts_with("k=") && after.ends_with("&n=R.%20M."));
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
    assert_eq!(t.bridge.snapshot().unwrap(), ("paziente-1".to_string(), Snapshot { session: 1, paired: true, received: 0, ended: None }));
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
    assert_eq!(*guard(&t.saved), vec![(Kind::Photo, JPEG.to_vec())]);

    // la stessa foto cifrata ripetuta da chi ascolta la rete
    assert_eq!(t.post(Some(&cookie), &body).status, 409);
    // senza la chiave non si decifra
    assert_eq!(t.post(Some(&cookie), &seal(&[9; 32], [8; 24], &item(Kind::Photo, JPEG))).status, 400);
    // senza cookie non si legge nemmeno il corpo
    assert_eq!(t.post(None, &seal(&t.key(), [10; 24], &item(Kind::Photo, JPEG))).status, 403);
    // decifrato, ma il contenuto non è quello dichiarato, o il tipo non esiste
    assert_eq!(t.post(Some(&cookie), &seal(&t.key(), [11; 24], &item(Kind::Photo, PDF))).status, 415);
    assert_eq!(t.post(Some(&cookie), &seal(&t.key(), [12; 24], &item(Kind::Pdf, JPEG))).status, 415);
    assert_eq!(t.post(Some(&cookie), &seal(&t.key(), [13; 24], &[9, 0xFF, 0xD8, 0xFF])).status, 400);
    assert_eq!(t.post(Some(&cookie), &seal(&t.key(), [14; 24], &[])).status, 400);
    // un documento fotografato e un PDF
    let r = t.post(Some(&cookie), &seal(&t.key(), [15; 24], &item(Kind::Paper, JPEG)));
    assert_eq!((r.status, r.text().as_str()), (200, "{\"received\":2,\"category\":\"Documenti cartacei\"}"));
    let r = t.post(Some(&cookie), &seal(&t.key(), [16; 24], &item(Kind::Pdf, PDF)));
    assert_eq!((r.status, r.text().as_str()), (200, "{\"received\":3,\"category\":\"Documenti cartacei\"}"));
    let kinds: Vec<Kind> = guard(&t.saved).iter().map(|(k, _)| *k).collect();
    assert_eq!(kinds, vec![Kind::Photo, Kind::Paper, Kind::Pdf]);
    assert_eq!(guard(&t.saved)[2].1, PDF);
    assert_eq!(t.bridge.snapshot().unwrap().1.received, 3);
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
    let t = start(Limits { pairing: Duration::from_millis(200), idle: Duration::from_secs(30) });
    assert_eq!(t.wait_end(), End::PairingExpired);
}

#[test]
fn senza_foto_dopo_l_abbinamento_si_chiude() {
    let t = start(Limits { pairing: Duration::from_secs(30), idle: Duration::from_millis(300) });
    t.pair();
    assert_eq!(t.wait_end(), End::Idle);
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
fn nuovo_collegamento_chiude_il_precedente() {
    let t = start(quick());
    let old = t.link.address.clone();
    let hooks = Hooks { save: Box::new(|_, _| Ok(())), alive: Box::new(|| true), on_change: Box::new(|_| {}) };
    let link = t.bridge.start("paziente-2", Ipv4Addr::LOCALHOST, "B. A.", quick(), hooks).unwrap();
    assert_ne!(link.address, old);
    assert_eq!(t.bridge.snapshot().unwrap().0, "paziente-2");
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
