//! What the bridge answers, read into models: a place in the world, an object with some of its values, a widget.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::base::{lenient, JsonExt};

/// A place in the world, in the engine's units (centimetres).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    /// east and west
    #[serde(alias = "X", deserialize_with = "lenient::float")]
    pub x: f64,
    /// north and south
    #[serde(alias = "Y", deserialize_with = "lenient::float")]
    pub y: f64,
    /// height
    #[serde(alias = "Z", deserialize_with = "lenient::float")]
    pub z: f64,
}

impl Place {
    /// Reads a vector of the engine's; none for anything that is not one.
    pub fn read(v: &Value) -> Option<Place> {
        v["X"].is_number().then(|| lenient::model(v))
    }

    /// As the engine takes a vector.
    pub fn vector(self) -> Value {
        json!({ "X": self.x, "Y": self.y, "Z": self.z })
    }

    /// How far another place is, on the ground.
    pub fn flat(self, to: Place) -> f64 {
        (to.x - self.x).hypot(to.y - self.y)
    }

    /// How far another place is, height counted.
    pub fn far(self, to: Place) -> f64 {
        self.flat(to).hypot(to.z - self.z)
    }

    /// How near the straight line from here to another place passes by a third, along the ground.
    pub fn passes(self, to: Place, by: Place) -> f64 {
        let (dx, dy) = (to.x - self.x, to.y - self.y);
        let along = ((by.x - self.x) * dx + (by.y - self.y) * dy) / (dx * dx + dy * dy).max(1.0);
        let along = along.clamp(0.0, 1.0);
        by.flat(Place { x: self.x + along * dx, y: self.y + along * dy, z: self.z })
    }

    /// The yaw to look at another place, in degrees.
    pub fn yaw(self, to: Place) -> f64 {
        (to.y - self.y).atan2(to.x - self.x).to_degrees()
    }

    /// The pitch to look at another place from eyes `eyes` above this one, in degrees.
    pub fn pitch(self, to: Place, eyes: f64) -> f64 {
        (to.z - self.z - eyes).atan2(self.flat(to).max(1.0)).to_degrees()
    }
}

/// An object of the game, with the values asked for.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Thing {
    /// how the bridge knows it
    #[serde(rename = "ref", deserialize_with = "lenient::string")]
    pub id: String,
    /// its class
    #[serde(deserialize_with = "lenient::string")]
    pub class: String,
    /// its name
    #[serde(deserialize_with = "lenient::string")]
    pub name: String,
    /// the values at the paths asked for, in order
    #[serde(deserialize_with = "lenient::any_list")]
    pub get: Vec<Value>,
}

impl Thing {
    /// The value at the `i`th path (null where there is none).
    pub fn value(&self, i: usize) -> &Value {
        self.get.get(i).unwrap_or(&Value::Null)
    }
}

/// The objects in an answer.
pub fn things(v: &Value) -> Vec<Thing> {
    v.list().iter().map(lenient::model).collect()
}

/// The reference in a value that is an object (none for null).
pub fn reference(v: &Value) -> Option<String> {
    v["ref"].as_str().map(str::to_string)
}

/// A text or button on screen.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Widget {
    /// how the bridge knows it
    #[serde(rename = "ref", deserialize_with = "lenient::string")]
    pub id: String,
    /// `text`, `button` or `input`
    #[serde(deserialize_with = "lenient::string")]
    pub kind: String,
    /// its class
    #[serde(deserialize_with = "lenient::string")]
    pub class: String,
    /// its name
    #[serde(deserialize_with = "lenient::string")]
    pub name: String,
    /// its text
    #[serde(deserialize_with = "lenient::string")]
    pub text: String,
    /// which of the widgets before it it is a part of (below 0: of none)
    #[serde(deserialize_with = "lenient::int")]
    pub within: i64,
    /// its middle, in pixels
    #[serde(deserialize_with = "lenient::pair")]
    pub at: Option<[f64; 2]>,
    /// its size, in pixels
    #[serde(deserialize_with = "lenient::pair")]
    pub size: Option<[f64; 2]>,
}

/// The widgets in an answer.
pub fn widgets(v: &Value) -> Vec<Widget> {
    v.list().iter().map(lenient::model).collect()
}

/// The inner part of a button that cannot be pressed by itself.
const INNER: &str = "CommonButtonInternalBase";

/// Whether a text is on screen (any case).
pub fn says(ui: &[Widget], text: &str) -> bool {
    ui.iter().any(|w| w.text.eq_ignore_ascii_case(text))
}

/// The button a text stands on: the smallest one whose area holds the middle of the last widget with that text (the
/// last is the one on top).
pub fn button<'a>(ui: &'a [Widget], text: &str) -> Option<&'a Widget> {
    let of = ui.iter().rposition(|w| w.text.eq_ignore_ascii_case(text))?;
    let [x, y] = ui[of].at?;
    let holds = |w: &Widget| {
        let (Some([bx, by]), Some([w, h])) = (w.at, w.size) else { return false };
        w > 0.0 && h > 0.0 && (bx - x).abs() <= w / 2.0 && (by - y).abs() <= h / 2.0
    };
    // (Something else may lie over it, such as the sign of a thing just picked up: the button is the one that belongs to the same
    // part of the screen as its text.)
    let above = |at: usize| std::iter::successors(Some(at), |at| usize::try_from(ui[*at].within).ok().filter(|up| up < at)).collect::<Vec<_>>();
    let own = above(of);
    let apart = |at: usize| above(at).iter().find_map(|up| own.iter().position(|o| o == up)).unwrap_or(usize::MAX);
    let area = |w: &Widget| w.size.map_or(f64::MAX, |[w, h]| w * h);
    let buttons = ui.iter().enumerate().filter(|(_, w)| w.kind == "button" && w.class != INNER && holds(w));
    buttons.min_by(|(a, v), (b, w)| apart(*a).cmp(&apart(*b)).then(area(v).total_cmp(&area(w)))).map(|(_, w)| w)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_read_and_measured() {
        let a = Place::read(&json!({"X": 0.0, "Y": 0.0, "Z": 0.0})).unwrap();
        let b = Place::read(&json!({"X": 300, "Y": 400, "Z": 1200})).unwrap();
        assert_eq!((a.flat(b), a.far(b)), (500.0, 1300.0));
        assert_eq!(a.yaw(Place { x: 0.0, y: 5.0, z: 0.0 }), 90.0);
        assert!(a.pitch(b, 0.0) > 60.0 && Place::read(&Value::Null).is_none());
        assert_eq!(b.vector()["Y"], 400.0);
    }

    #[test]
    fn a_line_passes_by_a_place() {
        let at = |x: f64, y: f64| Place { x, y, z: 0.0 };
        assert_eq!(at(0.0, 0.0).passes(at(100.0, 0.0), at(50.0, 30.0)), 30.0);
        assert_eq!(at(0.0, 0.0).passes(at(100.0, 0.0), at(-40.0, 30.0)), 50.0, "not behind its beginning");
        assert_eq!(at(0.0, 0.0).passes(at(0.0, 0.0), at(3.0, 4.0)), 5.0);
    }

    #[test]
    fn a_text_s_button_is_the_smallest_around_it() {
        let ui = widgets(&json!([
            {"ref": "1", "kind": "button", "class": "Row", "text": "", "at": [500, 100], "size": [900, 80]},
            {"ref": "2", "kind": "button", "class": INNER, "text": "", "at": [500, 100], "size": [90, 8]},
            {"ref": "3", "kind": "button", "class": "Page", "text": "", "at": [500, 500], "size": [1000, 1000]},
            {"ref": "4", "kind": "text", "text": "palbot", "at": [200, 110], "size": [50, 20]}
        ]));
        assert_eq!(button(&ui, "PALBOT").unwrap().id, "1");
        assert!(says(&ui, "palbot") && button(&ui, "other").is_none());
        // (The sign of a thing just picked up lies over the button of the screen of the dead, and is smaller.)
        let over = json!([
            {"ref": "screen", "kind": "widget", "within": -1},
            {"ref": "pack", "kind": "widget", "within": 0},
            {"ref": "sign", "kind": "button", "within": 1, "at": [100, 50], "size": [20, 20]},
            {"ref": "dead", "kind": "widget", "within": 0},
            {"ref": "rise", "kind": "button", "within": 3, "at": [100, 50], "size": [200, 20]},
            {"ref": "says", "kind": "text", "text": "Respawn", "within": 3, "at": [100, 50], "size": [80, 20]}
        ]);
        assert_eq!(button(&widgets(&over), "Respawn").unwrap().id, "rise");
    }

    #[test]
    fn objects_are_read() {
        let all = things(&json!([{"ref": "1.2.3", "class": "A_C", "name": "A", "get": [{"ref": "4.5.6"}, null]}]));
        assert_eq!(all[0].id, "1.2.3");
        assert_eq!(reference(all[0].value(0)).as_deref(), Some("4.5.6"));
        assert!(all[0].value(7).is_null() && things(&Value::Null).is_empty());
    }
}
