//! The bot's side of the bridge: HTTP to the library inserted into the game (`bridge/`, on `127.0.0.1:15542`).
//!
//! What is asked at once is answered in one frame of the game, so a look at the world is always of one moment. Every
//! answer is read into a model leniently ([`crate::base::lenient`]).

pub mod model;

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::base::{lenient, JsonExt, FASTER};
use model::{Thing, Widget};

/// The bridge's port unless told otherwise.
pub const DEFAULT_PORT: u16 = 15542;

/// What went wrong talking to the bridge.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum BridgeError {
    /// Nothing answered (the game is not running, is loading, or hangs).
    #[error("the game does not answer: {0}")]
    Unavailable(String),
    /// The bridge answered with an error.
    #[error("the bridge refused: {0}")]
    Refused(String),
}

/// The bridge's answer to `GET /`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Ping {
    /// the game's process id
    #[serde(deserialize_with = "lenient::int")]
    pub pid: i64,
    /// frames drawn so far
    #[serde(deserialize_with = "lenient::int")]
    pub frame: i64,
    /// the frame rate over the last half second
    #[serde(deserialize_with = "lenient::float")]
    pub fps: f64,
    /// whether the game's own loop runs with the bridge in it
    #[serde(deserialize_with = "lenient::flag")]
    pub ready: bool,
}

/// One input (what the bridge makes of each: `bridge/src/ask/input.rs`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Input {
    /// press and release a key, by the engine's name for it (`F`, `SpaceBar`, `LeftMouseButton`)
    Tap(&'static str),
    /// hold a key down for so many milliseconds
    Hold(&'static str, u64),
    /// let a key go
    Release(&'static str),
    /// run to where this yaw leads for so many milliseconds, with the keys that lead there as the view turns
    Head(f64, u64),
    /// turn the view to this yaw and pitch, in degrees
    Look([f64; 2]),
    /// let everything go
    Stop,
}

/// Up to how many milliseconds a key is held for what that does by itself, and not until it is told again.
const PRESS: u64 = 600;
/// The keys that move the character: how far it gets is a matter of the game's own clock.
const STEPS: [&str; 4] = ["W", "A", "S", "D"];

impl Input {
    /// The same by the game's own clock: a step takes less time when the game runs faster. (What is held on to, such as a walk, is held as
    /// long as before: a gap would stop the character. And how long a key has to be held for something else, such as sending out a Pal or
    /// opening a chest, the game measures by the real clock, however fast it runs.)
    fn paced(&self) -> Input {
        match self {
            Input::Hold(key, long) if *long <= PRESS && STEPS.contains(key) => Input::Hold(key, long / FASTER),
            Input::Head(yaw, long) if *long <= PRESS => Input::Head(*yaw, long / FASTER),
            input => input.clone(),
        }
    }
}

/// One thing asked of the game.
#[derive(Debug, Clone, PartialEq)]
pub struct Ask(Value);

impl Ask {
    /// The live objects of `class`, each with the values at `get`; near a place only (its x, y, z and how far) when `near` says.
    pub fn find(class: &str, get: &[&str], near: Option<[f64; 4]>) -> Ask {
        Ask(json!({ "find": { "class": class, "get": get, "near": near } }))
    }

    /// The values at some paths of one object.
    pub fn get(of: &str, get: &[&str]) -> Ask {
        Ask(json!({ "get": { "of": of, "get": get } }))
    }

    /// A function of the game's called on an object, with its parameters by name.
    pub fn call(of: &str, function: &str, args: Value) -> Ask {
        let args = if args.is_object() { args } else { Value::Object(Map::new()) };
        Ask(json!({ "call": { "of": of, "function": function, "args": args } }))
    }
}

/// The connection to the bridge.
#[derive(Debug, Clone)]
pub struct Bridge {
    /// where it listens
    addr: SocketAddr,
    /// how long a request may take
    timeout: Duration,
}

impl Bridge {
    /// The bridge on `127.0.0.1:port`.
    pub fn new(port: u16) -> Self {
        Bridge { addr: SocketAddr::from(([127, 0, 0, 1], port)), timeout: Duration::from_secs(15) }
    }

    /// One request, answered with JSON; an error status becomes [`BridgeError::Refused`].
    fn exchange(&self, method: &str, path: &str, body: &[u8]) -> Result<Value, BridgeError> {
        let unavailable = |e: std::io::Error| BridgeError::Unavailable(e.to_string());
        let mut stream = TcpStream::connect_timeout(&self.addr, Duration::from_secs(2)).map_err(unavailable)?;
        stream.set_read_timeout(Some(self.timeout)).map_err(unavailable)?;
        stream.set_write_timeout(Some(self.timeout)).map_err(unavailable)?;
        let head = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
        stream.write_all(head.as_bytes()).map_err(unavailable)?;
        stream.write_all(body).map_err(unavailable)?;
        let mut raw = Vec::new();
        stream.read_to_end(&mut raw).map_err(unavailable)?;
        let (status, body) = parse_response(&raw)?;
        let answer: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        if status == 200 {
            return Ok(answer);
        }
        let error = answer["error"].as_str().unwrap_or("no message").to_string();
        // (503: the game's thread did not come by, as in a loading screen.)
        Err(if status == 503 { BridgeError::Unavailable(error) } else { BridgeError::Refused(error) })
    }

    /// How the game is.
    pub fn ping(&self) -> Result<Ping, BridgeError> {
        self.exchange("GET", "/", b"").map(|v| lenient::model(&v))
    }

    /// Requests as the bridge spells them, each with its answer (`{"error": ..}` where one failed).
    pub fn raw(&self, asks: &Value) -> Result<Vec<Value>, BridgeError> {
        match self.exchange("POST", "/batch", asks.to_string().as_bytes())? {
            Value::Array(all) => Ok(all),
            other => Err(BridgeError::Refused(format!("not a list: {other}"))),
        }
    }

    /// Asks several things of one moment: as many answers as were asked for, null where one failed.
    pub fn ask(&self, asks: &[Ask]) -> Result<Vec<Value>, BridgeError> {
        let all = self.raw(&Value::Array(asks.iter().map(|a| a.0.clone()).collect()))?;
        Ok(as_many(all.into_iter().map(|v| if v.get("error").is_some() { Value::Null } else { v }).collect(), asks.len()))
    }

    /// The live objects of `class` (see [`Ask::find`]); none when the game has no such class now.
    pub fn find(&self, class: &str, get: &[&str], near: Option<[f64; 4]>) -> Result<Vec<Thing>, BridgeError> {
        Ok(self.ask(&[Ask::find(class, get, near)])?.first().map(model::things).unwrap_or_default())
    }

    /// The widget of `class` that is on screen, if one is (the game keeps hidden copies of many).
    pub fn shown(&self, class: &str) -> Result<Option<String>, BridgeError> {
        let all = self.raw(&json!([{ "find": { "class": class, "ask": ["IsVisible"] } }]))?;
        let shown = all.first().and_then(|all| all.list().iter().find(|w| w["ask"][0].flag()));
        Ok(shown.and_then(model::reference))
    }

    /// The values at some paths of one object, one for each: null when it is gone or has no such value.
    pub fn get(&self, of: &str, get: &[&str]) -> Result<Vec<Value>, BridgeError> {
        Ok(match self.ask(&[Ask::get(of, get)])?.into_iter().next() {
            Some(Value::Array(all)) => as_many(all, get.len()),
            _ => as_many(Vec::new(), get.len()),
        })
    }

    /// Calls a function; its answer (`return`) and what it filled in, by name.
    pub fn call(&self, of: &str, function: &str, args: Value) -> Result<Value, BridgeError> {
        let answer = self.raw(&json!([Ask::call(of, function, args).0]))?.into_iter().next().unwrap_or(Value::Null);
        match answer["error"].as_str() {
            Some(e) => Err(BridgeError::Refused(e.to_string())),
            None => Ok(answer),
        }
    }

    /// The texts and buttons on screen.
    pub fn ui(&self) -> Result<Vec<Widget>, BridgeError> {
        Ok(self.raw(&json!([{ "ui": {} }]))?.first().map(model::widgets).unwrap_or_default())
    }

    /// Hands the game inputs.
    pub fn input(&self, inputs: &[Input]) -> Result<(), BridgeError> {
        let inputs: Vec<Input> = inputs.iter().map(Input::paced).collect();
        self.raw(&json!([{ "input": inputs }])).map(|_| ())
    }
}

/// `n` values: those there are, and nulls for the rest, so that whoever asked can count on one for each question.
fn as_many(mut all: Vec<Value>, n: usize) -> Vec<Value> {
    all.resize(n, Value::Null);
    all
}

/// Splits a raw HTTP response into its status and body (the bridge always sends a Content-Length and closes).
fn parse_response(raw: &[u8]) -> Result<(u16, Vec<u8>), BridgeError> {
    let end = raw.windows(4).position(|w| w == b"\r\n\r\n").ok_or_else(|| BridgeError::Unavailable("incomplete answer".into()))?;
    let head = String::from_utf8_lossy(&raw[..end]);
    let status = head.split_whitespace().nth(1).and_then(|s| s.parse().ok()).ok_or_else(|| BridgeError::Unavailable(format!("bad status line: {head}")))?;
    Ok((status, raw[end + 4..].to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_press_is_shorter_when_the_game_runs_faster() {
        assert_eq!(Input::Hold("W", 200).paced(), Input::Hold("W", 200 / FASTER));
        assert_eq!(Input::Head(90.0, 300).paced(), Input::Head(90.0, 300 / FASTER));
        assert_eq!(Input::Head(90.0, 900).paced(), Input::Head(90.0, 900), "it goes on until it is told again");
        for key in ["LeftShift", "E", "F", "LeftMouseButton"] {
            assert_eq!(Input::Hold(key, 300).paced(), Input::Hold(key, 300));
        }
        assert_eq!(Input::Tap("F").paced(), Input::Tap("F"));
    }

    /// A bridge that answers one request with `status` and `body`.
    fn serve(status: &'static str, body: &'static str) -> Bridge {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            // (The whole request is read first: what is left unread when a socket closes takes the answer with it.)
            let mut seen = Vec::new();
            let mut buffer = [0u8; 4096];
            loop {
                let n = stream.read(&mut buffer).unwrap();
                seen.extend_from_slice(&buffer[..n]);
                let text = String::from_utf8_lossy(&seen).into_owned();
                let Some((head, rest)) = text.split_once("\r\n\r\n") else { continue };
                let length: usize = head.lines().find_map(|l| l.strip_prefix("Content-Length: ")).and_then(|l| l.parse().ok()).unwrap_or(0);
                if rest.len() >= length {
                    break;
                }
            }
            write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        });
        Bridge::new(port)
    }

    #[test]
    fn a_ping_reads_leniently() {
        let ping = serve("200 OK", r#"{"ok":true,"pid":7,"frame":12.0,"fps":59.5,"ready":true}"#).ping().unwrap();
        assert_eq!(ping, Ping { pid: 7, frame: 12, fps: 59.5, ready: true });
    }

    #[test]
    fn errors_are_told_apart() {
        assert!(matches!(serve("503 Unavailable", r#"{"error":"loading"}"#).ping(), Err(BridgeError::Unavailable(e)) if e == "loading"));
        assert!(matches!(serve("400 Bad", r#"{"error":"bad body"}"#).ping(), Err(BridgeError::Refused(e)) if e == "bad body"));
        assert!(matches!(serve("200 OK", r#"[{"error":"no function X"}]"#).call("a", "X", Value::Null), Err(BridgeError::Refused(e)) if e.contains('X')));
        assert_eq!(serve("200 OK", r#"[{"error":"gone"}]"#).get("a", &["b"]).unwrap(), [Value::Null]);
    }

    #[test]
    fn there_is_an_answer_for_every_question() {
        let bridge = serve("200 OK", r#"[{"error": "there is no PalPlayerCharacter"}]"#);
        assert_eq!(bridge.get("first:PalPlayerCharacter", &["A", "B"]).unwrap(), [Value::Null, Value::Null]);
        let bridge = serve("200 OK", "[[7]]");
        assert_eq!(bridge.get("1.1.1", &["A", "B"]).unwrap(), [json!(7), Value::Null]);
        let bridge = serve("200 OK", "[]");
        assert_eq!(bridge.ask(&[Ask::get("1.1.1", &["A"])]).unwrap(), [Value::Null]);
    }

    #[test]
    fn a_closed_port_is_unavailable() {
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        assert!(matches!(Bridge::new(port).ping(), Err(BridgeError::Unavailable(_))));
    }

    #[test]
    fn inputs_are_spelled_as_the_bridge_reads_them() {
        let all = [Input::Tap("F"), Input::Hold("W", 300), Input::Look([90.0, -10.0]), Input::Head(45.0, 300), Input::Stop];
        assert_eq!(json!(all), json!([{"tap":"F"},{"hold":["W",300]},{"look":[90.0,-10.0]},{"head":[45.0,300]},"stop"]));
    }
}
