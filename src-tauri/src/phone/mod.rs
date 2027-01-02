//! Foto e documenti dal telefono: un piccolo server HTTP sulla rete locale, acceso con "Collega
//! telefono" e legato a un telefono solo. Il telefono segue la scheda aperta sul PC (`Follow`).
//!
//! # Flusso
//! 1. Il PC genera in memoria un token (128 bit) e una chiave (256 bit) e mostra un QR con
//!    `http://IP:PORTA/#t=<token>&k=<chiave>`. Il browser non manda MAI al server quello che
//!    segue `#`: token e chiave non passano dalla rete. La pagina è uguale per tutti e non
//!    contiene dati: aprirla non consuma nulla, nemmeno se lo fa un'anteprima del lettore di QR.
//! 2. Abbinamento (`Server::pair`): la pagina genera un codice di accesso (128 bit), lo conserva
//!    sul telefono e lo manda cifrato con il token. Il primo che arriva entro `PAIRING_WINDOW`
//!    resta l'unico telefono; chi fotografa il QR dopo non entra. Lo stesso telefono rientra con
//!    il suo codice anche dopo aver chiuso il browser. Niente cookie: riaprendo una pagina
//!    arrivata da un'altra app (il lettore di QR) i browser possono non mandarli.
//! 3. Ogni pochi secondi il telefono chiede (`Server::follow`, cifrato) quale scheda è aperta
//!    sul PC. Ogni invio porta con sé la scheda che il telefono mostrava: se nel frattempo il
//!    PC ne ha aperta un'altra, non finisce nel posto sbagliato. Sono accettate solo schede
//!    aperte sul PC durante il collegamento.
//! 4. Il telefono prepara il file (foto e documenti fotografati: ridimensionati in JPEG; altri
//!    file: così come sono), antepone numero dell'invio, tipo (`Kind`), scheda e nome scelto sul telefono, cifra con
//!    `nacl.secretbox` (XSalsa20-Poly1305, la stessa costruzione di `crypto_secretbox`) e invia
//!    `nonce || cifrato` (vedi `Server::upload`).
//! 5. Il PC decifra in memoria, controlla che le foto siano davvero JPEG e passa il file
//!    all'archivio (`Hooks::save`), che lo cifra come ogni altro documento. Niente file
//!    temporanei in chiaro.
//! 6. Dalla stessa pagina si scrivono una nota di seduta nel diario, i dati del paziente
//!    (nome e recapiti), l'anamnesi e un appuntamento (`Server::record`): richiesta e risposta sono cifrate con
//!    la stessa chiave, perché la risposta contiene i dati attuali da correggere.
//!    Ogni scrittura e ogni file hanno un numero scelto dal telefono (`Done`): se la risposta si
//!    perde e il telefono riprova, il PC risponde di nuovo senza salvare due volte.
//! 7. Dal telefono si può anche chiudere il collegamento, e volendo bloccare l'archivio
//!    (`Server::finish`): stesso accesso, stessa chiave.
//!
//! 8. La pagina tiene aperta una richiesta (`Server::wait_for_end`) a cui si risponde solo quando il
//!    collegamento finisce: così il telefono toglie subito i dati dallo schermo al blocco
//!    dell'archivio, senza tenere aperta la porta per dirglielo. A schermo spento la pagina copre i
//!    dati, e li mostra solo dopo una nuova risposta; a schermo acceso, dopo un minuto senza.
//!
//! # Cosa protegge e cosa no
//! Chi ascolta il Wi-Fi vede solo dati cifrati e non può inviare file (non ha la chiave:
//! l'invio non si decifra e conta come tentativo fallito), né rimandare quelle viste (nonce già
//! usato). Senza TLS, però, chi si mette attivamente in mezzo può alterare la pagina servita in
//! HTTP e leggere la chiave: è il limite dichiarato in `docs/sicurezza.md`.
//!
//! # Fine
//! Il server si spegne con "Disconnetti" (sul PC o sul telefono), al blocco dell'archivio
//! (`Hooks::alive`), se nessuno si abbina entro `PAIRING_WINDOW` e dopo `MAX_FAILURES` richieste
//! con credenziali o dati non validi. Chiudere il browser del telefono non lo spegne: il PC lo
//! mostra "in pausa" (`Snapshot::online`). Token, chiave e accesso si azzerano quando il thread
//! termina.

mod adapters;
mod http;
#[cfg(test)]
mod tests;

use crypto_secretbox::aead::{Aead, KeyInit};
use crate::crypto::hex;
use crypto_secretbox::{Key, Nonce, XSalsa20Poly1305};
use rand::RngCore;
use rand::rngs::OsRng;
use std::collections::{HashSet, VecDeque};
use std::io::{self, Read};
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream, UdpSocket};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

/// Tempo per inquadrare il QR.
pub const PAIRING_WINDOW: Duration = Duration::from_secs(2 * 60);
/// Senza notizie dal telefono per questo tempo (schermo spento, pagina chiusa, fuori dal Wi-Fi)
/// il PC lo mostra in pausa. La pagina si fa viva ogni 2,5 secondi.
const ONLINE_WINDOW: Duration = Duration::from_secs(20);
/// Richieste con accesso o dati cifrati non validi prima dello spegnimento.
pub const MAX_FAILURES: u32 = 5;
/// File in chiaro: una foto di 3500 px pesa pochi MB, un PDF di molte pagine qualche decina.
/// Il telefono tiene in memoria file, copia cifrata e invio: oltre, i telefoni meno recenti
/// non ce la fanno.
pub const MAX_FILE_BYTES: usize = 50 * 1024 * 1024;
const NONCE_LEN: usize = 24;
const TAG_LEN: usize = 16;
/// Tipo, lunghezza della scheda (1 byte), scheda, lunghezza del nome (1 byte) e nome.
const MAX_HEADER: usize = 3 + 255 + 255;
const MAX_BODY: usize = MAX_HEADER + MAX_FILE_BYTES + NONCE_LEN + TAG_LEN;
/// Una richiesta per la scheda (nota, dati, anamnesi): poche decine di KB di testo.
const MAX_RECORD_BODY: usize = 256 * 1024;
/// Ogni quanto il thread ricontrolla spegnimento, blocco e scadenze quando non arriva nulla.
const POLL: Duration = Duration::from_millis(100);
/// Una richiesta lenta non tiene occupato il server oltre questo tempo.
const REQUEST_DEADLINE: Duration = Duration::from_secs(90);
const READ_TIMEOUT: Duration = Duration::from_secs(10);
/// Le richieste senza file sono poche decine di KB: se non arrivano in questo tempo non arrivano.
const SMALL_BODY_DEADLINE: Duration = Duration::from_secs(10);
/// Richieste con il codice del telefono ma mai complete: un Wi-Fi instabile ne lascia qualcuna, chi ha
/// copiato il codice dalla rete può mandarne di continuo per tenere occupato il server. Oltre
/// `Limits::stalled` di tempo perso in `STALL_WINDOW` il collegamento si spegne. Un invio lento che si
/// interrompe (al massimo `REQUEST_DEADLINE`) ci sta due volte.
const MAX_STALLED: Duration = Duration::from_secs(3 * 60);
const STALL_WINDOW: Duration = Duration::from_secs(10 * 60);
/// Le intestazioni arrivano tutte insieme: i browser aprono anche connessioni di scorta, vuote,
/// che non devono far aspettare le altre.
const HEAD_TIMEOUT: Duration = Duration::from_secs(3);
/// Connessioni aperte ma ancora mute (quelle di scorta dei browser): restano da parte, senza
/// far aspettare le altre, per al massimo questo tempo e in questo numero.
const IDLE_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_IDLE: usize = 16;
/// `/abbina` è l'unica richiesta che si legge prima di sapere chi la manda: 72 byte, che
/// arrivano con le intestazioni. Chi li fa attendere tiene fermo il server, e conta come tentativo.
const PAIR_BODY_TIMEOUT: Duration = Duration::from_secs(1);
/// Dopo un 413 si leggono e scartano per poco i dati in arrivo: chiudendo con dati non letti il
/// sistema manda un reset, e il telefono vedrebbe un errore di rete al posto del messaggio.
const LINGER: Duration = Duration::from_secs(2);

/// Intestazione con il codice di accesso (esadecimale).
const ACCESS_HEADER: &str = "x-accesso";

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
    /// "Disconnetti" sul computer o un nuovo collegamento.
    Disconnected,
    /// "Disconnetti" sul telefono.
    PhoneDisconnected,
    /// "Disconnetti e blocca l'archivio" sul telefono.
    PhoneLocked,
    /// Nessun telefono si è abbinato in tempo.
    PairingExpired,
    /// Archivio bloccato.
    Locked,
    /// Troppe richieste non valide: qualcuno sulla rete ci ha provato.
    TooManyFailures,
    /// Il server non ha potuto continuare (errore di rete).
    Failed,
}

/// Stato visibile al PC.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Snapshot {
    /// Numero del collegamento (dal primo, 1): distingue gli avvisi di uno vecchio.
    pub session: u32,
    pub paired: bool,
    /// Il telefono abbinato si è fatto vivo da poco (`ONLINE_WINDOW`).
    pub online: bool,
    /// Ultima scheda in cui il telefono ha salvato qualcosa.
    pub patient: Option<String>,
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
    /// Scheda mostrata sul telefono quando il file è stato scelto.
    pub patient: &'a str,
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
    /// Scheda cambiata (il PC la ricarica); `None` se è stata solo letta.
    pub changed: Option<String>,
}

/// Legge o scrive la scheda del paziente: riceve il JSON decifrato arrivato dal telefono.
pub type RecordFn = Box<dyn Fn(&[u8]) -> Result<RecordReply, SaveError> + Send>;

/// Collegamenti con l'archivio, forniti da chi avvia il server.
pub struct Hooks {
    pub save: SaveFn,
    pub record: RecordFn,
    /// Il telefono sta per ricevere nome, data di nascita e allergie di una scheda diversa dalla
    /// precedente: va scritto nel registro. Falso se non si è potuto: allora non li riceve.
    pub shown: Box<dyn Fn(&str) -> bool + Send>,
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
    /// Vedi `ONLINE_WINDOW`.
    pub online: Duration,
    /// Vedi `MAX_STALLED`.
    pub stalled: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { pairing: PAIRING_WINDOW, online: ONLINE_WINDOW, stalled: MAX_STALLED }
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

/// La scheda aperta sul PC, come la vede il telefono.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    pub id: String,
    /// "Rossi Mario".
    pub name: String,
    /// Con il nome non basta: due pazienti possono chiamarsi uguale.
    pub birth_date: String,
    /// Vuoto se non indicate. Sempre in vista sul telefono, non solo nella sezione "Scheda".
    pub allergies: String,
}

/// Cosa segue il telefono.
#[derive(Debug, Default)]
struct Follow {
    current: Option<Target>,
    /// Schede aperte sul PC durante il collegamento: le sole in cui il telefono può scrivere.
    opened: HashSet<String>,
    /// L'agenda è in uso (preferenza): il telefono mostra la sezione "Agenda".
    agenda: bool,
}

struct Running {
    session: u32,
    stop: Arc<Mutex<Option<End>>>,
    state: Arc<Mutex<Snapshot>>,
}

/// Un solo collegamento alla volta. Lo stato dell'ultimo resta leggibile anche dopo la fine.
#[derive(Default)]
pub struct PhoneBridge {
    current: Mutex<Option<Running>>,
    follow: Arc<Mutex<Follow>>,
    sessions: Mutex<u32>,
}

fn guard<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl PhoneBridge {
    /// Avvia un collegamento su `ip` (porta scelta dal sistema), chiudendo quello precedente.
    /// Il telefono parte dalla scheda aperta adesso sul PC, se c'è.
    pub fn start(&self, ip: Ipv4Addr, limits: Limits, hooks: Hooks) -> io::Result<Link> {
        self.stop(End::Disconnected);
        {
            let mut f = guard(&self.follow);
            f.opened = f.current.iter().map(|t| t.id.clone()).collect();
        }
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
            "http://{address}/#t={}&k={}",
            hex(&secrets.token[..]),
            hex(&secrets.key[..])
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
            follow: self.follow.clone(),
            started: Instant::now(),
            last_seen: Instant::now(),
            failures: 0,
            stalls: VecDeque::new(),
            seen_nonces: HashSet::new(),
            done: VecDeque::new(),
            shown: None,
            waiting: None,
            idle: Vec::new(),
        };
        std::thread::Builder::new().name("telefono".into()).spawn(move || server.run())?;
        *guard(&self.current) = Some(Running { session, stop, state });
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

    /// Stato dell'ultimo collegamento; `None` se non ce n'è mai stato uno.
    pub fn snapshot(&self) -> Option<Snapshot> {
        guard(&self.current).as_ref().map(|r| guard(&r.state).clone())
    }

    /// La scheda aperta sul PC è cambiata (`None` = nessuna): il telefono la segue.
    pub fn set_target(&self, target: Option<Target>) {
        let mut f = guard(&self.follow);
        if let Some(t) = &target {
            f.opened.insert(t.id.clone());
        }
        f.current = target;
    }

    /// L'agenda è stata attivata o disattivata nelle Impostazioni.
    pub fn set_agenda(&self, on: bool) {
        guard(&self.follow).agenda = on;
    }

    /// Nome, data di nascita o allergie cambiati (dal PC o dal telefono) nella scheda aperta.
    pub fn refresh_target(&self, target: Target) {
        if let Some(t) = guard(&self.follow).current.as_mut().filter(|t| t.id == target.id) {
            *t = target;
        }
    }

    /// Vero se è la scheda aperta adesso.
    pub fn is_target(&self, id: &str) -> bool {
        guard(&self.follow).current.as_ref().is_some_and(|t| t.id == id)
    }

    /// Dimentica le schede aperte (blocco dell'archivio).
    pub fn forget_targets(&self) {
        *guard(&self.follow) = Follow::default();
    }

    /// Vero se la scheda è stata aperta sul PC durante questo collegamento.
    pub fn was_opened(&self, id: &str) -> bool {
        guard(&self.follow).opened.contains(id)
    }
}

/// Indirizzo IPv4 privato del PC sulla rete dello studio (Wi-Fi o cavo). Prima quello
/// dell'interfaccia usata per la rotta predefinita; se non c'è una rotta predefinita (rete
/// isolata, senza router verso l'esterno) o porta a una VPN, la prima scheda fisica con un
/// indirizzo privato. `None` se il PC non è in nessuna rete locale.
pub fn lan_ipv4() -> Option<Ipv4Addr> {
    adapters::choose(default_route_ipv4(), adapters::list().as_deref())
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
    /// Codice di accesso del telefono abbinato.
    access: Option<Zeroizing<[u8; 16]>>,
}

impl Secrets {
    fn new() -> Self {
        let mut token = Zeroizing::new([0u8; 16]);
        let mut key = Zeroizing::new([0u8; 32]);
        OsRng.fill_bytes(&mut token[..]);
        OsRng.fill_bytes(&mut key[..]);
        Secrets { token, key, access: None }
    }
}

/// Esito di una richiesta per il conteggio dei tentativi.
enum Outcome {
    Ok,
    /// Credenziali o dati cifrati non validi.
    Failure,
    /// Richiesta cifrata già ricevuta: rifiutata, e contata come `Failure`.
    Replay,
    /// L'archivio non accetta più file.
    Locked,
    /// Il telefono ha chiuso il collegamento.
    End(End),
}

/// Un salvataggio riuscito, finché dura il collegamento.
struct Done {
    id: RequestId,
    /// Impronta di quello che è stato salvato: lo stesso numero con altro dentro è un errore.
    digest: [u8; 32],
    reply: Zeroizing<Vec<u8>>,
}

type RequestId = [u8; 16];

/// Salvataggi ricordati: chi riprova lo fa subito dopo.
const MAX_DONE: usize = 256;

/// Numero dell'invio nel JSON di `POST /scheda`; il resto lo legge `Hooks::record`.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct RequestMeta {
    request_id: Option<String>,
}

/// "Quell'invio era stato salvato?": il telefono lo chiede se nel frattempo il testo è cambiato.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct OutcomeQuery {
    outcome_of: String,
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
    follow: Arc<Mutex<Follow>>,
    started: Instant,
    /// Ultima richiesta valida del telefono abbinato.
    last_seen: Instant,
    failures: u32,
    /// Richieste del telefono mai complete: quando, e per quanto hanno tenuto occupato il server.
    stalls: VecDeque<(Instant, Duration)>,
    seen_nonces: HashSet<[u8; NONCE_LEN]>,
    done: VecDeque<Done>,
    /// Ultima scheda mandata al telefono, già nel registro.
    shown: Option<String>,
    /// La richiesta tenuta aperta dal telefono abbinato.
    waiting: Option<TcpStream>,
    /// Connessioni accettate su cui non è ancora arrivato nulla, con l'ora di arrivo.
    idle: Vec<(TcpStream, Instant)>,
}

/// Dopo una risposta di rifiuto: smette di scrivere e legge (scartando) quello che il telefono
/// sta ancora mandando, per al massimo `LINGER`, così la risposta gli arriva.
fn linger(stream: &mut TcpStream) {
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let _ = stream.set_read_timeout(Some(POLL));
    let until = Instant::now() + LINGER;
    let mut buf = [0u8; 64 * 1024];
    while Instant::now() < until {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(_) => {}
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {}
            Err(_) => break,
        }
    }
}

/// Il corpo di una richiesta mentre arriva. Ogni `POLL` ricontrolla che il collegamento serva ancora:
/// chi manda un byte ogni tanto non tiene acceso il server dopo il blocco dell'archivio.
struct Incoming<'a> {
    stream: &'a mut TcpStream,
    wanted: &'a dyn Fn() -> bool,
    deadline: Instant,
    last_byte: Instant,
    checked: Instant,
}

impl Read for Incoming<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            if self.checked.elapsed() >= POLL {
                if !(self.wanted)() {
                    return Err(io::ErrorKind::ConnectionAborted.into());
                }
                self.checked = Instant::now();
            }
            match self.stream.read(buf) {
                Ok(n) => {
                    self.last_byte = Instant::now();
                    return Ok(n);
                }
                Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {
                    if Instant::now() > self.deadline || self.last_byte.elapsed() > READ_TIMEOUT {
                        return Err(e);
                    }
                }
                Err(e) => return Err(e),
            }
        }
    }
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
            let paired = self.secrets.access.is_some();
            if !paired && self.started.elapsed() > self.limits.pairing {
                break End::PairingExpired;
            }
            // ogni connessione nuova va da parte finché non manda qualcosa: una muta non fa
            // aspettare le altre
            let accepted = match self.listener.accept() {
                Ok((stream, _)) => {
                    if stream.set_nonblocking(true).is_ok() {
                        if self.idle.len() >= MAX_IDLE {
                            self.idle.remove(0);
                        }
                        self.idle.push((stream, Instant::now()));
                    }
                    true
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => false,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => true,
                Err(_) => break End::Failed,
            };
            match self.next_ready() {
                Some(stream) => match self.handle(stream) {
                    Outcome::Ok => {}
                    Outcome::Locked => break End::Locked,
                    Outcome::End(why) => break why,
                    Outcome::Failure | Outcome::Replay => {
                        self.failures += 1;
                        if self.failures >= MAX_FAILURES {
                            break End::TooManyFailures;
                        }
                    }
                },
                // solo senza richieste in attesa: dopo un invio lungo la prossima potrebbe essere la sua
                None if !accepted => {
                    let online = paired && self.last_seen.elapsed() <= self.limits.online;
                    let before = guard(&self.state).online;
                    if online != before {
                        self.changed(|s| s.online = online);
                    }
                    std::thread::sleep(POLL);
                }
                None => {}
            }
        };
        tracing::info!(reason = ?end, received = guard(&self.state).received, "collegamento con il telefono chiuso");
        if let Some(mut stream) = self.waiting.take() {
            let (status, message) = match end {
                End::Locked | End::PhoneLocked => (423, "Il computer ha bloccato l'archivio."),
                _ => (403, "Il collegamento è stato chiuso dal computer."),
            };
            // pochi byte, che il sistema accetta subito: il blocco non aspetta il telefono
            let _ = stream.set_write_timeout(Some(POLL));
            self.reply(&mut stream, status, message, Outcome::Ok);
        }
        drop(self.listener); // porta chiusa prima di dire al PC che è finito
        drop(self.secrets);
        let snap = {
            let mut s = guard(&self.state);
            s.ended = Some(end);
            s.online = false;
            s.clone()
        };
        (self.hooks.on_change)(snap);
    }

    /// La prima connessione da parte su cui sono arrivati dati. Quelle chiuse, o mute da più
    /// di `IDLE_TIMEOUT`, si lasciano cadere senza risposta.
    fn next_ready(&mut self) -> Option<TcpStream> {
        let mut byte = [0u8; 1];
        let mut i = 0;
        while i < self.idle.len() {
            let (stream, since) = &self.idle[i];
            match stream.peek(&mut byte) {
                Ok(n) if n > 0 => return Some(self.idle.remove(i).0),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock && since.elapsed() <= IDLE_TIMEOUT => i += 1,
                _ => {
                    self.idle.remove(i);
                }
            }
        }
        None
    }

    fn changed(&self, f: impl FnOnce(&mut Snapshot)) {
        let snap = {
            let mut s = guard(&self.state);
            f(&mut s);
            s.clone()
        };
        (self.hooks.on_change)(snap);
    }

    fn handle(&mut self, mut stream: TcpStream) -> Outcome {
        // il listener non blocca; la connessione sì, ma con tempi massimi
        if stream.set_nonblocking(false).is_err()
            || stream.set_read_timeout(Some(HEAD_TIMEOUT)).is_err()
            || stream.set_write_timeout(Some(READ_TIMEOUT)).is_err()
        {
            return Outcome::Ok;
        }
        let deadline = Instant::now() + REQUEST_DEADLINE;
        // le intestazioni hanno cominciato ad arrivare: le altre arrivano insieme, o non è un browser
        let mut head = match http::read_head(&mut stream, Instant::now() + HEAD_TIMEOUT) {
            Ok(h) => h,
            Err(http::HttpError::HeadTooLarge) => return self.reply(&mut stream, 431, "Richiesta non valida.", Outcome::Ok),
            Err(http::HttpError::Io) => return Outcome::Failure,
            Err(_) => return self.reply(&mut stream, 400, "Richiesta non valida.", Outcome::Ok),
        };
        if stream.set_read_timeout(Some(POLL)).is_err() {
            return Outcome::Ok; // `Incoming` aspetta a passi di `POLL`
        }
        if head.header("host") != Some(self.host.as_str()) {
            return self.reply(&mut stream, 421, "Indirizzo non valido.", Outcome::Ok);
        }
        match (head.method.as_str(), head.path.as_str()) {
            ("GET", "/") => {
                let csp = [("Content-Security-Policy", PAGE_CSP)];
                let _ = http::respond(&mut stream, 200, "text/html; charset=utf-8", &csp, PAGE.as_bytes());
                Outcome::Ok
            }
            ("POST", "/abbina") => self.pair(&mut stream, &mut head, deadline),
            ("GET", "/app.js") => self.script(&mut stream, APP_JS),
            ("GET", "/nacl.js") => self.script(&mut stream, NACL_JS),
            ("POST", "/paziente") => self.follow(&mut stream, &mut head, deadline),
            ("POST", "/attesa") => self.wait_for_end(stream, &mut head, deadline),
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

    /// Il codice di accesso del telefono abbinato, in ogni richiesta dopo l'abbinamento.
    fn access_ok(&self, head: &http::Head) -> bool {
        let sent = head.header(ACCESS_HEADER).and_then(unhex::<16>);
        matches!((sent, &self.secrets.access), (Some(sent), Some(ours)) if bool::from(sent.ct_eq(&ours[..])))
    }

    /// `secretbox(token (16 byte) || codice di accesso scelto dal telefono (16 byte))`. Si può
    /// ripetere: la pagina lo manda a ogni apertura, e anche se la prima risposta si è persa.
    fn pair(&mut self, stream: &mut TcpStream, head: &mut http::Head, deadline: Instant) -> Outcome {
        let deadline = deadline.min(Instant::now() + PAIR_BODY_TIMEOUT);
        let plain = match self.open_box(stream, head, deadline, NONCE_LEN + TAG_LEN + 32, false) {
            Ok(p) => p,
            Err(outcome) => return outcome,
        };
        if plain.len() != 32 {
            return self.reply(stream, 400, "Richiesta non valida.", Outcome::Ok);
        }
        let (token, access) = plain.split_at(16);
        match &self.secrets.access {
            Some(ours) if bool::from(access.ct_eq(&ours[..])) => self.last_seen = Instant::now(),
            None if bool::from(token.ct_eq(&self.secrets.token[..])) => {
                let mut ours = Zeroizing::new([0u8; 16]);
                ours.copy_from_slice(access);
                self.secrets.access = Some(ours);
                self.last_seen = Instant::now();
                tracing::info!("telefono collegato");
                self.changed(|s| {
                    s.paired = true;
                    s.online = true;
                });
            }
            // ha la chiave del QR, ma è un altro telefono: non è un attacco da contare
            _ => return self.refused(stream, false),
        }
        let _ = http::respond(stream, 200, "application/json", &[], b"{}");
        Outcome::Ok
    }

    fn refused(&self, stream: &mut TcpStream, counts: bool) -> Outcome {
        let msg = "Collegamento non valido o già usato da un altro telefono. Sul computer premi \
                   \"Collega telefono\" e inquadra il nuovo codice.";
        self.reply(stream, 403, msg, if counts { Outcome::Failure } else { Outcome::Ok })
    }

    /// Corpo cifrato dal telefono abbinato: accesso, chiave e nonce mai visto, altrimenti `Err`
    /// con la risposta già inviata.
    fn open_sealed(
        &mut self, stream: &mut TcpStream, head: &mut http::Head, deadline: Instant, max: usize,
    ) -> Result<Zeroizing<Vec<u8>>, Outcome> {
        if !self.access_ok(head) {
            return Err(self.refused(stream, true));
        }
        let plain = self.open_box(stream, head, deadline, max, true)?;
        self.last_seen = Instant::now();
        Ok(plain)
    }

    /// Una richiesta con il codice del telefono non è arrivata intera (vedi `MAX_STALLED`).
    fn stalled(&mut self, lost: Duration) -> Outcome {
        self.stalls.retain(|(at, _)| at.elapsed() < STALL_WINDOW);
        self.stalls.push_back((Instant::now(), lost));
        if self.stalls.iter().map(|(_, d)| *d).sum::<Duration>() > self.limits.stalled {
            Outcome::End(End::TooManyFailures)
        } else {
            Outcome::Ok
        }
    }

    /// `nonce (24 byte) || secretbox(contenuto)` con la chiave del QR. `from_phone`: la
    /// richiesta ha già il codice di accesso del telefono abbinato. Senza, un corpo troppo
    /// grande o che non arriva conta come tentativo non valido.
    fn open_box(
        &mut self, stream: &mut TcpStream, head: &mut http::Head, deadline: Instant, max: usize, from_phone: bool,
    ) -> Result<Zeroizing<Vec<u8>>, Outcome> {
        let since = Instant::now();
        let deadline = if max <= MAX_RECORD_BODY { deadline.min(since + SMALL_BODY_DEADLINE) } else { deadline };
        let body = {
            let wanted = || guard(&self.stop).is_none() && (self.hooks.alive)();
            http::read_body(&mut Incoming { stream, wanted: &wanted, deadline, last_byte: since, checked: since }, head, max, deadline)
        };
        let body = match body {
            Ok(b) => b,
            Err(http::HttpError::BodyTooLarge) if from_phone => {
                self.reply(stream, 413, "File troppo grande (massimo 50 MB).", Outcome::Ok);
                linger(stream);
                return Err(self.stalled(since.elapsed()));
            }
            // l'archivio si è bloccato mentre arrivava: meglio dirlo che chiudere e basta
            Err(http::HttpError::Io) if from_phone && !(self.hooks.alive)() => {
                let _ = stream.set_write_timeout(Some(POLL));
                return Err(self.reply(stream, 423, "Il computer ha bloccato l'archivio: non è stato salvato nulla.", Outcome::Locked));
            }
            Err(http::HttpError::Io) if from_phone => return Err(self.stalled(since.elapsed())),
            Err(http::HttpError::BodyTooLarge) => return Err(self.reply(stream, 413, "Richiesta non valida.", Outcome::Failure)),
            Err(http::HttpError::Io) => return Err(Outcome::Failure),
            Err(_) => return Err(self.reply(stream, 400, "Richiesta non valida.", Outcome::Ok)),
        };
        if body.len() < NONCE_LEN + TAG_LEN {
            return Err(self.reply(stream, 400, "Richiesta non valida.", Outcome::Failure));
        }
        let (nonce, sealed) = body.split_at(NONCE_LEN);
        let nonce: [u8; NONCE_LEN] = nonce.try_into().expect("lunghezza controllata");
        if self.seen_nonces.contains(&nonce) {
            // la stessa richiesta cifrata rimandata: qualcuno che ripete il traffico
            return Err(self.reply(stream, 409, "Richiesta già ricevuta.", Outcome::Replay));
        }
        let cipher = XSalsa20Poly1305::new(Key::from_slice(&self.secrets.key[..]));
        let Ok(plain) = cipher.decrypt(Nonce::from_slice(&nonce), sealed).map(Zeroizing::new) else {
            return Err(self.reply(stream, 400, "Richiesta non valida.", Outcome::Failure));
        };
        self.seen_nonces.insert(nonce);
        Ok(plain)
    }

    /// Quale scheda è aperta sul PC: `{"patient": {"id", "name", "birthDate", "allergies"} | null, "agenda": bool}`,
    /// cifrata. La pagina lo chiede ogni pochi secondi; non conta come attività.
    fn follow(&mut self, stream: &mut TcpStream, head: &mut http::Head, deadline: Instant) -> Outcome {
        if let Err(outcome) = self.open_sealed(stream, head, deadline, NONCE_LEN + TAG_LEN + 1) {
            return outcome;
        }
        let (mut patient, agenda) = {
            let f = guard(&self.follow);
            (f.current.clone(), f.agenda)
        };
        // nel registro prima di mandarla, una volta per ogni cambio di scheda
        let id = patient.as_ref().map(|t| t.id.clone());
        if id != self.shown {
            if id.as_deref().is_none_or(|id| (self.hooks.shown)(id)) {
                self.shown = id;
            } else {
                patient = None;
            }
        }
        let json = Zeroizing::new(serde_json::json!({ "patient": patient, "agenda": agenda }).to_string().into_bytes());
        let _ = http::respond(stream, 200, "application/octet-stream", &[], &seal(&self.secrets.key, &json));
        Outcome::Ok
    }

    /// Risposta già data a questo invio; `Err` se con lo stesso numero c'era altro.
    fn already_done(&self, id: &RequestId, digest: &[u8; 32]) -> Result<Option<Zeroizing<Vec<u8>>>, ()> {
        match self.done.iter().find(|d| d.id == *id) {
            Some(d) if d.digest == *digest => Ok(Some(d.reply.clone())),
            Some(_) => Err(()),
            None => Ok(None),
        }
    }

    fn remember(&mut self, id: RequestId, digest: [u8; 32], reply: Zeroizing<Vec<u8>>) {
        if self.done.len() == MAX_DONE {
            self.done.pop_front();
        }
        self.done.push_back(Done { id, digest, reply });
    }

    /// Richiesta che resta aperta fino alla fine del collegamento (risponde `run`). Una sola: se il
    /// telefono la rifà, quella di prima si chiude. Se la rete cade mentre è aperta il browser può
    /// rimandarla identica da solo: si rifiuta, ma non conta come tentativo, altrimenti un Wi-Fi
    /// instabile chiuderebbe il collegamento.
    fn wait_for_end(&mut self, mut stream: TcpStream, head: &mut http::Head, deadline: Instant) -> Outcome {
        if let Err(outcome) = self.open_sealed(&mut stream, head, deadline, NONCE_LEN + TAG_LEN + 1) {
            return if matches!(outcome, Outcome::Replay) { Outcome::Ok } else { outcome };
        }
        self.waiting = Some(stream);
        Outcome::Ok
    }

    /// `secretbox(numero dell'invio (16 byte) || tipo || lunghezza della scheda || scheda || lunghezza del nome || nome UTF-8 ||
    /// file)`: tipo e lunghezze sono di 1 byte.
    fn upload(&mut self, stream: &mut TcpStream, head: &mut http::Head, deadline: Instant) -> Outcome {
        let plain = match self.open_sealed(stream, head, deadline, MAX_BODY) {
            Ok(p) => p,
            Err(outcome) => return outcome,
        };
        let Some((id, item)) = plain.split_first_chunk::<16>().and_then(|(id, rest)| Some((*id, parse_item(rest)?))) else {
            return self.reply(stream, 400, "Richiesta non valida.", Outcome::Ok);
        };
        // senza il contenuto: riprovando, la foto ridimensionata può cambiare di qualche byte
        let digest = sha256(&plain[..plain.len() - item.file.len()]);
        if item.file.len() > MAX_FILE_BYTES {
            return self.reply(stream, 413, "File troppo grande (massimo 50 MB).", Outcome::Ok);
        }
        if matches!(item.kind, Kind::Photo | Kind::Paper) && crate::preview::sniff_ext(item.file) != Some("jpg") {
            return self.reply(stream, 415, "La foto non è arrivata come immagine JPEG. Riprova.", Outcome::Ok);
        }
        if !(self.hooks.alive)() {
            return self.reply(stream, 423, "Il computer ha bloccato l'archivio: il file non è stato salvato.", Outcome::Locked);
        }
        match self.already_done(&id, &digest) {
            Ok(Some(body)) => {
                let _ = http::respond(stream, 200, "application/json", &[], &body);
                return Outcome::Ok;
            }
            Ok(None) => {}
            Err(()) => return self.reply(stream, 400, "Richiesta non valida.", Outcome::Ok),
        }
        match (self.hooks.save)(item) {
            Ok(category) => {
                self.last_seen = Instant::now();
                self.changed(|s| {
                    s.received += 1;
                    s.patient = Some(item.patient.to_string());
                });
                let received = guard(&self.state).received;
                let body = format!("{{\"received\":{received},\"category\":\"{category}\"}}");
                self.remember(id, digest, Zeroizing::new(body.clone().into_bytes()));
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
        if let Ok(q) = serde_json::from_slice::<OutcomeQuery>(&plain) {
            let saved = unhex::<16>(&q.outcome_of).is_some_and(|id| self.done.iter().any(|d| d.id == *id));
            let json = if saved { &br#"{"saved":true}"#[..] } else { br#"{"saved":false}"# };
            let _ = http::respond(stream, 200, "application/octet-stream", &[], &seal(&self.secrets.key, json));
            return Outcome::Ok;
        }
        let id = serde_json::from_slice::<RequestMeta>(&plain).ok().and_then(|m| m.request_id);
        let id = match id.map(|h| unhex::<16>(&h)) {
            None => None,
            Some(Some(id)) => Some(*id),
            Some(None) => return self.reply(stream, 400, "Richiesta non valida.", Outcome::Ok),
        };
        let digest = sha256(&plain);
        if let Some(id) = &id {
            match self.already_done(id, &digest) {
                Ok(Some(json)) => {
                    let sealed = seal(&self.secrets.key, &json);
                    let _ = http::respond(stream, 200, "application/octet-stream", &[], &sealed);
                    return Outcome::Ok;
                }
                Ok(None) => {}
                Err(()) => return self.reply(stream, 400, "Richiesta non valida.", Outcome::Ok),
            }
        }
        match (self.hooks.record)(&plain) {
            Ok(reply) => {
                if let Some(patient) = reply.changed {
                    self.changed(|s| {
                        s.updates += 1;
                        s.patient = Some(patient);
                    });
                }
                let sealed = seal(&self.secrets.key, &reply.json);
                if let Some(id) = id {
                    self.remember(id, digest, reply.json);
                }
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

fn sha256(bytes: &[u8]) -> [u8; 32] {
    use sha2::Digest;
    sha2::Sha256::digest(bytes).into()
}

/// `tipo || lunghezza della scheda || scheda || lunghezza del nome || nome || file`.
fn parse_item(plain: &[u8]) -> Option<Received<'_>> {
    let (&kind, rest) = plain.split_first()?;
    let (patient, rest) = short_text(rest)?;
    let (name, file) = short_text(rest)?;
    Some(Received { kind: Kind::from_byte(kind)?, patient, name, file })
}

/// Testo UTF-8 preceduto dalla sua lunghezza in un byte, e quello che segue.
fn short_text(bytes: &[u8]) -> Option<(&str, &[u8])> {
    let (&len, rest) = bytes.split_first()?;
    let (text, rest) = rest.split_at_checked(usize::from(len))?;
    Some((std::str::from_utf8(text).ok()?, rest))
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
