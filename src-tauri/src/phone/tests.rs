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
    Some(Target { id: id.into(), name: name.into(), birth_date: "1958-03-14".into(), allergies: String::new() })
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
        shown: Box::new(|_| true),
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
    Limits { pairing: Duration::from_secs(30), online: Duration::from_secs(30), stalled: MAX_STALLED }
}

impl Test {
    fn token(&self) -> String {
        self.link.url.split("#t=").nth(1).unwrap().split('&').next().unwrap().to_string()
    }
    fn key(&self) -> [u8; 32] {
        let k = self.link.url.split("&k=").nth(1).unwrap();
        *unhex::<32>(k).unwrap()
    }
    fn get(&self, target: &str) -> Resp {
        send(&self.link.address, format!("GET {target} HTTP/1.1\r\nHost: {}\r\n\r\n", self.link.address).as_bytes())
    }
    fn post(&self, access: Option<&str>, body: &[u8]) -> Resp {
        self.post_to("/file", access, body)
    }
    fn post_to(&self, path: &str, access: Option<&str>, body: &[u8]) -> Resp {
        let c = access.map(|c| format!("X-Accesso: {c}\r\n")).unwrap_or_default();
        let mut req = format!("POST {path} HTTP/1.1\r\nHost: {}\r\n{c}Content-Length: {}\r\n\r\n", self.link.address, body.len())
            .into_bytes();
        req.extend_from_slice(body);
        send(&self.link.address, &req)
    }
    /// Richiesta di abbinamento come quella della pagina, con un nonce sempre nuovo.
    fn try_pair(&self, token: &str, access: &[u8; 16]) -> Resp {
        let plain = [&unhex::<16>(token).unwrap()[..], access].concat();
        let mut nonce = [0u8; 24];
        OsRng.fill_bytes(&mut nonce);
        self.post_to("/abbina", None, &seal(&self.key(), nonce, &plain))
    }
    /// Abbina e restituisce il codice di accesso.
    fn pair(&self) -> String {
        let r = self.try_pair(&self.token(), &[5; 16]);
        assert_eq!(r.status, 200, "{}", r.text());
        hex(&[5; 16])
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

/// Contenuto da cifrare: numero dell'invio (sempre nuovo), tipo, scheda, nome e file.
fn named(kind: Kind, name: &str, file: &[u8]) -> Vec<u8> {
    let mut id = [0u8; 16];
    OsRng.fill_bytes(&mut id);
    [&id[..], &[kind as u8, PAT.len() as u8], PAT.as_bytes(), &[name.len() as u8], name.as_bytes(), file].concat()
}

fn numbered(rest: &[u8]) -> Vec<u8> {
    [&[7; 16][..], rest].concat()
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
    assert_eq!(t.link.url, format!("http://{}/#t={}&k={}", t.link.address, t.token(), hex(&t.key())), "niente nome del paziente");
    assert_eq!(t.token().len(), 32);
    assert_eq!(t.link.qr_modules.len(), t.link.qr_size * t.link.qr_size);
    t.bridge.stop(End::Disconnected);
    assert_eq!(t.wait_end(), End::Disconnected);
}

#[test]
fn abbinamento_una_volta_poi_foto_cifrate() {
    let t = start(quick());
    // pagina e script sono uguali per tutti, e aprirli non consuma il codice
    for target in ["/", "/app.js", "/nacl.js", "/?x=1"] {
        assert_eq!(t.get(target).status, 200);
    }
    let page = t.get("/");
    assert!(page.header("content-security-policy").unwrap().contains("default-src 'none'"));
    assert_eq!(page.header("cache-control").as_deref(), Some("no-store"));
    assert!(page.header("set-access").is_none() && !page.text().contains("Rossi"));

    let access = t.pair();
    assert_eq!(t.bridge.snapshot().unwrap(), Snapshot { session: 1, paired: true, online: true, ..Snapshot::default() });
    // il token del QR è consumato: chi l'ha fotografato non entra
    assert_eq!(t.try_pair(&t.token(), &[6; 16]).status, 403);

    let body = seal(&t.key(), [7; 24], &item(Kind::Photo, JPEG));
    let r = t.post(Some(&access), &body);
    assert_eq!((r.status, r.text().as_str()), (200, "{\"received\":1,\"category\":\"Foto\"}"));
    assert_eq!(*guard(&t.saved), vec![(Kind::Photo, String::new(), JPEG.to_vec())]);

    // la stessa foto cifrata ripetuta da chi ascolta la rete
    assert_eq!(t.post(Some(&access), &body).status, 409);
    // senza la chiave non si decifra
    assert_eq!(t.post(Some(&access), &seal(&[9; 32], [8; 24], &item(Kind::Photo, JPEG))).status, 400);
    // senza access non si legge nemmeno il corpo
    assert_eq!(t.post(None, &seal(&t.key(), [10; 24], &item(Kind::Photo, JPEG))).status, 403);
    // decifrato, ma una foto che non è JPEG, un tipo che non esiste, un nome che sfora o non
    // è UTF-8
    assert_eq!(t.post(Some(&access), &seal(&t.key(), [11; 24], &item(Kind::Photo, PDF))).status, 415);
    assert_eq!(t.post(Some(&access), &seal(&t.key(), [12; 24], &item(Kind::Paper, PDF))).status, 415);
    assert_eq!(t.post(Some(&access), &seal(&t.key(), [13; 24], &numbered(&[9, 0, 0, 0xFF, 0xD8, 0xFF]))).status, 400);
    assert_eq!(t.post(Some(&access), &seal(&t.key(), [14; 24], &[])).status, 400);
    assert_eq!(t.post(Some(&access), &seal(&t.key(), [17; 24], &numbered(&[3, 0, 10, b'a']))).status, 400);
    assert_eq!(t.post(Some(&access), &seal(&t.key(), [18; 24], &numbered(&[3, 0, 2, 0xC3, 0x28, 1]))).status, 400);
    // un documento fotografato con un nome e un file qualsiasi, così com'è
    let r = t.post(Some(&access), &seal(&t.key(), [15; 24], &named(Kind::Paper, "Impegnativa", JPEG)));
    assert_eq!((r.status, r.text().as_str()), (200, "{\"received\":2,\"category\":\"Documenti cartacei\"}"));
    let r = t.post(Some(&access), &seal(&t.key(), [16; 24], &named(Kind::File, "caffè.zip", b"PK\x03\x04 dati")));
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
fn lo_stesso_telefono_rientra_quante_volte_vuole_un_altro_no() {
    let t = start(quick());
    // un codice sbagliato non abbina
    assert_eq!(t.try_pair(&hex(&[0; 16]), &[5; 16]).status, 403);
    assert!(!t.bridge.snapshot().unwrap().paired);
    let access = t.pair();
    // browser chiuso e riaperto tante volte: stessa richiesta, sempre accettata, e nemmeno un
    // altro telefono con la foto del QR fa spegnere il server
    for _ in 0..MAX_FAILURES * 2 {
        t.pair();
        assert_eq!(t.try_pair(&t.token(), &[6; 16]).status, 403);
    }
    assert_eq!(t.post(Some(&access), &seal(&t.key(), [1; 24], &item(Kind::Photo, JPEG))).status, 200);
    assert_eq!(t.post(Some(&hex(&[6; 16])), &seal(&t.key(), [2; 24], &item(Kind::Photo, JPEG))).status, 403);
    // senza la chiave del QR, o con un corpo della lunghezza sbagliata
    assert_eq!(t.post_to("/abbina", None, &seal(&[9; 32], [3; 24], &[0; 32])).status, 400);
    assert_eq!(t.post_to("/abbina", None, &seal(&t.key(), [4; 24], &[0; 8])).status, 400);
    let pairings = guard(&t.changes).iter().filter(|s| s.paired && s.received == 0).count();
    assert_eq!(pairings, 1, "il PC vede un solo abbinamento");
    t.bridge.stop(End::Disconnected);
}

#[test]
fn host_diverso_rifiutato() {
    let t = start(quick());
    let r = send(&t.link.address, b"GET / HTTP/1.1\r\nHost: evil.example\r\n\r\n");
    assert_eq!(r.status, 421);
    t.pair();
    t.bridge.stop(End::Disconnected);
}

#[test]
fn troppi_tentativi_spengono_il_server() {
    let t = start(quick());
    for _ in 0..MAX_FAILURES {
        assert_eq!(t.post_to("/paziente", Some(&hex(&[0; 16])), &[0; 40]).status, 403);
    }
    assert_eq!(t.wait_end(), End::TooManyFailures);
    assert!(TcpStream::connect(&t.link.address).is_err(), "porta ancora aperta");
}

#[test]
fn senza_abbinamento_scade() {
    let t = start(Limits { pairing: Duration::from_millis(200), online: Duration::from_secs(30), stalled: MAX_STALLED });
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
    let t = start(Limits { pairing: Duration::from_secs(30), online: Duration::from_millis(300), stalled: MAX_STALLED });
    let access = t.pair();
    wait_online(&t, false);
    assert_eq!(t.bridge.snapshot().unwrap().ended, None);
    // browser riaperto
    t.pair();
    assert_eq!(t.post_to("/paziente", Some(&access), &seal(&t.key(), [1; 24], &[])).status, 200);
    wait_online(&t, true);
    assert!(guard(&t.changes).iter().any(|s| s.paired && !s.online && s.ended.is_none()), "il PC lo sa");
    t.bridge.stop(End::Disconnected);
    assert_eq!(t.wait_end(), End::Disconnected);
    assert!(!t.bridge.snapshot().unwrap().online);
}

#[test]
fn il_telefono_segue_la_scheda_aperta() {
    let t = start(quick());
    let access = t.pair();
    let key = t.key();
    let mut n = 0;
    let mut ask = || {
        n += 1;
        let r = t.post_to("/paziente", Some(&access), &seal(&key, [n; 24], &[]));
        assert_eq!(r.status, 200, "{}", r.text());
        assert!(!r.text().contains("Rossi"), "in chiaro sulla rete");
        open_reply(&key, &r.body)
    };
    assert_eq!(ask(), r#"{"agenda":false,"patient":{"allergies":"","birthDate":"1958-03-14","id":"paziente-1","name":"Rossi Mario"}}"#);
    t.bridge.set_target(target("paziente-2", "Bianchi Anna"));
    assert_eq!(ask(), r#"{"agenda":false,"patient":{"allergies":"","birthDate":"1958-03-14","id":"paziente-2","name":"Bianchi Anna"}}"#);
    t.bridge.refresh_target(target(PAT, "Altro Nome").unwrap()); // non è quella aperta
    t.bridge.refresh_target(target("paziente-2", "Bianchi Anna Maria").unwrap());
    assert_eq!(ask(), r#"{"agenda":false,"patient":{"allergies":"","birthDate":"1958-03-14","id":"paziente-2","name":"Bianchi Anna Maria"}}"#);
    t.bridge.set_target(None);
    assert_eq!(ask(), r#"{"agenda":false,"patient":null}"#);
    t.bridge.set_agenda(true);
    assert_eq!(ask(), r#"{"agenda":true,"patient":null}"#);
    // si può finire nelle schede aperte durante il collegamento, non in altre
    assert!(t.bridge.was_opened(PAT) && t.bridge.was_opened("paziente-2"));
    assert!(!t.bridge.was_opened("paziente-3"));
    // senza access o senza chiave non si sa quale scheda è aperta
    assert_eq!(t.post_to("/paziente", None, &seal(&key, [90; 24], &[])).status, 403);
    assert_eq!(t.post_to("/paziente", Some(&access), &seal(&[9; 32], [91; 24], &[])).status, 400);
    assert_eq!(t.bridge.snapshot().unwrap().received, 0);
    t.bridge.forget_targets();
    assert!(!t.bridge.was_opened(PAT));
    t.bridge.stop(End::Disconnected);
}

#[test]
fn archivio_bloccato_chiude_il_collegamento() {
    let t = start(quick());
    let access = t.pair();
    // bloccato durante il salvataggio: la foto non c'è e il server si ferma
    *guard(&t.fail_save) = Some(SaveError::Locked);
    assert_eq!(t.post(Some(&access), &seal(&t.key(), [1; 24], &item(Kind::Photo, JPEG))).status, 423);
    assert_eq!(t.wait_end(), End::Locked);

    let t = start(quick());
    t.alive.store(false, Ordering::SeqCst);
    assert_eq!(t.wait_end(), End::Locked);
}

/// Il telefono deve togliere i dati dallo schermo: lo sa subito, e la porta si chiude lo stesso.
#[test]
fn chi_aspetta_la_fine_la_sa_subito() {
    for (why, status) in [(End::Locked, 423), (End::Disconnected, 403)] {
        let t = start(quick());
        let access = t.pair();
        // senza accesso non si aspetta nulla
        assert_eq!(t.post_to("/attesa", None, &seal(&t.key(), [1; 24], &[])).status, 403);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::scope(|s| {
            for n in [2u8, 3] {
                let (t, access, tx) = (&t, access.as_str(), tx.clone());
                s.spawn(move || {
                    let body = seal(&t.key(), [n; 24], &[]);
                    let c = format!("X-Accesso: {access}\r\n");
                    let mut req = format!("POST /attesa HTTP/1.1\r\nHost: {}\r\n{c}Content-Length: {}\r\n\r\n", t.link.address, body.len()).into_bytes();
                    req.extend_from_slice(&body);
                    let mut conn = TcpStream::connect(&t.link.address).unwrap();
                    conn.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
                    conn.write_all(&req).unwrap();
                    let mut out = Vec::new();
                    let _ = conn.read_to_end(&mut out);
                    tx.send((n, String::from_utf8_lossy(&out).into_owned())).unwrap();
                });
                std::thread::sleep(Duration::from_millis(400));
            }
            // la seconda richiesta ha preso il posto della prima, chiusa senza risposta
            assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), (2, String::new()));
            // intanto il resto funziona
            assert_eq!(t.post(Some(&access), &seal(&t.key(), [4; 24], &item(Kind::Photo, JPEG))).status, 200);
            assert!(rx.try_recv().is_err(), "nessuna risposta finché il collegamento è aperto");
            if why == End::Locked {
                t.alive.store(false, Ordering::SeqCst);
            } else {
                t.bridge.stop(why);
            }
            let (n, answer) = rx.recv_timeout(Duration::from_secs(2)).unwrap();
            assert!(n == 3 && answer.starts_with(&format!("HTTP/1.1 {status} ")), "{answer}");
            assert!(!answer.contains("Rossi"));
        });
        assert_eq!(t.wait_end(), why);
        assert!(TcpStream::connect(&t.link.address).is_err(), "porta ancora aperta");
    }
}

/// Con la rete che va e viene il browser rimanda da solo la richiesta rimasta aperta.
#[test]
fn attesa_rimandata_dal_browser_non_chiude_il_collegamento() {
    let t = start(quick());
    let access = t.pair();
    let body = seal(&t.key(), [9; 24], &[]);
    assert_eq!(t.post_to("/paziente", Some(&access), &body).status, 200); // numero già usato
    for _ in 0..MAX_FAILURES * 2 {
        assert_eq!(t.post_to("/attesa", Some(&access), &body).status, 409);
    }
    assert_eq!(t.post(Some(&access), &seal(&t.key(), [8; 24], &item(Kind::Photo, JPEG))).status, 200);
    // altrove una richiesta ripetuta conta ancora
    for _ in 0..MAX_FAILURES {
        assert_eq!(t.post_to("/paziente", Some(&access), &body).status, 409);
    }
    assert_eq!(t.wait_end(), End::TooManyFailures);
}

#[test]
fn salvataggio_non_riuscito_si_puo_riprovare() {
    let t = start(quick());
    let access = t.pair();
    *guard(&t.fail_save) = Some(SaveError::Failed);
    assert_eq!(t.post(Some(&access), &seal(&t.key(), [1; 24], &item(Kind::Photo, JPEG))).status, 500);
    // nuova cifratura (nuovo nonce), come fa il telefono riprovando
    assert_eq!(t.post(Some(&access), &seal(&t.key(), [2; 24], &item(Kind::Photo, JPEG))).status, 200);
    t.bridge.stop(End::Disconnected);
}

#[test]
fn disconnetti_dal_telefono_con_o_senza_blocco() {
    let fine = |t: &Test, access: Option<&str>, body: &[u8]| {
        let c = access.map(|c| format!("X-Accesso: {c}\r\n")).unwrap_or_default();
        let mut req =
            format!("POST /fine HTTP/1.1\r\nHost: {}\r\n{c}Content-Length: {}\r\n\r\n", t.link.address, body.len()).into_bytes();
        req.extend_from_slice(body);
        send(&t.link.address, &req).status
    };
    let t = start(quick());
    let access = t.pair();
    // senza access, senza chiave o con un comando sconosciuto non chiude nulla
    assert_eq!(fine(&t, None, &seal(&t.key(), [1; 24], &[1])), 403);
    assert_eq!(fine(&t, Some(&access), &seal(&[9; 32], [2; 24], &[1])), 400);
    assert_eq!(fine(&t, Some(&access), &seal(&t.key(), [3; 24], &[5])), 400);
    assert_eq!(fine(&t, Some(&access), &seal(&t.key(), [4; 24], &[1, 1])), 413);
    assert_eq!(t.bridge.snapshot().unwrap().ended, None);
    assert!(!t.locked.load(Ordering::SeqCst));
    assert_eq!(fine(&t, Some(&access), &seal(&t.key(), [5; 24], &[0])), 200);
    assert_eq!(t.wait_end(), End::PhoneDisconnected);
    assert!(!t.locked.load(Ordering::SeqCst), "solo disconnesso");

    let t = start(quick());
    let access = t.pair();
    assert_eq!(fine(&t, Some(&access), &seal(&t.key(), [1; 24], &[1])), 200);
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
    let access = t.pair();
    let key = t.key();
    let read = br#"{"op":"read"}"#;

    // lettura: risposta cifrata con la chiave del QR, nessuna modifica contata
    let r = t.post_to("/scheda", Some(&access), &seal(&key, [1; 24], read));
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.header("content-type").as_deref(), Some("application/octet-stream"));
    assert!(!r.text().contains("read"), "la risposta non viaggia in chiaro");
    assert_eq!(open_reply(&key, &r.body), r#"{"echo":{"op":"read"}}"#);
    assert_eq!(t.bridge.snapshot().unwrap().updates, 0);

    // una nota: contata, e il PC lo sa
    let note = br#"{"op":"note","body":"Controllo"}"#;
    let r = t.post_to("/scheda", Some(&access), &seal(&key, [2; 24], note));
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(t.bridge.snapshot().unwrap().updates, 1);
    assert!(guard(&t.changes).iter().any(|s| s.updates == 1));
    assert_eq!(guard(&t.records).len(), 2);

    // dato non accettato: il messaggio arriva al telefono, il collegamento resta
    *guard(&t.fail_save) = Some(SaveError::Invalid("Email non valida.".into()));
    let r = t.post_to("/scheda", Some(&access), &seal(&key, [3; 24], note));
    assert_eq!((r.status, r.text().as_str()), (422, "Email non valida."));

    // senza access, con un'altra chiave o ripetuta: rifiutata e nulla arriva alla scheda
    assert_eq!(t.post_to("/scheda", None, &seal(&key, [4; 24], read)).status, 403);
    assert_eq!(t.post_to("/scheda", Some(&access), &seal(&[9; 32], [5; 24], read)).status, 400);
    assert_eq!(t.post_to("/scheda", Some(&access), &seal(&key, [2; 24], note)).status, 409);
    assert_eq!(guard(&t.records).len(), 2);
    assert_eq!(t.bridge.snapshot().unwrap().updates, 1);

    // l'archivio si è bloccato mentre salvava: collegamento chiuso
    *guard(&t.fail_save) = Some(SaveError::Locked);
    assert_eq!(t.post_to("/scheda", Some(&access), &seal(&key, [6; 24], note)).status, 423);
    assert_eq!(t.wait_end(), End::Locked);
}

/// La risposta si è persa e il telefono riprova: stesso numero, nonce nuovo.
#[test]
fn riprovare_non_salva_due_volte() {
    let t = start(quick());
    let access = t.pair();
    let key = t.key();
    let mut n = 0u8;
    let mut post = |path: &str, plain: &[u8]| {
        n += 1;
        t.post_to(path, Some(&access), &seal(&key, [n; 24], plain))
    };
    let note = |id: &str, body: &str| format!(r#"{{"patientId":"{PAT}","requestId":"{id}","request":{{"op":"note","body":"{body}"}}}}"#);
    let (a, b) = ("aa".repeat(16), "bb".repeat(16));
    let outcome = |id: &str| format!(r#"{{"outcomeOf":"{id}"}}"#);

    let first = post("/scheda", note(&a, "Igiene").as_bytes());
    let again = post("/scheda", note(&a, "Igiene").as_bytes());
    assert_eq!((first.status, again.status), (200, 200));
    assert_eq!(open_reply(&key, &first.body), open_reply(&key, &again.body));
    assert_eq!((guard(&t.records).len(), t.bridge.snapshot().unwrap().updates), (1, 1));

    // testo cambiato con lo stesso numero: rifiutato, mai dato per salvato
    assert_eq!(post("/scheda", note(&a, "Altro").as_bytes()).status, 400);
    // stesso testo con un numero nuovo: è un'altra nota
    assert_eq!(post("/scheda", note(&b, "Igiene").as_bytes()).status, 200);
    assert_eq!(guard(&t.records).len(), 2);

    // "era stato salvato?" non arriva alla scheda
    assert_eq!(open_reply(&key, &post("/scheda", outcome(&a).as_bytes()).body), r#"{"saved":true}"#);
    assert_eq!(open_reply(&key, &post("/scheda", outcome(&"cc".repeat(16)).as_bytes()).body), r#"{"saved":false}"#);
    assert_eq!(post("/scheda", note("xyz", "Igiene").as_bytes()).status, 400);
    assert_eq!(guard(&t.records).len(), 2);

    // non salvato: non si ricorda, e riprovando si salva davvero
    let c = "dd".repeat(16);
    *guard(&t.fail_save) = Some(SaveError::Failed);
    assert_eq!(post("/scheda", note(&c, "Igiene").as_bytes()).status, 500);
    assert_eq!(open_reply(&key, &post("/scheda", outcome(&c).as_bytes()).body), r#"{"saved":false}"#);
    assert_eq!(post("/scheda", note(&c, "Igiene").as_bytes()).status, 200);
    assert_eq!(guard(&t.records).len(), 3);

    // un file: la foto ridimensionata di nuovo può avere byte diversi, resta la stessa
    let photo = item(Kind::Photo, JPEG);
    let retry = [&photo[..], &[9]].concat();
    let (r1, r2) = (post("/file", &photo), post("/file", &retry));
    assert_eq!((r1.status, r2.status, r1.text()), (200, 200, r2.text()));
    assert_eq!((guard(&t.saved).len(), t.bridge.snapshot().unwrap().received), (1, 1));

    // archivio bloccato: il server si chiude, e con lui le risposte ricordate
    t.alive.store(false, Ordering::SeqCst);
    assert_eq!(t.wait_end(), End::Locked);
}

#[test]
fn nuovo_collegamento_chiude_il_precedente() {
    let t = start(quick());
    let old = t.link.address.clone();
    let hooks = Hooks {
        save: Box::new(|_| Ok("Foto")),
        record: Box::new(|_| Err(SaveError::Failed)),
        shown: Box::new(|_| true),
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

    let h = head("GET /?x=1 HTTP/1.1\r\nHOST: x:1\r\nX-Accesso:  ff \r\n\r\n").unwrap();
    assert_eq!((h.path.as_str(), h.header("host"), h.header("x-accesso")), ("/", Some("x:1"), Some("ff")));

    let mut raw = &b"POST /file HTTP/1.1\r\nContent-Length: 5\r\n\r\nabcde"[..];
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut h = http::read_head(&mut raw, deadline).unwrap();
    assert_eq!(http::read_body(&mut raw, &mut h, 10, deadline).unwrap(), b"abcde");
    let mut raw = &b"POST /file HTTP/1.1\r\nContent-Length: 50\r\n\r\nabcde"[..];
    let mut h = http::read_head(&mut raw, deadline).unwrap();
    assert_eq!(http::read_body(&mut raw, &mut h, 10, deadline).unwrap_err(), BodyTooLarge);
}

// ───── audit, passata 2 ─────

/// File di esattamente 50 MB, 50 MB + 1 byte e vuoto.
#[test]
fn audit_dimensioni_dei_file_ai_limiti() {
    let t = start(quick());
    let access = t.pair();
    let exact = vec![b'x'; MAX_FILE_BYTES];
    let r = t.post(Some(&access), &seal(&t.key(), [21; 24], &named(Kind::File, "a.bin", &exact)));
    assert_eq!(r.status, 200, "50 MB esatti: {}", r.text());
    let over = vec![b'x'; MAX_FILE_BYTES + 1];
    let r = t.post(Some(&access), &seal(&t.key(), [22; 24], &named(Kind::File, "a.bin", &over)));
    assert_eq!(r.status, 413, "50 MB + 1");
    // oltre il limite del corpo: 413 senza leggerlo, poi il server scarta per poco quello che
    // arriva, così la risposta non si perde in un reset (P2-2). La pagina del telefono di
    // solito non ci arriva: controlla i 50 MB prima di inviare (app.js:593).
    let way_over = vec![b'x'; MAX_FILE_BYTES + 4096];
    let body = seal(&t.key(), [23; 24], &named(Kind::File, "a.bin", &way_over));
    let mut req = format!("POST /file HTTP/1.1\r\nHost: {}\r\nX-Accesso: {access}\r\nContent-Length: {}\r\n\r\n", t.link.address, body.len()).into_bytes();
    req.extend_from_slice(&body);
    let mut st = TcpStream::connect(&t.link.address).unwrap();
    st.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let _ = st.write_all(&req);
    let mut out = Vec::new();
    let _ = st.read_to_end(&mut out);
    let text = String::from_utf8_lossy(&out);
    eprintln!("corpo oltre il limite: {:?}", text.lines().next());
    assert!(text.starts_with("HTTP/1.1 413"), "il telefono deve leggere il 413, non un errore di rete: {text:?}");
    let r = t.post(Some(&access), &seal(&t.key(), [24; 24], &named(Kind::File, "vuoto.pdf", &[])));
    eprintln!("file vuoto dal telefono: {} {}", r.status, r.text());
    assert_eq!(guard(&t.saved).len(), if r.status == 200 { 2 } else { 1 });
    // i rifiuti per dimensione non contano come tentativi falliti
    assert!(t.bridge.snapshot().unwrap().ended.is_none());
    t.bridge.stop(End::Disconnected);
}

/// Un `/attesa` tenuto aperto non blocca le altre richieste del telefono.
#[test]
fn audit_attesa_aperta_non_ferma_il_server() {
    let t = start(quick());
    let access = t.pair();
    let addr = t.link.address.clone();
    let body = seal(&t.key(), [31; 24], &[0]);
    let mut req = format!("POST /attesa HTTP/1.1\r\nHost: {addr}\r\nX-Accesso: {access}\r\nContent-Length: {}\r\n\r\n", body.len()).into_bytes();
    req.extend_from_slice(&body);
    let mut held = TcpStream::connect(&addr).unwrap();
    held.write_all(&req).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    let r = t.post(Some(&access), &seal(&t.key(), [32; 24], &item(Kind::Photo, JPEG)));
    assert_eq!(r.status, 200, "con un'attesa aperta il server risponde ancora");
    t.bridge.stop(End::Disconnected);
    let mut out = Vec::new();
    held.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let _ = held.read_to_end(&mut out);
    assert!(String::from_utf8_lossy(&out).starts_with("HTTP/1.1 403"), "l'attesa riceve la fine");
}

// ───── audit, passata 3 ─────

/// Cifrato troncato o con il MAC alterato: rifiutato e contato; al quinto il server si spegne.
#[test]
fn audit_p3_cifrato_alterato_o_troncato_conta_come_tentativo() {
    let t = start(quick());
    let access = t.pair();
    let good = seal(&t.key(), [41; 24], &item(Kind::Photo, JPEG));
    let mut flipped = good.clone();
    *flipped.last_mut().unwrap() ^= 1;
    let mut tag_flipped = good.clone();
    tag_flipped[24] ^= 0x80;
    let truncated = good[..good.len() - 1].to_vec();
    let short = good[..30].to_vec();
    for body in [&flipped, &tag_flipped, &truncated, &short] {
        assert_eq!(t.post(Some(&access), body).status, 400);
    }
    assert!(guard(&t.saved).is_empty(), "nessun salvataggio da un cifrato alterato");
    let mut other = good.clone();
    other[0] ^= 1; // nonce diverso: anche questo non si decifra
    let _ = t.post(Some(&access), &other);
    assert_eq!(t.wait_end(), End::TooManyFailures);
}

/// "Foto" che non è un JPEG: rifiutata guardando il contenuto, non il nome.
#[test]
fn audit_p3_foto_che_non_e_un_jpeg() {
    let t = start(quick());
    let access = t.pair();
    for (n, kind) in [(51u8, Kind::Photo), (52, Kind::Paper)] {
        let r = t.post(Some(&access), &seal(&t.key(), [n; 24], &named(kind, "foto.jpg", PDF)));
        assert_eq!(r.status, 415);
    }
    let r = t.post(Some(&access), &seal(&t.key(), [53; 24], &named(Kind::Photo, "documento.pdf", JPEG)));
    assert_eq!(r.status, 200, "il nome non conta, il contenuto sì");
    assert_eq!(guard(&t.saved).len(), 1);
    t.bridge.stop(End::Disconnected);
}

/// Una richiesta lasciata a metà da chi è sulla rete (senza chiave) non deve fermare il server
/// per il telefono abbinato.
#[test]
fn audit_p3_richiesta_lasciata_a_meta_non_ferma_il_server() {
    let t = start(quick());
    let access = t.pair();
    let addr = t.link.address.clone();
    // intestazione completa, corpo mai inviato: nessuna credenziale serve per arrivare qui
    let mut slow = TcpStream::connect(&addr).unwrap();
    slow.write_all(format!("POST /abbina HTTP/1.1\r\nHost: {addr}\r\nContent-Length: 72\r\n\r\n").as_bytes()).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    let started = std::time::Instant::now();
    let r = t.post(Some(&access), &seal(&t.key(), [61; 24], &item(Kind::Photo, JPEG)));
    let waited = started.elapsed();
    eprintln!("risposta al telefono abbinato dopo {waited:?} (stato {})", r.status);
    assert_eq!(r.status, 200);
    assert!(t.bridge.snapshot().unwrap().ended.is_none(), "una sola richiesta lenta non chiude il collegamento");
    drop(slow);
    assert!(waited < Duration::from_secs(2), "il telefono abbinato ha aspettato {waited:?} per una richiesta lenta di altri");
    t.bridge.stop(End::Disconnected);
}

/// Connessioni aperte e mute (anche molte) non fanno aspettare il telefono e non contano.
#[test]
fn audit_p3_connessioni_mute_non_fanno_aspettare() {
    let t = start(quick());
    let access = t.pair();
    let addr = t.link.address.clone();
    let mute: Vec<TcpStream> = (0..20).map(|_| TcpStream::connect(&addr).unwrap()).collect();
    std::thread::sleep(Duration::from_millis(300));
    let started = std::time::Instant::now();
    let r = t.post(Some(&access), &seal(&t.key(), [62; 24], &item(Kind::Photo, JPEG)));
    let waited = started.elapsed();
    assert_eq!(r.status, 200);
    assert!(waited < Duration::from_secs(1), "il telefono ha aspettato {waited:?} dietro a connessioni mute");
    drop(mute);
    assert!(t.bridge.snapshot().unwrap().ended.is_none(), "le connessioni mute non contano come tentativi");
    t.bridge.stop(End::Disconnected);
}

/// Chi lascia a metà `/abbina` (o intestazioni) più volte fa spegnere il server, come per 5
/// richieste non valide: non può tenerlo occupato all'infinito.
#[test]
fn audit_p3_richieste_lente_ripetute_spengono_il_server() {
    let t = start(quick());
    let addr = t.link.address.clone();
    for i in 0..5 {
        let mut slow = TcpStream::connect(&addr).unwrap();
        let req = if i % 2 == 0 {
            format!("POST /abbina HTTP/1.1\r\nHost: {addr}\r\nContent-Length: 72\r\n\r\n")
        } else {
            format!("POST /abbina HTTP/1.1\r\nHost: {addr}\r\n")
        };
        slow.write_all(req.as_bytes()).unwrap();
        slow.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mut out = Vec::new();
        let _ = slow.read_to_end(&mut out); // il server chiude dopo la scadenza
    }
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while t.bridge.snapshot().unwrap().ended.is_none() && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(t.bridge.snapshot().unwrap().ended, Some(End::TooManyFailures));
}

/// Richiesta con il codice del telefono, copiato dalla rete, e il corpo lasciato a metà.
fn half_request(t: &Test, access: &str, path: &str, len: usize) -> TcpStream {
    let addr = &t.link.address;
    let mut s = TcpStream::connect(addr).unwrap();
    s.write_all(format!("POST {path} HTTP/1.1\r\nHost: {addr}\r\nX-Accesso: {access}\r\nContent-Length: {len}\r\n\r\nxx").as_bytes()).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    s
}

/// Manda un byte ogni tanto, finché il server non chiude.
fn trickle(mut s: TcpStream) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || while s.write_all(b"x").is_ok() { std::thread::sleep(Duration::from_millis(50)) })
}

#[test]
fn richiesta_a_meta_non_tiene_acceso_il_server_dopo_il_blocco() {
    let t = start(quick());
    let access = t.pair();
    let writer = trickle(half_request(&t, &access, "/file", 1_000_000));
    std::thread::sleep(Duration::from_millis(400));
    let locked = Instant::now();
    t.alive.store(false, Ordering::SeqCst);
    assert_eq!(t.wait_end(), End::Locked);
    assert!(locked.elapsed() < Duration::from_secs(2), "spento dopo {:?}", locked.elapsed());
    writer.join().unwrap();
}

#[test]
fn disconnetti_non_aspetta_una_richiesta_a_meta() {
    let t = start(quick());
    let access = t.pair();
    let writer = trickle(half_request(&t, &access, "/file", 1_000_000));
    std::thread::sleep(Duration::from_millis(400));
    let asked = Instant::now();
    t.bridge.stop(End::Disconnected);
    assert_eq!(t.wait_end(), End::Disconnected);
    assert!(asked.elapsed() < Duration::from_secs(2), "spento dopo {:?}", asked.elapsed());
    writer.join().unwrap();
}

#[test]
fn richieste_a_meta_ripetute_spengono_il_server() {
    let t = start(Limits { stalled: Duration::from_millis(1250), ..quick() });
    let access = t.pair();
    for i in 0..3 {
        assert!(t.bridge.snapshot().unwrap().ended.is_none(), "dopo {i} richieste");
        let s = half_request(&t, &access, "/file", 1_000_000);
        std::thread::sleep(Duration::from_millis(500)); // server occupato, poi la rete cade
        drop(s);
        std::thread::sleep(Duration::from_millis(200));
    }
    assert_eq!(t.wait_end(), End::TooManyFailures);
}

/// Un Wi-Fi che cade durante qualche invio non chiude il collegamento.
#[test]
fn qualche_invio_interrotto_non_conta_come_attacco() {
    let t = start(quick());
    let access = t.pair();
    for _ in 0..8 {
        drop(half_request(&t, &access, "/file", 1_000_000));
    }
    assert_eq!(t.post(Some(&access), &seal(&t.key(), [90; 24], &item(Kind::Photo, JPEG))).status, 200);
    t.bridge.stop(End::Disconnected);
}
