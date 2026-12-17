//! Foto e documenti dal telefono: un piccolo server HTTP sulla rete locale, acceso solo mentre
//! sul PC è aperta la finestra "Dal telefono" di una scheda, e legato a quel paziente.
//!
//! # Flusso
//! 1. Il PC genera in memoria un token (128 bit) e una chiave (256 bit) e mostra un QR con
//!    `http://IP:PORTA/?t=<token>#k=<chiave>&n=<nome>`. Il browser non manda MAI al server
//!    quello che segue `#`: chiave e nome del paziente non passano dalla rete.
//! 2. Abbinamento: la prima apertura con il token giusto, entro `PAIRING_WINDOW`, riceve un
//!    cookie di sessione e consuma il token. Chi fotografa il QR dopo non entra più.
//! 3. Il telefono prepara il file (foto e documenti fotografati: ridimensionati in JPEG; altri
//!    file: così come sono), antepone tipo (`Kind`) e nome scelto sul telefono, cifra con
//!    `nacl.secretbox` (XSalsa20-Poly1305, la stessa costruzione di `crypto_secretbox`) e invia
//!    `nonce || cifrato` (vedi `Server::upload`).
//! 4. Il PC decifra in memoria, controlla che le foto siano davvero JPEG e passa il file
//!    all'archivio (`Hooks::save`), che lo cifra come ogni altro documento. Niente file
//!    temporanei in chiaro.
//! 5. Dalla stessa pagina si scrivono una nota di seduta nel diario, i dati del paziente
//!    (nome e recapiti) e l'anamnesi (`Server::record`): richiesta e risposta sono cifrate con
//!    la stessa chiave, perché la risposta contiene i dati attuali da correggere.
//! 6. Dal telefono si può anche chiudere il collegamento, e volendo bloccare l'archivio
//!    (`Server::finish`): stesso cookie, stessa chiave.
//!
//! # Cosa protegge e cosa no
//! Chi ascolta il Wi-Fi vede solo dati cifrati e non può inviare file (non ha la chiave:
//! l'invio non si decifra e conta come tentativo fallito), né rimandare quelle viste (nonce già
//! usato). Senza TLS, però, chi si mette attivamente in mezzo può alterare la pagina servita in
//! HTTP e leggere la chiave: è il limite dichiarato in `docs/sicurezza.md`.
//!
//! # Fine
//! Il server si spegne con "Disconnetti", alla chiusura della finestra, al blocco dell'archivio
//! (`Hooks::alive`), dal telefono, se nessuno si abbina entro `PAIRING_WINDOW`, dopo
//! `Limits::idle` senza invii (se c'è un limite: è un'impostazione) e
//! dopo `MAX_FAILURES` richieste con credenziali o dati non validi. Token, chiave e cookie si
//! azzerano quando il thread termina.

mod adapters;
mod http;
#[cfg(test)]
mod tests;

use crypto_secretbox::aead::{Aead, KeyInit};
use crate::crypto::hex;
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
/// Dopo l'abbinamento, di serie: senza invii per questo tempo il collegamento si chiude.
pub const IDLE_LIMIT: Duration = Duration::from_secs(20 * 60);
/// Richieste con token, cookie o dati cifrati non validi prima dello spegnimento.
pub const MAX_FAILURES: u32 = 5;
/// File in chiaro: una foto di 3500 px pesa pochi MB, un PDF di molte pagine qualche decina.
/// Il telefono tiene in memoria file, copia cifrata e invio: oltre, i telefoni meno recenti
/// non ce la fanno.
pub const MAX_FILE_BYTES: usize = 50 * 1024 * 1024;
const NONCE_LEN: usize = 24;
const TAG_LEN: usize = 16;
/// Tipo, lunghezza del nome (1 byte) e nome.
const MAX_HEADER: usize = 2 + 255;
const MAX_BODY: usize = MAX_HEADER + MAX_FILE_BYTES + NONCE_LEN + TAG_LEN;
/// Una richiesta per la scheda (nota, dati, anamnesi): poche decine di KB di testo.
const MAX_RECORD_BODY: usize = 256 * 1024;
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
    /// "Disconnetti" sul computer, finestra chiusa o un nuovo collegamento.
    Disconnected,
    /// "Disconnetti" sul telefono.
    PhoneDisconnected,
    /// "Disconnetti e blocca l'archivio" sul telefono.
    PhoneLocked,
    /// Nessun telefono si è abbinato in tempo.
    PairingExpired,
    /// Nessun invio per `Limits::idle`.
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
    /// Note, dati del paziente e anamnesi salvati.
    pub updates: u32,
    pub ended: Option<End>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SaveError {
    /// Archivio bloccato o sessione cambiata: il collegamento va chiuso.
    Locked,
    /// Non salvata (disco, paziente nel cestino...): il telefono può riprovare.
    Failed,
    /// Dati non accettati (email non valida, nota vuota...): il messaggio va al telefono.
    Invalid(String),
}

/// Cosa arriva dal telefono: primo byte del contenuto cifrato.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Foto scattata o scelta dalla galleria (JPEG ridimensionato sul telefono).
    Photo = 1,
    /// Documento di carta fotografato (JPEG ridimensionato sul telefono).
    Paper = 2,
    /// Qualsiasi file scelto sul telefono (PDF, scansioni, referti...), così com'è.
    File = 3,
}

impl Kind {
    fn from_byte(b: u8) -> Option<Kind> {
        match b {
            1 => Some(Kind::Photo),
            2 => Some(Kind::Paper),
            3 => Some(Kind::File),
            _ => None,
        }
    }
}

/// Un file arrivato dal telefono e decifrato.
#[derive(Debug, Clone, Copy)]
pub struct Received<'a> {
    pub kind: Kind,
    /// Nome scritto sul telefono (per `File` con l'estensione), da ripulire; vuoto = nessuno.
    pub name: &'a str,
    /// Per `Photo` e `Paper` già verificato come JPEG.
    pub file: &'a [u8],
}

/// Salva un file nella scheda del paziente; restituisce la categoria in cui è finito.
pub type SaveFn = Box<dyn Fn(Received<'_>) -> Result<&'static str, SaveError> + Send>;

/// Risposta a una richiesta per la scheda (`Hooks::record`).
pub struct RecordReply {
    /// JSON per il telefono; parte cifrato.
    pub json: Zeroizing<Vec<u8>>,
    /// Vero se la scheda è cambiata (il PC la ricarica).
    pub changed: bool,
}

/// Legge o scrive la scheda del paziente: riceve il JSON decifrato arrivato dal telefono.
pub type RecordFn = Box<dyn Fn(&[u8]) -> Result<RecordReply, SaveError> + Send>;

/// Collegamenti con l'archivio, forniti da chi avvia il server.
pub struct Hooks {
    pub save: SaveFn,
    pub record: RecordFn,
    /// "Disconnetti e blocca l'archivio" dal telefono. Il collegamento si chiude comunque.
    pub lock: Box<dyn Fn() + Send>,
    /// Falso appena l'archivio si blocca o la sessione cambia. Non deve contare come attività.
    pub alive: Box<dyn Fn() -> bool + Send>,
    /// A ogni cambiamento di stato (abbinamento, file ricevuto, fine).
    pub on_change: Box<dyn Fn(Snapshot) + Send>,
}

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub pairing: Duration,
    /// Dopo l'abbinamento, senza invii; `None` = nessun limite (resta il blocco dell'archivio).
    pub idle: Option<Duration>,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { pairing: PAIRING_WINDOW, idle: Some(IDLE_LIMIT) }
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
    /// `owner` identifica chi l'ha aperto (il paziente) per `snapshot`; `label` (il nome del
    /// paziente) finisce
    /// solo nel QR, dopo `#`.
    pub fn start(&self, owner: &str, ip: Ipv4Addr, label: &str, limits: Limits, hooks: Hooks) -> io::Result<Link> {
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
            percent_encode(label)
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

/// Indirizzo IPv4 privato del PC sulla rete dello studio (Wi-Fi o cavo). Prima quello
/// dell'interfaccia usata per la rotta predefinita; se non c'è una rotta predefinita (rete
/// isolata, senza router verso l'esterno) o porta a una VPN con indirizzo non privato, la prima
/// scheda fisica con un indirizzo privato. `None` se il PC non è in nessuna rete locale.
pub fn lan_ipv4() -> Option<Ipv4Addr> {
    default_route_ipv4().or_else(adapters::private_ipv4)
}

/// Collegare un socket UDP non invia nulla: serve solo a far scegliere al sistema l'interfaccia.
fn default_route_ipv4() -> Option<Ipv4Addr> {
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
    /// Il telefono ha chiuso il collegamento.
    End(End),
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
            if paired && self.limits.idle.is_some_and(|idle| self.last_activity.elapsed() > idle) {
                break End::Idle;
            }
            match self.listener.accept() {
                Ok((stream, _)) => match self.handle(stream) {
                    Outcome::Ok => {}
                    Outcome::Locked => break End::Locked,
                    Outcome::End(why) => break why,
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
            ("POST", "/file") => self.upload(&mut stream, &mut head, deadline),
            ("POST", "/scheda") => self.record(&mut stream, &mut head, deadline),
            ("POST", "/fine") => self.finish(&mut stream, &mut head, deadline),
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

    /// Corpo cifrato dal telefono abbinato: `nonce (24 byte) || secretbox(contenuto)`. Cookie,
    /// chiave e nonce mai visto, altrimenti `Err` con la risposta già inviata.
    fn open_sealed(
        &mut self, stream: &mut TcpStream, head: &mut http::Head, deadline: Instant, max: usize,
    ) -> Result<Zeroizing<Vec<u8>>, Outcome> {
        if self.cookie_ok(head) != Some(true) {
            return Err(self.refused(stream, true));
        }
        let body = match http::read_body(stream, head, max, deadline) {
            Ok(b) => b,
            Err(http::HttpError::BodyTooLarge) => {
                return Err(self.reply(stream, 413, "File troppo grande (massimo 50 MB).", Outcome::Ok));
            }
            Err(http::HttpError::Io) => return Err(Outcome::Ok),
            Err(_) => return Err(self.reply(stream, 400, "Richiesta non valida.", Outcome::Ok)),
        };
        if body.len() < NONCE_LEN + TAG_LEN {
            return Err(self.reply(stream, 400, "Richiesta non valida.", Outcome::Failure));
        }
        let (nonce, sealed) = body.split_at(NONCE_LEN);
        let nonce: [u8; NONCE_LEN] = nonce.try_into().expect("lunghezza controllata");
        if self.seen_nonces.contains(&nonce) {
            // la stessa richiesta cifrata rimandata: qualcuno che ripete il traffico
            return Err(self.reply(stream, 409, "Richiesta già ricevuta.", Outcome::Failure));
        }
        let cipher = XSalsa20Poly1305::new(Key::from_slice(&self.secrets.key[..]));
        let Ok(plain) = cipher.decrypt(Nonce::from_slice(&nonce), sealed).map(Zeroizing::new) else {
            return Err(self.reply(stream, 400, "Richiesta non valida.", Outcome::Failure));
        };
        self.seen_nonces.insert(nonce);
        Ok(plain)
    }

    /// `secretbox(tipo (1 byte) || lunghezza del nome (1 byte) || nome UTF-8 || file)`.
    fn upload(&mut self, stream: &mut TcpStream, head: &mut http::Head, deadline: Instant) -> Outcome {
        let plain = match self.open_sealed(stream, head, deadline, MAX_BODY) {
            Ok(p) => p,
            Err(outcome) => return outcome,
        };
        let Some(item) = parse_item(&plain) else {
            return self.reply(stream, 400, "Richiesta non valida.", Outcome::Ok);
        };
        if item.file.len() > MAX_FILE_BYTES {
            return self.reply(stream, 413, "File troppo grande (massimo 50 MB).", Outcome::Ok);
        }
        if matches!(item.kind, Kind::Photo | Kind::Paper) && crate::preview::sniff_ext(item.file) != Some("jpg") {
            return self.reply(stream, 415, "La foto non è arrivata come immagine JPEG. Riprova.", Outcome::Ok);
        }
        if !(self.hooks.alive)() {
            return self.reply(stream, 423, "Il computer ha bloccato l'archivio: il file non è stato salvato.", Outcome::Locked);
        }
        match (self.hooks.save)(item) {
            Ok(category) => {
                self.last_activity = Instant::now();
                self.changed(|s| s.received += 1);
                let received = guard(&self.state).received;
                let body = format!("{{\"received\":{received},\"category\":\"{category}\"}}");
                let _ = http::respond(stream, 200, "application/json", &[], body.as_bytes());
                Outcome::Ok
            }
            Err(SaveError::Locked) => {
                self.reply(stream, 423, "Il computer ha bloccato l'archivio: il file non è stato salvato.", Outcome::Locked)
            }
            Err(SaveError::Failed) => self.reply(stream, 500, "Il computer non è riuscito a salvare il file. Riprova.", Outcome::Ok),
            Err(SaveError::Invalid(m)) => self.reply(stream, 422, &m, Outcome::Ok),
        }
    }

    /// `secretbox(JSON)` con la richiesta per la scheda; la risposta è `nonce || secretbox(JSON)`.
    fn record(&mut self, stream: &mut TcpStream, head: &mut http::Head, deadline: Instant) -> Outcome {
        let plain = match self.open_sealed(stream, head, deadline, MAX_RECORD_BODY) {
            Ok(p) => p,
            Err(outcome) => return outcome,
        };
        if !(self.hooks.alive)() {
            return self.reply(stream, 423, "Il computer ha bloccato l'archivio: non è stato salvato nulla.", Outcome::Locked);
        }
        match (self.hooks.record)(&plain) {
            Ok(reply) => {
                self.last_activity = Instant::now();
                if reply.changed {
                    self.changed(|s| s.updates += 1);
                }
                let sealed = seal(&self.secrets.key, &reply.json);
                let _ = http::respond(stream, 200, "application/octet-stream", &[], &sealed);
                Outcome::Ok
            }
            Err(SaveError::Locked) => {
                self.reply(stream, 423, "Il computer ha bloccato l'archivio: non è stato salvato nulla.", Outcome::Locked)
            }
            Err(SaveError::Failed) => self.reply(stream, 500, "Il computer non è riuscito a salvare. Riprova.", Outcome::Ok),
            Err(SaveError::Invalid(m)) => self.reply(stream, 422, &m, Outcome::Ok),
        }
    }

    /// "Disconnetti" dal telefono: `secretbox(0)`, oppure `secretbox(1)` per bloccare anche
    /// l'archivio. La risposta parte prima del blocco, così il telefono sa che è andata.
    fn finish(&mut self, stream: &mut TcpStream, head: &mut http::Head, deadline: Instant) -> Outcome {
        let plain = match self.open_sealed(stream, head, deadline, NONCE_LEN + TAG_LEN + 1) {
            Ok(p) => p,
            Err(outcome) => return outcome,
        };
        let lock = match plain.as_slice() {
            [0] => false,
            [1] => true,
            _ => return self.reply(stream, 400, "Richiesta non valida.", Outcome::Ok),
        };
        let _ = http::respond(stream, 200, "application/json", &[], b"{}");
        if lock {
            tracing::info!("archivio bloccato dal telefono");
            (self.hooks.lock)();
            Outcome::End(End::PhoneLocked)
        } else {
            Outcome::End(End::PhoneDisconnected)
        }
    }
}

/// `nonce || secretbox(plain)` con un nonce nuovo, per le risposte al telefono.
fn seal(key: &[u8; 32], plain: &[u8]) -> Vec<u8> {
    let mut nonce = [0u8; NONCE_LEN];
    OsRng.fill_bytes(&mut nonce);
    let sealed = XSalsa20Poly1305::new(Key::from_slice(key))
        .encrypt(Nonce::from_slice(&nonce), plain)
        .expect("secretbox non fallisce su dati in memoria");
    let mut out = Vec::with_capacity(NONCE_LEN + sealed.len());
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&sealed);
    out
}

/// Tipo, nome e file da `tipo || lunghezza del nome || nome || file`.
fn parse_item(plain: &[u8]) -> Option<Received<'_>> {
    let (&kind, rest) = plain.split_first()?;
    let (&len, rest) = rest.split_first()?;
    let (name, file) = rest.split_at_checked(usize::from(len))?;
    Some(Received { kind: Kind::from_byte(kind)?, name: std::str::from_utf8(name).ok()?, file })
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
