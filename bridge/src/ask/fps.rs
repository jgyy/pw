//! The live frame-rate counter: how many frames the game drew over the last half second, written twice a second into
//! the small label the game always shows in the top left corner (its version number).
//!
//! It is measured and shown here, inside the game, so that it is right whether or not the bot runs. `PALBOT_FPS=0`
//! leaves the label as the game has it.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::ue::call;
use crate::ue::objects::{self, Ref};

/// How long the frames are counted at a time.
const SPAN: Duration = Duration::from_millis(500);
/// How often new labels are looked for.
const LOOK: Duration = Duration::from_secs(1);
/// The label's name and class.
const LABEL: (&str, &str) = ("RevisionText", "TextBlock");
/// How much larger than the version number the counter is shown.
const LARGER: f64 = 1.8;

/// The latest frame rate, as the bits of an `f64`.
static LATEST: AtomicU64 = AtomicU64::new(0);

/// What is counted at present.
struct Count {
    /// when the counting began, and the frames since
    since: Option<(Instant, u32)>,
    /// the labels found
    labels: Vec<Ref>,
    /// when they were last looked for
    looked: Option<Instant>,
}

/// What is counted.
static COUNT: Mutex<Count> = Mutex::new(Count { since: None, labels: Vec::new(), looked: None });

/// The latest frame rate measured (0 before the first).
pub fn latest() -> f64 {
    f64::from_bits(LATEST.load(Ordering::Relaxed))
}

/// Whether the counter is shown.
fn shown() -> bool {
    std::env::var("PALBOT_FPS").map_or(true, |v| v != "0")
}

/// Calls `function` of an object with `args`, whatever comes of it.
fn tell(object: objects::Object, function: &str, args: &Value) {
    let _ = args.as_object().map(|args| call::call(object, function, args));
}

/// Finds the labels: those `known` stay as they are, new ones are made easy to read. (There is one that is never shown,
/// which the game copies for every world entered: the label to write to is a new one each time.)
fn labels(known: &[Ref]) -> Vec<Ref> {
    let Some(class) = objects::class(LABEL.1) else { return Vec::new() };
    let found: Vec<_> = objects::of_class(class).into_iter().filter(|o| o.name().text() == LABEL.0).collect();
    for label in found.iter().filter(|o| !known.contains(&o.reference())) {
        tell(*label, "SetColorAndOpacity", &json!({ "InColorAndOpacity": { "SpecifiedColor": { "R": 1.0, "G": 1.0, "B": 1.0, "A": 1.0 } } }));
        tell(*label, "SetRenderTransformPivot", &json!({ "Pivot": { "X": 0.0, "Y": 0.0 } }));
        tell(*label, "SetRenderScale", &json!({ "Scale": { "X": LARGER, "Y": LARGER } }));
    }
    found.into_iter().map(|o| o.reference()).collect()
}

/// Counts a frame (once a frame, on the main thread).
pub fn frame() {
    let Ok(mut count) = COUNT.lock() else { return };
    let now = Instant::now();
    let Some((since, frames)) = count.since else {
        count.since = Some((now, 0));
        return;
    };
    let frames = frames + 1;
    let passed = now - since;
    if passed < SPAN {
        count.since = Some((since, frames));
        return;
    }
    let fps = f64::from(frames) / passed.as_secs_f64();
    count.since = Some((now, 0));
    LATEST.store(fps.to_bits(), Ordering::Relaxed);
    if !shown() {
        return;
    }
    if count.looked.is_none_or(|at| now - at >= LOOK) {
        count.looked = Some(now);
        count.labels = labels(&count.labels);
    }
    let text = json!({ "InText": format!("FPS {fps:.0}") });
    count.labels.iter().filter_map(|r| r.object()).for_each(|label| tell(label, "SetText", &text));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rate_is_that_of_the_frames_counted() {
        // (Fifty frames a second for a little over one span.)
        for _ in 0..32 {
            frame();
            std::thread::sleep(Duration::from_millis(20));
        }
        let fps = latest();
        assert!((25.0..=51.0).contains(&fps), "{fps}");
    }
}
