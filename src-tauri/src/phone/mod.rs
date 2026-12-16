//! Foto e documenti dal telefono: un piccolo server HTTP sulla rete locale, acceso solo mentre
//! sul PC è aperta la finestra "Dal telefono" di una scheda, e legato a quel paziente.
//!
//! # Flusso
//! 1. Il PC genera in memoria un token (128 bit) e una chiave (256 bit) e mostra un QR con
//!    `http://IP:PORTA/?t=<token>#k=<chiave>&n=<iniziali>`. Il browser non manda MAI al server
//!    quello che segue `#`: chiave e iniziali del paziente non passano dalla rete.
//! 2. Abbinamento: la prima apertura con il token giusto, entro `PAIRING_WINDOW`, riceve un
//!    cookie di sessione e consuma il token. Chi fotografa il QR dopo non entra più.
//! 3. Il telefono prepara il file (foto e documenti fotografati: ridimensionati in JPEG; PDF:
//!    così come sono), antepone un byte con il tipo (`Kind`), cifra con `nacl.secretbox`
//!    (XSalsa20-Poly1305, la stessa costruzione di `crypto_secretbox`) e invia `nonce || cifrato`.
//! 4. Il PC decifra in memoria, controlla che il contenuto sia del tipo dichiarato e lo passa
//!    all'archivio (`Hooks::save`), che lo cifra come ogni altro documento. Niente file
//!    temporanei in chiaro.
//!
//! # Cosa protegge e cosa no
//! Chi ascolta il Wi-Fi vede solo dati cifrati e non può inviare file (non ha la chiave:
//! l'invio non si decifra e conta come tentativo fallito), né rimandare quelle viste (nonce già
//! usato). Senza TLS, però, chi si mette attivamente in mezzo può alterare la pagina servita in
//! HTTP e leggere la chiave: è il limite dichiarato in `docs/sicurezza.md`.
//!
//! # Fine
//! Il server si spegne con "Disconnetti", alla chiusura della finestra, al blocco dell'archivio
//! (`Hooks::alive`), se nessuno si abbina entro `PAIRING_WINDOW`, dopo `IDLE_LIMIT` senza invii e
//! dopo `MAX_FAILURES` richieste con credenziali o dati non validi. Token, chiave e cookie si
//! azzerano quando il thread termina.

mod http;
#[cfg(test)]
mod tests;

use crypto_secretbox::aead::{Aead, KeyInit};
use crypto_secretbox::{Key, Nonce, XSalsa20Poly1305};
use rand::RngCore;
use rand::rngs::OsRng;
use std::collections::HashSet;
use std::io;
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream, UdpSocket};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

/// Tempo per inquadrare il QR.
pub const PAIRING_WINDOW: Duration = Duration::from_secs(2 * 60);
/// Dopo l'abbinamento: senza invii per questo tempo il collegamento si chiude.
pub const IDLE_LIMIT: Duration = Duration::from_secs(20 * 60);
/// Richieste con token, cookie o dati cifrati non validi prima dello spegnimento.
pub const MAX_FAILURES: u32 = 5;
/// File in chiaro: una foto di 3500 px pesa pochi MB, un PDF di molte pagine qualche decina.
pub const MAX_FILE_BYTES: usize = 50 * 1024 * 1024;
const NONCE_LEN: usize = 24;
const TAG_LEN: usize = 16;
const MAX_BODY: usize = 1 + MAX_FILE_BYTES + NONCE_LEN + TAG_LEN;
/// Ogni quanto il thread ricontrolla spegnimento, blocco e scadenze quando non arriva nulla.
const POLL: Duration = Duration::from_millis(100);
/// Una richiesta lenta non tiene occupato il server oltre questo tempo.
const REQUEST_DEADLINE: Duration = Duration::from_secs(90);
const READ_TIMEOUT: Duration = Duration::from_secs(10);

const PAGE: &str = include_str!("page.html");
const APP_JS: &str = include_str!("app.js");
const NACL_JS: &str = include_str!("nacl-fast.min.js");
/// Solo risorse di questo server; nessuna connessione altrove. Lo stile è nella pagina.
const PAGE_CSP: &str = "default-src 'none'; script-src 'self'; connect-src 'self'; img-src 'self' blob:; \
                        style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// Perché il collegamento si è chiuso.
#[derive(ts_rs::TS, Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[ts(export, rename = "PhoneEnd")]
#[serde(rename_all = "camelCase")]
pub enum End {
    /// "Disconnetti", finestra chiusa o un nuovo collegamento.
    Disconnected,
    /// Nessun telefono si è abbinato in tempo.
    PairingExpired,
    /// Nessun invio per `IDLE_LIMIT`.
    Idle,
    /// Archivio bloccato.
    Locked,
    /// Troppe richieste non valide: qualcuno sulla rete ci ha provato.
    TooManyFailures,
    /// Il server non ha potuto continuare (errore di rete).
    Failed,
}

/// Stato visibile al PC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Snapshot {
    /// Numero del collegamento (dal primo, 1): distingue gli avvisi di uno vecchio.
    pub session: u32,
    pub paired: bool,
    /// Foto e documenti salvati.
    pub received: u32,
    pub ended: Option<End>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SaveError {
    /// Archivio bloccato o sessione cambiata: il collegamento va chiuso.
    Locked,
    /// Non salvata (disco, paziente nel cestino...): il telefono può riprovare.
    Failed,
}

/// Cosa arriva dal telefono: primo byte del contenuto cifrato.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Foto scattata o scelta dalla galleria (JPEG).
    Photo = 1,
    /// Documento di carta fotografato (JPEG).
    Paper = 2,
    /// PDF scelto tra i file, per esempio una scansione.
    Pdf = 3,
}

impl Kind {
    fn from_byte(b: u8) -> Option<Kind> {
        match b {
            1 => Some(Kind::Photo),
            2 => Some(Kind::Paper),
            3 => Some(Kind::Pdf),
            _ => None,
        }
    }

    /// Categoria dell'archivio in cui finisce.
    pub fn category(self) -> &'static str {
        match self {
            Kind::Photo => "Foto",
            Kind::Paper | Kind::Pdf => "Documenti cartacei",
        }
    }

    /// Estensione, come la riconosce `preview::sniff_ext` dal contenuto.
    pub fn ext(self) -> &'static str {
        match self {
            Kind::Photo | Kind::Paper => "jpg",
            Kind::Pdf => "pdf",
        }
    }
}

/// Salva un file (già verificato) nella scheda del paziente.
pub type SaveFn = Box<dyn Fn(Kind, &[u8]) -> Result<(), SaveError> + Send>;

/// Collegamenti con l'archivio, forniti da chi avvia il server.
pub struct Hooks {
    pub save: SaveFn,
    /// Falso appena l'archivio si blocca o la sessione cambia. Non deve contare come attività.
    pub alive: Box<dyn Fn() -> bool + Send>,
    /// A ogni cambiamento di stato (abbinamento, file ricevuto, fine).
    pub on_change: Box<dyn Fn(Snapshot) + Send>,
}

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub pairing: Duration,
    pub idle: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { pairing: PAIRING_WINDOW, idle: IDLE_LIMIT }
    }
}

/// Indirizzo da mostrare nel QR e moduli del QR (riga per riga, `true` = scuro).
#[derive(Debug, Clone)]
pub struct Link {
    pub session: u32,
    pub url: String,
    pub address: String,
    pub qr_size: usize,
    pub qr_modules: Vec<bool>,
}

struct Running {
    owner: String,
    session: u32,
    stop: Arc<Mutex<Option<End>>>,
    state: Arc<Mutex<Snapshot>>,
}

/// Un solo collegamento alla volta. Lo stato dell'ultimo resta leggibile anche dopo la fine.
#[derive(Default)]
pub struct PhoneBridge {
    current: Mutex<Option<Running>>,
    sessions: Mutex<u32>,
}

fn guard<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl PhoneBridge {
    /// Avvia un collegamento su `ip` (porta scelta dal sistema), chiudendo quello precedente.
    /// `owner` identifica chi l'ha aperto (il paziente) per `snapshot`; `initials` finisce
    /// solo nel QR, dopo `#`.
    pub fn start(&self, owner: &str, ip: Ipv4Addr, initials: &str, limits: Limits, hooks: Hooks) -> io::Result<Link> {
        self.stop(End::Disconnected);
        let session = {
            let mut n = guard(&self.sessions);
            *n = n.wrapping_add(1).max(1);
            *n
        };
        let listener = TcpListener::bind((ip, 0))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let secrets = Secrets::new();
        let address = format!("{ip}:{port}");
        let url = format!(
            "http://{address}/?t={}#k={}&n={}",
            hex(&secrets.token[..]),
            hex(&secrets.key[..]),
            percent_encode(initials)
        );
        let qr = qrcode::QrCode::with_error_correction_level(url.as_bytes(), qrcode::EcLevel::M)
            .map_err(|_| io::Error::other("indirizzo troppo lungo per il QR"))?;
        let link = Link {
            session,
            url,
            address: address.clone(),
            qr_size: qr.width(),
            qr_modules: qr.to_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect(),
        };
        let stop = Arc::new(Mutex::new(None));
        let state = Arc::new(Mutex::new(Snapshot { session, ..Snapshot::default() }));
        let server = Server {
            listener,
            host: address,
            secrets,
            limits,
            hooks,
            stop: stop.clone(),
            state: state.clone(),
            started: Instant::now(),
            last_activity: Instant::now(),
            failures: 0,
            seen_nonces: HashSet::new(),
        };
        std::thread::Builder::new().name("telefono".into()).spawn(move || server.run())?;
        *guard(&self.current) = Some(Running { owner: owner.to_string(), session, stop, state });
        Ok(link)
    }

    /// Chiede al server di fermarsi; non aspetta (il thread esce entro `POLL`, o dopo la
    /// richiesta in corso). Senza collegamento attivo non fa nulla.
    pub fn stop(&self, why: End) {
        self.stop_if(|_| true, why);
    }

    /// Come `stop`, solo se il collegamento attuale è `session`: la richiesta di chiudere un
    /// collegamento vecchio non chiude quello nuovo.
    pub fn stop_session(&self, session: u32, why: End) {
        self.stop_if(|r| r.session == session, why);
    }

    fn stop_if(&self, matches: impl Fn(&Running) -> bool, why: End) {
        if let Some(r) = guard(&self.current).as_ref().filter(|r| matches(r)) {
            let mut s = guard(&r.stop);
            if s.is_none() {
                *s = Some(why);
            }
        }
    }

    /// Chi ha aperto l'ultimo collegamento e il suo stato; `None` se non ce n'è mai stato uno.
    pub fn snapshot(&self) -> Option<(String, Snapshot)> {
        guard(&self.current).as_ref().map(|r| (r.owner.clone(), *guard(&r.state)))
    }
}

/// Indirizzo IPv4 privato dell'interfaccia usata per la rotta predefinita (Wi-Fi o cavo
/// dello studio). Collegare un socket UDP non invia nulla: serve solo a far scegliere al
/// sistema l'interfaccia. `None` se il PC non è in una rete locale (o passa da una VPN con
/// indirizzo non privato).
pub fn lan_ipv4() -> Option<Ipv4Addr> {
    let s = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    s.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?; // TEST-NET-1, mai raggiunto
    match s.local_addr().ok()?.ip() {
        IpAddr::V4(v4) if v4.is_private() => Some(v4),
        _ => None,
    }
}

struct Secrets {
    token: Zeroizing<[u8; 16]>,
    key: Zeroizing<[u8; 32]>,
    cookie: Option<Zeroizing<[u8; 16]>>,
}

impl Secrets {
    fn new() -> Self {
        let mut token = Zeroizing::new([0u8; 16]);
        let mut key = Zeroizing::new([0u8; 32]);
        OsRng.fill_bytes(&mut token[..]);
        OsRng.fill_bytes(&mut key[..]);
        Secrets { token, key, cookie: None }
    }
}

/// Esito di una richiesta per il conteggio dei tentativi.
enum Outcome {
    Ok,
    /// Credenziali o dati cifrati non validi.
    Failure,
    /// L'archivio non accetta più file.
    Locked,
}

struct Server {
    listener: TcpListener,
    /// `IP:porta` atteso nell'intestazione Host (contro il DNS rebinding).
    host: String,
    secrets: Secrets,
    limits: Limits,
    hooks: Hooks,
    stop: Arc<Mutex<Option<End>>>,
    state: Arc<Mutex<Snapshot>>,
    started: Instant,
    last_activity: Instant,
    failures: u32,
    seen_nonces: HashSet<[u8; NONCE_LEN]>,
}

impl Server {
    fn run(mut self) {
        let end = loop {
            if let Some(why) = *guard(&self.stop) {
                break why;
            }
            if !(self.hooks.alive)() {
                break End::Locked;
            }
            let paired = self.secrets.cookie.is_some();
            if !paired && self.started.elapsed() > self.limits.pairing {
                break End::PairingExpired;
            }
            if paired && self.last_activity.elapsed() > self.limits.idle {
                break End::Idle;
            }
            match self.listener.accept() {
                Ok((stream, _)) => match self.handle(stream) {
                    Outcome::Ok => {}
                    Outcome::Locked => break End::Locked,
                    Outcome::Failure => {
                        self.failures += 1;
                        if self.failures >= MAX_FAILURES {
                            break End::TooManyFailures;
                        }
                    }
                },
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => std::thread::sleep(POLL),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => break End::Failed,
            }
        };
        tracing::info!(reason = ?end, received = guard(&self.state).received, "collegamento con il telefono chiuso");
        let snap = {
            let mut s = guard(&self.state);
            s.ended = Some(end);
            *s
        };
        drop(self.listener); // porta chiusa prima di avvisare il PC
        drop(self.secrets);
        (self.hooks.on_change)(snap);
    }

    fn changed(&self, f: impl FnOnce(&mut Snapshot)) {
        let snap = {
            let mut s = guard(&self.state);
            f(&mut s);
            *s
        };
        (self.hooks.on_change)(snap);
    }

    fn handle(&mut self, mut stream: TcpStream) -> Outcome {
        // il listener non blocca; la connessione sì, ma con tempi massimi
        if stream.set_nonblocking(false).is_err()
            || stream.set_read_timeout(Some(READ_TIMEOUT)).is_err()
            || stream.set_write_timeout(Some(READ_TIMEOUT)).is_err()
        {
            return Outcome::Ok;
        }
        let deadline = Instant::now() + REQUEST_DEADLINE;
        let mut head = match http::read_head(&mut stream, deadline) {
            Ok(h) => h,
            Err(http::HttpError::HeadTooLarge) => return self.reply(&mut stream, 431, "Richiesta non valida.", Outcome::Ok),
            Err(http::HttpError::Io) => return Outcome::Ok,
            Err(_) => return self.reply(&mut stream, 400, "Richiesta non valida.", Outcome::Ok),
        };
        if head.header("host") != Some(self.host.as_str()) {
            return self.reply(&mut stream, 421, "Indirizzo non valido.", Outcome::Ok);
        }
        match (head.method.as_str(), head.path.as_str()) {
            ("GET", "/") => self.page(&mut stream, &head),
            ("GET", "/app.js") => self.script(&mut stream, APP_JS),
            ("GET", "/nacl.js") => self.script(&mut stream, NACL_JS),
            ("POST", "/file") => self.photo(&mut stream, &mut head, deadline),
            _ => self.reply(&mut stream, 404, "Pagina non trovata.", Outcome::Ok),
        }
    }

    fn reply(&self, stream: &mut TcpStream, status: u16, message: &str, outcome: Outcome) -> Outcome {
        let _ = http::respond(stream, status, "text/plain; charset=utf-8", &[], message.as_bytes());
        outcome
    }

    fn script(&self, stream: &mut TcpStream, js: &str) -> Outcome {
        let _ = http::respond(stream, 200, "text/javascript; charset=utf-8", &[], js.as_bytes());
        Outcome::Ok
    }

    fn cookie_ok(&self, head: &http::Head) -> Option<bool> {
        let sent = unhex::<16>(head.cookie("s")?)?;
        let ours = self.secrets.cookie.as_ref()?;
        Some(bool::from(sent.ct_eq(&ours[..])))
    }

    /// Pagina: (una volta sola) con il token del QR, oppure con il cookie di sessione.
    ///
    /// Il token viene guardato per primo: i cookie valgono per l'indirizzo e non per la porta, e
    /// un telefono già collegato a un codice precedente rimanda il suo vecchio cookie `s`, che
    /// il nuovo token sostituisce.
    fn page(&mut self, stream: &mut TcpStream, head: &http::Head) -> Outcome {
        let csp = [("Content-Security-Policy", PAGE_CSP)];
        let token = head.query_param("t");
        let fresh = self.secrets.cookie.is_none()
            && token.and_then(unhex::<16>).is_some_and(|t| bool::from(t.ct_eq(&self.secrets.token[..])));
        if !fresh {
            return match self.cookie_ok(head) {
                Some(true) => {
                    let _ = http::respond(stream, 200, "text/html; charset=utf-8", &csp, PAGE.as_bytes());
                    Outcome::Ok
                }
                // un token sbagliato o già usato, o un cookie che non è il nostro
                _ if token.is_some() || head.cookie("s").is_some() => self.refused(stream, true),
                _ => self.refused(stream, false),
            };
        }
        let mut cookie = Zeroizing::new([0u8; 16]);
        OsRng.fill_bytes(&mut cookie[..]);
        let set = Zeroizing::new(format!("s={}; Path=/; HttpOnly; SameSite=Strict", hex(&cookie[..])));
        self.secrets.cookie = Some(cookie);
        self.last_activity = Instant::now();
        let _ = http::respond(stream, 200, "text/html; charset=utf-8", &[csp[0], ("Set-Cookie", set.as_str())], PAGE.as_bytes());
        tracing::info!("telefono collegato");
        self.changed(|s| s.paired = true);
        Outcome::Ok
    }

    fn refused(&self, stream: &mut TcpStream, counts: bool) -> Outcome {
        let msg = "Collegamento non valido o già usato da un altro telefono. Dal computer apri di nuovo \
                   \"Dal telefono\" e inquadra il nuovo codice.";
        self.reply(stream, 403, msg, if counts { Outcome::Failure } else { Outcome::Ok })
    }

    /// `nonce (24 byte) || secretbox(tipo (1 byte) || file)`, dal telefono abbinato.
    fn photo(&mut self, stream: &mut TcpStream, head: &mut http::Head, deadline: Instant) -> Outcome {
        if self.cookie_ok(head) != Some(true) {
            return self.refused(stream, true);
        }
        let body = match http::read_body(stream, head, MAX_BODY, deadline) {
            Ok(b) => b,
            Err(http::HttpError::BodyTooLarge) => return self.reply(stream, 413, "File troppo grande (massimo 50 MB).", Outcome::Ok),
            Err(http::HttpError::Io) => return Outcome::Ok,
            Err(_) => return self.reply(stream, 400, "Richiesta non valida.", Outcome::Ok),
        };
        if body.len() < NONCE_LEN + TAG_LEN {
            return self.reply(stream, 400, "File non valido.", Outcome::Failure);
        }
        let (nonce, sealed) = body.split_at(NONCE_LEN);
        let nonce: [u8; NONCE_LEN] = nonce.try_into().expect("lunghezza controllata");
        if self.seen_nonces.contains(&nonce) {
            // lo stesso file cifrato rimandato: qualcuno che ripete il traffico
            return self.reply(stream, 409, "File già ricevuto.", Outcome::Failure);
        }
        let cipher = XSalsa20Poly1305::new(Key::from_slice(&self.secrets.key[..]));
        let Ok(plain) = cipher.decrypt(Nonce::from_slice(&nonce), sealed).map(Zeroizing::new) else {
            return self.reply(stream, 400, "File non valido.", Outcome::Failure);
        };
        self.seen_nonces.insert(nonce);
        let Some((kind, file)) = plain.split_first().and_then(|(k, f)| Some((Kind::from_byte(*k)?, f))) else {
            return self.reply(stream, 400, "Richiesta non valida.", Outcome::Ok);
        };
        if crate::preview::sniff_ext(file) != Some(kind.ext()) {
            return self.reply(stream, 415, "Questo tipo di file non si può caricare: solo foto e PDF.", Outcome::Ok);
        }
        if !(self.hooks.alive)() {
            return self.reply(stream, 423, "Il computer ha bloccato l'archivio: il file non è stato salvato.", Outcome::Locked);
        }
        match (self.hooks.save)(kind, file) {
            Ok(()) => {
                self.last_activity = Instant::now();
                self.changed(|s| s.received += 1);
                let received = guard(&self.state).received;
                let body = format!("{{\"received\":{received},\"category\":\"{}\"}}", kind.category());
                let _ = http::respond(stream, 200, "application/json", &[], body.as_bytes());
                Outcome::Ok
            }
            Err(SaveError::Locked) => {
                self.reply(stream, 423, "Il computer ha bloccato l'archivio: il file non è stato salvato.", Outcome::Locked)
            }
            Err(SaveError::Failed) => self.reply(stream, 500, "Il computer non è riuscito a salvare il file. Riprova.", Outcome::Ok),
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex<const N: usize>(s: &str) -> Option<Zeroizing<[u8; N]>> {
    if s.len() != N * 2 || !s.is_ascii() {
        return None;
    }
    let mut out = Zeroizing::new([0u8; N]);
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

/// Per il frammento del QR: lettere e cifre restano, il resto si codifica in UTF-8.
fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b == b'.' {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
