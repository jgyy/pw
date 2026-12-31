//! The bridge's HTTP server: `127.0.0.1`, port `$PALBOT_PORT` (15542 by default), one request per connection, JSON in
//! and out.
//!
//! | Request | Answer |
//! |---|---|
//! | `GET /` | `{ok, bridge, version, pid, frame, fps, ready, objects}`: at once, from the server's own thread |
//! | `POST /batch` `[OP, ...]` | `[ANSWER \| {error}, ...]`: all in one frame (see [`crate::ask::Op`]) |
//!
//! Errors answer `{error}` with status 400 (a bad request), 404 or 503 (the main thread did not come by: the game is
//! loading, or hangs).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

use serde_json::{json, Value};

use crate::ask;
use crate::jobs::MAIN;
use crate::ue::{objects, symbols};

/// The port when `PALBOT_PORT` does not say.
const DEFAULT_PORT: u16 = 15542;
/// How long a request waits for the main thread.
const WAIT: Duration = Duration::from_secs(10);
/// The largest body accepted.
const MAX_BODY: usize = 4 << 20;

/// Starts the server on its own thread.
pub fn spawn() {
    let port = std::env::var("PALBOT_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(DEFAULT_PORT);
    let started = std::thread::Builder::new().name("palbridge-http".into()).spawn(move || {
        let listener = listen(port);
        crate::log!("server: listening on 127.0.0.1:{port}");
        for stream in listener.incoming().flatten() {
            let _ = std::thread::Builder::new().name("palbridge-req".into()).spawn(move || crate::guard("request", (), || serve(stream)));
        }
    });
    if let Err(e) = started {
        crate::log!("server: no thread: {e}");
    }
}

/// Listens on `port`, as soon as it is free (a game that was just stopped may hold it a moment longer).
fn listen(port: u16) -> TcpListener {
    let mut told = false;
    loop {
        match TcpListener::bind(("127.0.0.1", port)) {
            Ok(listener) => return listener,
            Err(e) if !told => {
                crate::log!("server: cannot listen on {port} yet: {e}");
                told = true;
            }
            Err(_) => {}
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// A parsed request.
struct Request {
    /// `GET` or `POST`
    method: String,
    /// the path
    path: String,
    /// whether a web page sent it (it has an `Origin`)
    from_a_page: bool,
    /// the body
    body: Vec<u8>,
}

/// Reads one request from `stream`.
fn read_request(stream: &TcpStream) -> Option<Request> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut parts = line.split_whitespace();
    let (method, path) = (parts.next()?.to_string(), parts.next()?.to_string());
    let (mut length, mut from_a_page) = (0usize, false);
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).ok()? == 0 || header.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            match name.trim().to_ascii_lowercase().as_str() {
                "content-length" => length = value.trim().parse().ok()?,
                "origin" => from_a_page = true,
                _ => {}
            }
        }
    }
    if length > MAX_BODY {
        return None;
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    Some(Request { method, path, from_a_page, body })
}

/// Answers one connection.
fn serve(mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let Some(req) = read_request(&stream) else { return };
    let (status, body) = match route(&req) {
        Ok(v) => (200, v),
        Err((status, msg)) => (status, json!({ "error": msg })),
    };
    let text = body.to_string();
    let _ = write!(stream, "HTTP/1.1 {status} -\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len());
}

/// Answers a request; a failure is its status and a message.
fn route(req: &Request) -> Result<Value, (u16, String)> {
    if req.from_a_page {
        return Err((403, "not for web pages".into()));
    }
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/") => Ok(json!({
            "ok": true,
            "bridge": "palbridge",
            "version": env!("CARGO_PKG_VERSION"),
            "pid": std::process::id(),
            "frame": MAIN.runs(),
            "fps": ask::fps::latest(),
            "ready": symbols::get().is_some(),
            "objects": objects::count(),
        })),
        ("POST", "/batch") => {
            let batch: Vec<ask::Op> = serde_json::from_slice(&req.body).map_err(|e| (400, format!("bad body: {e}")))?;
            MAIN.ask(WAIT, move || ask::run(batch)).map(Value::from).ok_or((503, "the game's main thread did not come by".into()))
        }
        _ => Err((404, format!("no {} {}", req.method, req.path))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A request with this method, path and body.
    fn req(method: &str, path: &str, body: &str) -> Request {
        Request { method: method.into(), path: path.into(), from_a_page: false, body: body.as_bytes().to_vec() }
    }

    #[test]
    fn the_ping_answers_without_a_game() {
        let v = route(&req("GET", "/", "")).unwrap();
        assert_eq!((v["bridge"].as_str(), v["ready"].as_bool()), (Some("palbridge"), Some(false)));
    }

    #[test]
    fn unknown_paths_bad_bodies_and_web_pages_are_refused() {
        assert_eq!(route(&req("GET", "/nope", "")).unwrap_err().0, 404);
        assert_eq!(route(&req("POST", "/batch", "{")).unwrap_err().0, 400);
        assert_eq!(route(&Request { from_a_page: true, ..req("GET", "/", "") }).unwrap_err().0, 403);
    }
}
