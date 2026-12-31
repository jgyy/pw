//! The keyboard, the walk and the look: what the bot presses is handed to the game's viewport by the function the
//! window hands it the player's own keys by (it offers each to the menus first, then to the player's controller), so it
//! arrives whether or not the window is in front.
//!
//! Nothing stays pressed for good: a walk and a key held down each end by themselves after the time the bot gave them, and
//! the bot renews them while it means them. A bot that is gone leaves a character standing, not one running off a cliff.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{json, Value};

use crate::ue::names::Name;
use crate::ue::objects::{self, Object, Ref};
use crate::ue::{at, call, read, symbols, write};

/// How long a key that is only pressed stays down (a few frames, so that the game sees it held).
const TAP: Duration = Duration::from_millis(90);
/// The longest anything is held without the bot asking again.
const LONGEST: Duration = Duration::from_secs(10);
/// Where the viewport's client keeps the window's viewport (`UGameViewportClient::Viewport`).
const VIEWPORT: usize = 0xe0;
/// How far the view turns in a second, in degrees.
const TURN: f64 = 540.0;

/// One input from the bot.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Input {
    /// press and release a key, by the engine's name for it (`F`, `SpaceBar`, `LeftMouseButton`)
    Tap(String),
    /// hold a key down for so many milliseconds, or longer when asked again
    Hold(String, u64),
    /// let a key go
    Release(String),
    /// walk this way (along the world's x and y, 1 at most) for so many milliseconds, or as told next
    Walk([f64; 2], u64),
    /// turn the view to this yaw and pitch, in degrees
    Look([f64; 2]),
    /// stand still and let everything go
    Stop,
}

/// What is held at present.
struct Held {
    /// the keys down, each with the time it is let go
    keys: Vec<(String, Instant)>,
    /// the keys asked for and not yet pressed, each with how long it is held
    asked: Vec<(String, Duration)>,
    /// the way walked, and until when
    walk: Option<([f64; 2], Instant)>,
    /// where the view turns to: yaw and pitch
    look: Option<[f64; 2]>,
    /// the player's controller
    controller: Option<Ref>,
    /// the game's viewport
    viewport: Option<Ref>,
    /// when the last frame was
    last: Option<Instant>,
}

/// What is held.
static HELD: Mutex<Held> = Mutex::new(Held { keys: Vec::new(), asked: Vec::new(), walk: None, look: None, controller: None, viewport: None, last: None });

/// `FInputKeyEventArgs`: a key event as the window hands it to the viewport.
#[repr(C)]
struct KeyEvent {
    /// the window's viewport (the engine reads it for every key the menus leave alone)
    viewport: usize,
    /// which player
    player: i32,
    /// which keyboard
    device: i32,
    /// the key's name
    key: Name,
    /// what the engine knows of the key (looked up by its name when null)
    details: [usize; 2],
    /// 0 pressed, 1 released
    event: i32,
    /// how far it is pressed
    amount: f32,
    /// a finger on a screen
    touch: bool,
}

/// Takes the bot's inputs: they are carried out from the next frame on.
pub fn send(inputs: Vec<Input>) -> Result<Value, String> {
    let mut held = HELD.lock().map_err(|_| "the inputs are broken")?;
    let now = Instant::now();
    let time = |ms: u64| Duration::from_millis(ms).min(LONGEST);
    for input in inputs {
        match input {
            Input::Tap(key) => held.asked.push((key, TAP)),
            Input::Hold(key, ms) => match held.keys.iter_mut().find(|(k, _)| *k == key) {
                Some((_, until)) => *until = now + time(ms),
                None => held.asked.push((key, time(ms))),
            },
            Input::Release(key) => held.keys.iter_mut().filter(|(k, _)| *k == key).for_each(|(_, until)| *until = now),
            Input::Walk(way, ms) => held.walk = Some((way, now + time(ms))),
            Input::Look(to) => held.look = Some(to),
            Input::Stop => {
                held.keys.iter_mut().for_each(|(_, until)| *until = now);
                held.asked.clear();
                (held.walk, held.look) = (None, None);
            }
        }
    }
    Ok(json!(held.keys.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>()))
}

/// The first live object of `class`, looked for again only when the one `known` is gone.
fn kept(known: &mut Option<Ref>, class: &str) -> Option<Object> {
    if let Some(object) = known.and_then(Ref::object) {
        return Some(object);
    }
    let found = objects::of_class(objects::class(class)?).into_iter().next()?;
    *known = Some(found.reference());
    Some(found)
}

/// The angle from `from` to `to` in degrees, the short way round.
fn turn(from: f64, to: f64) -> f64 {
    (to - from + 180.0).rem_euclid(360.0) - 180.0
}

/// Hands the viewport a key that goes down or up.
fn press(viewport: Object, key: &str, down: bool) {
    let Some(known) = symbols::get() else { return };
    // SAFETY: a pointer inside the live client.
    let window: usize = unsafe { at(viewport.0, VIEWPORT) };
    if window == 0 {
        return;
    }
    let event = KeyEvent { viewport: window, player: 0, device: 0, key: Name::of(key, false), details: [0; 2], event: i32::from(!down), amount: if down { 1.0 } else { 0.0 }, touch: false };
    // SAFETY: the function's own signature, on the main thread, with the game's live viewport.
    unsafe {
        let f: unsafe extern "C" fn(usize, *const KeyEvent) -> bool = std::mem::transmute(known.input_key);
        f(viewport.0, &event);
    }
}

/// Carries out what is due (once a frame, on the main thread, before the engine's tick).
pub fn due() {
    let Ok(mut held) = HELD.lock() else { return };
    let now = Instant::now();
    let passed = held.last.replace(now).map_or(0.0, |last| (now - last).as_secs_f64().min(0.1));
    if held.keys.is_empty() && held.asked.is_empty() && held.walk.is_none() && held.look.is_none() {
        return;
    }
    let (Some(viewport), Some(controller)) = (kept(&mut held.viewport, "GameViewportClient"), kept(&mut held.controller, "PlayerController")) else { return };
    let (over, down) = std::mem::take(&mut held.keys).into_iter().partition::<Vec<_>, _>(|(_, until)| *until <= now);
    held.keys = down;
    over.iter().for_each(|(key, _)| press(viewport, key, false));
    for (key, time) in std::mem::take(&mut held.asked) {
        press(viewport, &key, true);
        held.keys.push((key, now + time));
    }
    if let Some([yaw, pitch]) = held.look {
        look(controller, &mut held, [yaw, pitch], TURN * passed);
    }
    match held.walk {
        Some((_, until)) if until <= now => held.walk = None,
        Some(([x, y], _)) => {
            if let Some(pawn) = read::path(controller, "Pawn").ok().and_then(|p| write::object(&p).ok()) {
                let args = json!({ "WorldDirection": { "X": x, "Y": y, "Z": 0.0 }, "ScaleValue": 1.0 });
                let _ = args.as_object().map(|args| call::call(pawn, "AddMovementInput", args));
            }
        }
        None => {}
    }
}

/// Turns the view towards `to` by `most` degrees at most; done once it is there.
fn look(controller: Object, held: &mut Held, to: [f64; 2], most: f64) {
    let at = |name: &str| read::path(controller, &format!("ControlRotation.{name}")).ok().and_then(|v| v.as_f64()).unwrap_or_default();
    let (yaw, pitch) = (at("Yaw"), at("Pitch"));
    let (by_yaw, by_pitch) = (turn(yaw, to[0]), turn(pitch, to[1]));
    let args = json!({ "NewRotation": { "Pitch": pitch + by_pitch.clamp(-most, most), "Yaw": yaw + by_yaw.clamp(-most, most), "Roll": 0.0 } });
    let _ = args.as_object().map(|args| call::call(controller, "SetControlRotation", args));
    if by_yaw.abs() <= most && by_pitch.abs() <= most {
        held.look = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inputs_read_from_json() {
        let v: Vec<Input> = serde_json::from_str(r#"[{"tap":"F"},{"hold":["LeftShift",500]},{"walk":[[1,0],250]},{"look":[90,-10]},"stop"]"#).unwrap();
        assert_eq!(v, [Input::Tap("F".into()), Input::Hold("LeftShift".into(), 500), Input::Walk([1.0, 0.0], 250), Input::Look([90.0, -10.0]), Input::Stop]);
    }

    #[test]
    fn the_view_turns_the_short_way_round() {
        assert_eq!(turn(350.0, 10.0), 20.0);
        assert_eq!(turn(10.0, 350.0), -20.0);
        assert_eq!(turn(0.0, -10.0), -10.0);
    }

    #[test]
    fn a_key_event_is_laid_out_as_the_engine_s() {
        assert_eq!(std::mem::offset_of!(KeyEvent, device), 0x0c);
        assert_eq!(std::mem::offset_of!(KeyEvent, key), 0x10);
        assert_eq!(std::mem::offset_of!(KeyEvent, event), 0x28);
        assert_eq!(std::mem::offset_of!(KeyEvent, touch), 0x30);
        assert_eq!(std::mem::size_of::<KeyEvent>(), 0x38);
    }

    #[test]
    fn nothing_is_held_for_longer_than_the_longest() {
        send(vec![Input::Walk([1.0, 0.0], 3_600_000)]).unwrap();
        let (_, until) = HELD.lock().unwrap().walk.unwrap();
        assert!(until <= Instant::now() + LONGEST);
        send(vec![Input::Stop]).unwrap();
        assert!(HELD.lock().unwrap().walk.is_none());
    }
}
