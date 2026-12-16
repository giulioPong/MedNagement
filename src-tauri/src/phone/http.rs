//! HTTP/1.1 minimo per la pagina del telefono: una richiesta per connessione, niente
//! keep-alive, niente `Transfer-Encoding`, intestazioni al massimo `MAX_HEAD` byte. Basta per
//! un browser che apre una pagina e invia foto con `fetch()`, ed è abbastanza piccolo da
//! leggerlo tutto: niente server web come dipendenza.

use std::io::{self, Read, Write};
use std::time::Instant;

/// Riga di richiesta più intestazioni.
pub const MAX_HEAD: usize = 8 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub enum HttpError {
    /// Richiesta non valida o non supportata: si risponde 400.
    Malformed,
    /// Intestazioni o corpo oltre il limite: 431 o 413.
    HeadTooLarge,
    BodyTooLarge,
    /// Connessione chiusa, lenta oltre la scadenza o errore di rete: nessuna risposta.
    Io,
}

#[derive(Debug)]
pub struct Head {
    pub method: String,
    pub path: String,
    pub query: Option<String>,
    /// Nomi in minuscolo.
    pub headers: Vec<(String, String)>,
    /// Byte del corpo già letti insieme alle intestazioni.
    pub(super) rest: Vec<u8>,
}

impl Head {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }

    /// Valore di un parametro dell'indirizzo (`?t=...`), senza decodifica: i valori attesi
    /// sono esadecimali.
    pub fn query_param(&self, name: &str) -> Option<&str> {
        self.query.as_deref()?.split('&').find_map(|kv| kv.strip_prefix(name)?.strip_prefix('='))
    }

    pub fn cookie(&self, name: &str) -> Option<&str> {
        self.header("cookie")?.split(';').find_map(|kv| kv.trim().strip_prefix(name)?.strip_prefix('='))
    }

    fn content_length(&self) -> Result<usize, HttpError> {
        match self.header("content-length") {
            None => Ok(0),
            Some(v) => v.trim().parse().map_err(|_| HttpError::Malformed),
        }
    }
}

/// Legge riga di richiesta e intestazioni. Il corpo resta da leggere con `read_body`, così
/// una richiesta non autorizzata non arriva mai a caricare megabyte.
pub fn read_head(stream: &mut impl Read, deadline: Instant) -> Result<Head, HttpError> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    let end = loop {
        if let Some(i) = find(&buf, b"\r\n\r\n") {
            break i;
        }
        if buf.len() > MAX_HEAD {
            return Err(HttpError::HeadTooLarge);
        }
        if Instant::now() > deadline {
            return Err(HttpError::Io);
        }
        let n = stream.read(&mut chunk).map_err(|_| HttpError::Io)?;
        if n == 0 {
            return Err(HttpError::Io);
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    if end > MAX_HEAD {
        return Err(HttpError::HeadTooLarge);
    }
    let text = std::str::from_utf8(&buf[..end]).map_err(|_| HttpError::Malformed)?;
    let mut lines = text.split("\r\n");
    let mut parts = lines.next().unwrap_or("").split(' ');
    let (Some(method), Some(target), Some(version), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else {
        return Err(HttpError::Malformed);
    };
    if !version.starts_with("HTTP/1.") || !target.starts_with('/') {
        return Err(HttpError::Malformed);
    }
    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p, Some(q.to_string())),
        None => (target, None),
    };
    let mut headers = Vec::new();
    for line in lines {
        let (name, value) = line.split_once(':').ok_or(HttpError::Malformed)?;
        let name = name.to_ascii_lowercase();
        // il corpo a pezzi non serve a un browser che invia un Blob: rifiutarlo evita ambiguità
        if name == "transfer-encoding" {
            return Err(HttpError::Malformed);
        }
        headers.push((name, value.trim().to_string()));
    }
    // due Content-Length diversi: richiesta ambigua
    if headers.iter().filter(|(n, _)| n == "content-length").count() > 1 {
        return Err(HttpError::Malformed);
    }
    Ok(Head { method: method.to_string(), path: path.to_string(), query, headers, rest: buf[end + 4..].to_vec() })
}

/// Legge il corpo annunciato da `Content-Length`, al massimo `max` byte.
pub fn read_body(stream: &mut impl Read, head: &mut Head, max: usize, deadline: Instant) -> Result<Vec<u8>, HttpError> {
    let len = head.content_length()?;
    if len > max {
        return Err(HttpError::BodyTooLarge);
    }
    let mut body = std::mem::take(&mut head.rest);
    if body.len() > len {
        return Err(HttpError::Malformed); // dati dopo il corpo: una sola richiesta per connessione
    }
    body.reserve_exact(len - body.len());
    let mut chunk = [0u8; 64 * 1024];
    while body.len() < len {
        if Instant::now() > deadline {
            return Err(HttpError::Io);
        }
        let want = (len - body.len()).min(chunk.len());
        let n = stream.read(&mut chunk[..want]).map_err(|_| HttpError::Io)?;
        if n == 0 {
            return Err(HttpError::Io);
        }
        body.extend_from_slice(&chunk[..n]);
    }
    Ok(body)
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Risposta completa, con le intestazioni comuni: niente cache, niente riferimenti ad altri
/// siti, niente incorniciamento, connessione chiusa dopo la risposta.
pub fn respond(stream: &mut impl Write, status: u16, content_type: &str, extra: &[(&str, &str)], body: &[u8]) -> io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        413 => "Content Too Large",
        415 => "Unsupported Media Type",
        421 => "Misdirected Request",
        423 => "Locked",
        431 => "Request Header Fields Too Large",
        _ => "Internal Server Error",
    };
    let mut head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\
         Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\
         X-Frame-Options: DENY\r\n",
        body.len()
    );
    for (n, v) in extra {
        head.push_str(n);
        head.push_str(": ");
        head.push_str(v);
        head.push_str("\r\n");
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}
