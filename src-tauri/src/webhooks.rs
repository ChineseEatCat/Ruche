//! Webhooks reçus : petit serveur HTTP sur 127.0.0.1:8890 qui garde chaque requête (méthode, chemin, en-têtes,
//! corps) et répond 200. Joignable d'Internet seulement si l'utilisateur le partage (tunnel). Gardés en mémoire
//! seulement (100) : un webhook peut contenir des données de paiement ou des jetons, rien n'est écrit sur le disque.

use std::collections::VecDeque;
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Emitter};

pub const PORT: u16 = 8890;
const KEEP: usize = 100;
const MAX_HEAD: usize = 64 * 1024;
const MAX_BODY: usize = 1024 * 1024;

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Hook {
    id: u64,
    /// Millisecondes depuis 1970.
    time: u64,
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: String,
    size: usize,
}

#[derive(Default)]
struct State {
    stop: Option<Arc<AtomicBool>>,
    hooks: VecDeque<Hook>,
    next: u64,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

#[derive(Debug, PartialEq)]
enum Parsed {
    Incomplete,
    Bad,
    Done { method: String, path: String, headers: Vec<(String, String)>, body: Vec<u8> },
}

/// Requête HTTP/1.1 complète ? Corps par `Content-Length` ou `Transfer-Encoding: chunked`.
fn parse(buf: &[u8]) -> Parsed {
    let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") else {
        return if buf.len() > MAX_HEAD { Parsed::Bad } else { Parsed::Incomplete };
    };
    let head = String::from_utf8_lossy(&buf[..end]);
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (Some(method), Some(path)) = (first.next(), first.next()) else { return Parsed::Bad };
    let headers: Vec<(String, String)> = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).collect();
    let header = |name: &str| headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str());
    let rest = &buf[end + 4..];
    let body = if header("transfer-encoding").is_some_and(|v| v.eq_ignore_ascii_case("chunked")) {
        match dechunk(rest) {
            Some(b) => b,
            None => return if rest.len() > MAX_BODY { Parsed::Bad } else { Parsed::Incomplete },
        }
    } else {
        let len: usize = header("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
        if len > MAX_BODY {
            return Parsed::Bad;
        }
        if rest.len() < len {
            return Parsed::Incomplete;
        }
        rest[..len].to_vec()
    };
    Parsed::Done { method: method.to_string(), path: path.to_string(), headers, body }
}

/// Corps `chunked` complet (jusqu'au morceau de taille 0), sinon None.
fn dechunk(mut data: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let eol = data.windows(2).position(|w| w == b"\r\n")?;
        let size = usize::from_str_radix(String::from_utf8_lossy(&data[..eol]).split(';').next()?.trim(), 16).ok()?;
        data = &data[eol + 2..];
        if size == 0 {
            return Some(out);
        }
        if data.len() < size + 2 || out.len() + size > MAX_BODY {
            return None;
        }
        out.extend_from_slice(&data[..size]);
        data = &data[size + 2..];
    }
}

fn handle(mut stream: TcpStream) -> Option<Hook> {
    stream.set_read_timeout(Some(Duration::from_secs(10))).ok()?;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 16 * 1024];
    let parsed = loop {
        match parse(&buf) {
            Parsed::Incomplete => {}
            other => break other,
        }
        let n = stream.read(&mut chunk).ok().filter(|n| *n > 0)?;
        buf.extend_from_slice(&chunk[..n]);
    };
    let Parsed::Done { method, path, headers, body } = parsed else {
        let _ = stream.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return None;
    };
    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
    let time = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    Some(Hook { id: 0, time, method, path, headers, size: body.len(), body: String::from_utf8_lossy(&body).into_owned() })
}

#[tauri::command]
pub fn webhooks_start(app: AppHandle) -> Result<(), String> {
    let mut state = STATE.lock().unwrap();
    if state.stop.is_some() {
        return Ok(());
    }
    let listener = TcpListener::bind(("127.0.0.1", PORT)).map_err(|_| format!("port {PORT} déjà utilisé"))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let stop = Arc::new(AtomicBool::new(false));
    state.stop = Some(stop.clone());
    std::thread::spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((stream, _)) => {
                    let app = app.clone();
                    std::thread::spawn(move || {
                        let _ = stream.set_nonblocking(false);
                        let Some(mut hook) = handle(stream) else { return };
                        {
                            let mut state = STATE.lock().unwrap();
                            state.next += 1;
                            hook.id = state.next;
                            state.hooks.push_back(hook.clone());
                            while state.hooks.len() > KEEP {
                                state.hooks.pop_front();
                            }
                        }
                        let _ = app.emit_to("main", "webhook", hook);
                    });
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(150)),
                Err(_) => std::thread::sleep(Duration::from_millis(500)),
            }
        }
    });
    Ok(())
}

#[tauri::command]
pub fn webhooks_stop() {
    if let Some(stop) = STATE.lock().unwrap().stop.take() {
        stop.store(true, Ordering::Relaxed);
    }
}

#[derive(Serialize)]
pub struct WebhooksState {
    running: bool,
    port: u16,
    hooks: Vec<Hook>,
}

#[tauri::command]
pub fn webhooks_state() -> WebhooksState {
    let state = STATE.lock().unwrap();
    WebhooksState { running: state.stop.is_some(), port: PORT, hooks: state.hooks.iter().cloned().collect() }
}

#[tauri::command]
pub fn webhooks_clear() {
    STATE.lock().unwrap().hooks.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_requests() {
        assert_eq!(parse(b"POST /stripe HTTP/1.1\r\nHost: x\r\nContent-Length: 5\r\n\r\nab"), Parsed::Incomplete);
        let Parsed::Done { method, path, headers, body } = parse(b"POST /stripe?a=1 HTTP/1.1\r\nHost: x\r\nContent-Length: 5\r\n\r\nhello") else { panic!() };
        assert_eq!((method.as_str(), path.as_str(), headers[0].0.as_str(), body.as_slice()), ("POST", "/stripe?a=1", "Host", &b"hello"[..]));
        let Parsed::Done { body, .. } = parse(b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2;x\r\nde\r\n0\r\n\r\n") else { panic!() };
        assert_eq!(body, b"abcde");
        assert_eq!(parse(b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nab"), Parsed::Incomplete);
        assert_eq!(parse(b"GARBAGE\r\n\r\n"), Parsed::Bad);
        assert_eq!(parse(format!("POST / HTTP/1.1\r\nContent-Length: {}\r\n\r\n", MAX_BODY + 1).as_bytes()), Parsed::Bad);
    }

    #[test]
    fn real_server() {
        // Serveur réel sur un port libre : réponse 200 et requête lue en entier, même envoyée en deux fois
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let t = std::thread::spawn(move || handle(listener.accept().unwrap().0));
        let mut c = TcpStream::connect(addr).unwrap();
        c.write_all(b"POST /hook HTTP/1.1\r\nContent-Type: application/json\r\nContent-Length: 11\r\n\r\n{\"a\":").unwrap();
        std::thread::sleep(Duration::from_millis(50));
        c.write_all(b"\"bcd\"}").unwrap();
        let mut reply = String::new();
        c.read_to_string(&mut reply).unwrap();
        let hook = t.join().unwrap().unwrap();
        assert!(reply.starts_with("HTTP/1.1 200"));
        assert_eq!((hook.path.as_str(), hook.body.as_str(), hook.size), ("/hook", "{\"a\":\"bcd\"}", 11));
    }
}
