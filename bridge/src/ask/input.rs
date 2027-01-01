//! The keyboard, the walk and the look: what the bot presses is handed to the game's viewport by the function the
//! window hands it the player's own keys by (it offers each to the menus first, then to the player's controller), so it
//! arrives whether or not the window is in front.
//!
//! The game forgets what is pressed whenever a menu comes up or another window comes to the front; a key of the walk that
//! the bot goes on holding is pressed again then.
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
/// The keys of the walk, which are pressed again when the game has forgotten them, and how often that is looked at. (Not
/// the others: in a menu each press would count.)
const WALK: ([&str; 5], Duration) = (["W", "A", "S", "D", "LeftShift"], Duration::from_millis(250));
/// The keys that lead somewhere, each with how far from where the view looks that is, in degrees; and how far off the way wanted
/// the one that is pressed for it may be at the most, give or take so much: it does not go up and down at the edge of that.
const LEADS: ([(&str, f64); 4], f64, f64) = ([("W", 0.0), ("D", 90.0), ("S", 180.0), ("A", -90.0)], 67.5, 4.0);
/// How the view turns, as by a hand: how fast at the most, in degrees a second, and how soon it gets that fast and comes
/// to rest again, in degrees a second each second.
const TURN: (f64, f64) = (280.0, 800.0);
/// How near the view is to where it turns to when it is there, in degrees.
const THERE: f64 = 0.05;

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
    /// run to where this yaw leads for so many milliseconds, or as told next, with the keys that lead there as the view turns
    Head(f64, u64),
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
    /// the yaw that is run along, and until when
    head: Option<(f64, Instant)>,
    /// where the view turns to: yaw and pitch
    look: Option<[f64; 2]>,
    /// how fast the view turns (yaw and pitch), in degrees a second
    turns: [f64; 2],
    /// the player's controller
    controller: Option<Ref>,
    /// the game's viewport
    viewport: Option<Ref>,
    /// when the last frame was
    last: Option<Instant>,
    /// when it was last looked whether the game still knows the keys down
    known: Option<Instant>,
}

impl Held {
    /// Takes the bot's inputs.
    fn take(&mut self, inputs: Vec<Input>, now: Instant) {
        let time = |ms: u64| Duration::from_millis(ms).min(LONGEST);
        for input in inputs {
            // (Told to press or let go one of the keys itself, the bot leads.)
            if matches!(&input, Input::Hold(key, _) | Input::Release(key) if LEADS.0.iter().any(|(one, _)| one == key)) {
                self.head = None;
            }
            match input {
                Input::Tap(key) => self.asked.push((key, TAP)),
                // (One that has just been let go is pressed anew: told to stay down it would never come up in between.)
                Input::Hold(key, ms) => match self.keys.iter_mut().find(|(k, until)| *k == key && *until > now) {
                    Some((_, until)) => *until = now + time(ms),
                    None => self.asked.push((key, time(ms))),
                },
                Input::Release(key) => self.keys.iter_mut().filter(|(k, _)| *k == key).for_each(|(_, until)| *until = now),
                Input::Walk(way, ms) => self.walk = Some((way, now + time(ms))),
                Input::Head(yaw, ms) => self.head = Some((yaw, now + time(ms))),
                Input::Look(to) => self.look = Some(to),
                Input::Stop => {
                    self.keys.iter_mut().for_each(|(_, until)| *until = now);
                    self.asked.clear();
                    (self.walk, self.head, self.look) = (None, None, None);
                }
            }
        }
    }

    /// Holds the keys that lead where it runs to while the view looks along `view`, and lets go of the others.
    fn lead(&mut self, view: f64, now: Instant) {
        let Some((yaw, until)) = self.head.filter(|(_, until)| *until > now) else {
            self.head = None;
            return;
        };
        for (key, way) in LEADS.0 {
            let down = self.keys.iter_mut().find(|(one, until)| one == key && *until > now);
            let most = LEADS.1 + if down.is_some() { LEADS.2 } else { -LEADS.2 };
            match (turn(view + way, yaw).abs() < most, down) {
                (true, Some((_, over))) => *over = until,
                (true, None) => {
                    self.asked.retain(|(one, _)| one != key);
                    self.asked.push((key.to_string(), until - now));
                }
                (false, Some((_, over))) => *over = now,
                (false, None) => self.asked.retain(|(one, _)| one != key),
            }
        }
    }

    /// The keys to let go in this frame, and those to press. One that is let go is pressed again a frame later at the
    /// soonest: the game makes nothing of both at once.
    fn turn(&mut self, now: Instant) -> (Vec<String>, Vec<String>) {
        let (over, down) = std::mem::take(&mut self.keys).into_iter().partition::<Vec<_>, _>(|(_, until)| *until <= now);
        self.keys = down;
        let (later, soon) = std::mem::take(&mut self.asked).into_iter().partition::<Vec<_>, _>(|(key, _)| over.iter().any(|(old, _)| old == key));
        self.asked = later;
        self.keys.extend(soon.iter().map(|(key, time)| (key.clone(), now + *time)));
        (over.into_iter().map(|(key, _)| key).collect(), soon.into_iter().map(|(key, _)| key).collect())
    }
}

/// What is held.
static HELD: Mutex<Held> = Mutex::new(Held { keys: Vec::new(), asked: Vec::new(), walk: None, head: None, look: None, turns: [0.0; 2], controller: None, viewport: None, last: None, known: None });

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
    held.take(inputs, Instant::now());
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

/// Whether the game takes a key for up (when it does not tell, it is taken to know).
fn forgotten(controller: Object, key: &str) -> bool {
    let args = json!({ "Key": { "KeyName": key } });
    args.as_object().and_then(|args| call::call(controller, "IsInputKeyDown", args).ok()).is_some_and(|f| f.answers()["return"] == false)
}

/// Carries out what is due (once a frame, on the main thread, before the engine's tick).
pub fn due() {
    let Ok(mut held) = HELD.lock() else { return };
    let now = Instant::now();
    let passed = held.last.replace(now).map_or(0.0, |last| (now - last).as_secs_f64().min(0.1));
    if held.keys.is_empty() && held.asked.is_empty() && held.walk.is_none() && held.head.is_none() && held.look.is_none() {
        return;
    }
    let (Some(viewport), Some(controller)) = (kept(&mut held.viewport, "GameViewportClient"), kept(&mut held.controller, "PlayerController")) else { return };
    if held.known.is_none_or(|at| now - at > WALK.1) {
        held.known = Some(now);
        held.keys.iter().filter(|(key, _)| WALK.0.contains(&key.as_str()) && forgotten(controller, key)).for_each(|(key, _)| press(viewport, key, true));
    }
    if held.head.is_some() {
        if let Some(view) = read::path(controller, "ControlRotation.Yaw").ok().and_then(|v| v.as_f64()) {
            held.lead(view, now);
        }
    }
    let (over, soon) = held.turn(now);
    over.iter().for_each(|key| press(viewport, key, false));
    soon.iter().for_each(|key| press(viewport, key, true));
    if let Some([yaw, pitch]) = held.look {
        look(controller, &mut held, [yaw, pitch], passed);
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

/// How the view goes on turning when it is `off` its aim by so much (yaw and pitch, in degrees), turns at `speed` and has
/// `time` seconds: how far it turns, and how fast it turns then. It sets off gently, straight for its aim, and slows
/// down in time to come to rest there.
fn swing(off: [f64; 2], speed: [f64; 2], time: f64) -> ([f64; 2], [f64; 2]) {
    let (far, most) = (off[0].hypot(off[1]), TURN.1 * time);
    if far <= THERE || time <= 0.0 {
        return (if time > 0.0 { off } else { [0.0; 2] }, [0.0; 2]);
    }
    let wanted = (2.0 * TURN.1 * far).sqrt().min(TURN.0).min(far / time);
    let change = [0, 1].map(|i| off[i] / far * wanted - speed[i]);
    // (It may brake harder than it sets off, or it would swing past.)
    let slows = speed[0].hypot(speed[1]) > wanted;
    let share = (most * if slows { 4.0 } else { 1.0 } / change[0].hypot(change[1]).max(1e-9)).min(1.0);
    let speed = [0, 1].map(|i| speed[i] + change[i] * share);
    (speed.map(|v| v * time), speed)
}

/// Turns the view on towards `to`, as far as it gets in `time` seconds; done once it is there.
fn look(controller: Object, held: &mut Held, to: [f64; 2], time: f64) {
    let at = |name: &str| read::path(controller, &format!("ControlRotation.{name}")).ok().and_then(|v| v.as_f64()).unwrap_or_default();
    let (yaw, pitch) = (at("Yaw"), at("Pitch"));
    let off = [turn(yaw, to[0]), turn(pitch, to[1])];
    let (by, speed) = swing(off, held.turns, time);
    held.turns = speed;
    let args = json!({ "NewRotation": { "Pitch": pitch + by[1], "Yaw": yaw + by[0], "Roll": 0.0 } });
    let _ = args.as_object().map(|args| call::call(controller, "SetControlRotation", args));
    if off[0].hypot(off[1]) <= THERE {
        held.look = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inputs_read_from_json() {
        let v: Vec<Input> = serde_json::from_str(r#"[{"tap":"F"},{"hold":["LeftShift",500]},{"walk":[[1,0],250]},{"look":[90,-10]},{"head":[45,300]},"stop"]"#).unwrap();
        assert_eq!(v, [Input::Tap("F".into()), Input::Hold("LeftShift".into(), 500), Input::Walk([1.0, 0.0], 250), Input::Look([90.0, -10.0]), Input::Head(45.0, 300), Input::Stop]);
    }

    #[test]
    fn a_key_let_go_and_held_again_comes_up_in_between() {
        let now = Instant::now();
        let mut held = Held { keys: Vec::new(), asked: Vec::new(), walk: None, head: None, look: None, turns: [0.0; 2], controller: None, viewport: None, last: None, known: None };
        let (none, w) = (Vec::<String>::new(), vec!["W".to_string()]);
        held.take(vec![Input::Hold("W".into(), 400)], now);
        assert_eq!(held.turn(now), (none.clone(), w.clone()));
        held.take(vec![Input::Hold("W".into(), 400)], now);
        assert_eq!(held.turn(now), (none.clone(), none.clone()), "it stays down");
        held.take(vec![Input::Stop, Input::Hold("W".into(), 400)], now);
        assert_eq!(held.turn(now), (w.clone(), none.clone()), "up in one frame");
        assert_eq!(held.turn(now), (none.clone(), w.clone()), "and down in the next");
        assert_eq!(held.turn(now + Duration::from_millis(401)), (w, none), "until its time is over");
    }

    #[test]
    fn it_runs_where_it_is_told_to_while_the_view_turns() {
        let mut now = Instant::now();
        let mut held = Held { keys: Vec::new(), asked: Vec::new(), walk: None, head: None, look: None, turns: [0.0; 2], controller: None, viewport: None, last: None, known: None };
        let mut keys = |view: f64, inputs: Vec<Input>| {
            held.take(inputs, now);
            for _ in 0..3 {
                now += Duration::from_millis(16);
                held.lead(view, now);
                held.turn(now);
            }
            let mut down: Vec<String> = held.keys.iter().map(|(key, _)| key.clone()).collect();
            down.sort();
            down.concat()
        };
        assert_eq!(keys(0.0, vec![Input::Head(100.0, 900)]), "D");
        assert_eq!(keys(40.0, vec![]), "DW", "the view has turned half-way");
        assert_eq!(keys(98.0, vec![]), "W", "and looks there");
        assert_eq!(keys(98.0, vec![Input::Head(-90.0, 900)]), "S");
        assert_eq!(keys(98.0, vec![Input::Release("W".into()), Input::Hold("A".into(), 500)]).replace('S', ""), "A", "told the keys themselves it holds those");
        assert_eq!(keys(98.0, vec![Input::Stop]), "");
        let mut wavers = Held {
            keys: vec![("D".into(), now + LONGEST)],
            asked: Vec::new(),
            walk: None,
            head: Some((0.0, now + LONGEST)),
            look: None,
            turns: [0.0; 2],
            controller: None,
            viewport: None,
            last: None,
            known: None,
        };
        wavers.lead(-24.0, now);
        assert!(wavers.keys.iter().any(|(key, until)| key == "D" && *until > now), "a key at the edge of its range stays as it is");
    }

    #[test]
    fn the_view_sets_off_gently_and_comes_to_rest_on_its_aim() {
        for (aim, frame) in [([170.0, -12.0], 1.0 / 30.0), ([170.0, -12.0], 1.0 / 60.0), ([25.0, 4.0], 1.0 / 30.0)] {
            let (mut off, mut speed, mut time): ([f64; 2], [f64; 2], f64) = (aim, [0.0; 2], 0.0);
            while off[0].hypot(off[1]) > THERE {
                let (by, then) = swing(off, speed, frame);
                let (fast, before) = (then[0].hypot(then[1]), speed[0].hypot(speed[1]));
                assert!(fast <= TURN.0 + 1e-6 && fast - before <= TURN.1 * frame + 1e-6, "no jerk: {before} to {fast}");
                assert!(off[0] * (off[0] - by[0]) >= -1e-6, "it does not swing past");
                (off, speed, time) = ([off[0] - by[0], off[1] - by[1]], then, time + frame);
                assert!(time < 1.3, "nor take for ever");
            }
        }
        assert_eq!(swing([0.01, 0.0], [5.0, 0.0], 0.03), ([0.01, 0.0], [0.0; 2]));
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
