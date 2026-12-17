//! Richieste HTTP arbitrarie al parser del server "Dal telefono" (`src/phone/http.rs`), l'unico
//! codice dell'app raggiungibile dalla rete senza credenziali. Cerca panic, letture fuori dai
//! limiti e violazioni delle regole che il server dà per scontate.

#![no_main]

use libfuzzer_sys::fuzz_target;
use std::io::Cursor;
use std::time::{Duration, Instant};

#[path = "../../src/phone/http.rs"]
#[allow(dead_code)]
mod http;

/// Limite del corpo più piccolo di quelli veri, così il fuzzer arriva anche al caso "troppo grande".
const MAX_BODY: usize = 64 * 1024;

fuzz_target!(|data: &[u8]| {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut stream = Cursor::new(data);
    let Ok(mut head) = http::read_head(&mut stream, deadline) else { return };

    assert!(head.path.starts_with('/'), "percorso senza '/': {:?}", head.path);
    assert!(!head.path.contains('?'), "query rimasta nel percorso");
    assert!(head.headers.iter().all(|(n, _)| !n.chars().any(|c| c.is_ascii_uppercase())), "nome non in minuscolo");
    assert!(head.headers.iter().filter(|(n, _)| n == "content-length").count() <= 1);
    assert!(head.headers.iter().all(|(n, _)| n != "transfer-encoding"));

    // gli accessori usati dal server per token e cookie
    let _ = head.query_param("t");
    let _ = head.cookie("s");
    let _ = head.header("host");

    if let Ok(body) = http::read_body(&mut stream, &mut head, MAX_BODY, deadline) {
        assert!(body.len() <= MAX_BODY);
        let declared = head.header("content-length").map_or(0, |v| v.trim().parse::<usize>().unwrap());
        assert_eq!(body.len(), declared, "corpo diverso da Content-Length");
    }
});
