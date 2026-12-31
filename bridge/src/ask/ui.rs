//! What is on screen: the texts and the buttons of every widget shown, and where they are.
//!
//! The widgets are walked from those put on the viewport down, as the engine nests them: a widget's own tree, a panel's
//! slots, the pages of a stack, the entries of a list. What is collapsed or hidden is left out with all it holds.

use serde::Serialize;
use serde_json::{Map, Value};

use crate::ue::objects::{self, Object};
use crate::ue::{at, call, read};

/// How deep widgets are followed.
const DEPTH: usize = 80;
/// The most widgets looked at.
const MOST: usize = 20_000;
/// The kinds of widgets told, by the class they derive from, first match first.
const TOLD: [(&str, &str); 9] = [
    ("CommonButtonBase", "button"),
    ("Button", "button"),
    ("CheckBox", "check"),
    ("EditableTextBox", "input"),
    // (The game's own, which does not derive from the engine's.)
    ("PalEditableTextBox", "input"),
    ("EditableText", "input"),
    ("MultiLineEditableTextBox", "input"),
    ("TextBlock", "text"),
    ("RichTextBlock", "text"),
];

/// A widget shown.
#[derive(Debug, Clone, Serialize)]
pub struct Shown {
    /// its reference
    #[serde(rename = "ref")]
    reference: String,
    /// `button`, `text`, `input`, `check`, or `widget` for one the game's designers made of others
    kind: &'static str,
    /// its class
    class: String,
    /// its name
    name: String,
    /// its text (empty for what has none)
    text: String,
    /// the place in the answer of the widget it lies in (-1: none)
    within: i32,
    /// the middle of it on the screen, as clicks are given
    at: [f64; 2],
    /// its size there
    size: [f64; 2],
}

/// The walk over the widgets.
struct Walk {
    /// what was found
    shown: Vec<Shown>,
    /// how many widgets were looked at
    looked: usize,
    /// the classes told, with their kind
    told: Vec<(Object, &'static str)>,
    /// the class of widgets made of others
    user: Option<Object>,
}

/// The objects a value names.
fn objects_in(value: &Value, into: &mut Vec<Object>) {
    match value {
        Value::Array(items) => items.iter().for_each(|v| objects_in(v, into)),
        Value::Object(o) => match o.get("ref") {
            Some(_) => into.extend(super::write::object(value).ok()),
            None => o.values().for_each(|v| objects_in(v, into)),
        },
        _ => {}
    }
}

/// Whether a widget is shown (its own setting; what it lies in has its own).
fn visible(widget: Object) -> bool {
    read::path(widget, "Visibility").map_or(true, |v| !matches!(v.as_str(), Some("Collapsed" | "Hidden")))
}

/// Where a widget was last drawn: its middle and its size.
fn place(widget: Object) -> ([f64; 2], [f64; 2]) {
    let Ok(frame) = call::call(widget, "GetCachedGeometry", &Map::new()) else { return Default::default() };
    let Some(addr) = frame.answer() else { return Default::default() };
    // SAFETY: an `FGeometry`: its size in its own measure, and further on the matrix and the shift that take a point of it to
    // the screen.
    let (size, turn, shift): ([f64; 2], [f32; 4], [f32; 2]) = unsafe { (at(addr, 0), at(addr, 0x24), at(addr, 0x34)) };
    let [a, b, c, d] = turn.map(f64::from);
    let (x, y) = (size[0] / 2.0, size[1] / 2.0);
    ([x * a + y * c + f64::from(shift[0]), x * b + y * d + f64::from(shift[1])], [size[0] * a, size[1] * d])
}

impl Walk {
    /// Looks at `widget` and at what it holds.
    fn look(&mut self, widget: Object, within: i32, depth: usize) {
        self.looked += 1;
        if depth > DEPTH || self.looked > MOST || !visible(widget) {
            return;
        }
        let mut within = within;
        let kind = self.told.iter().find(|(class, _)| widget.is(*class)).map(|(_, kind)| *kind);
        if let Some(kind) = kind.or_else(|| self.user.filter(|u| widget.is(*u)).map(|_| "widget")) {
            let text = read::path(widget, "Text").ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
            let (at, size) = place(widget);
            self.shown.push(Shown { reference: widget.reference().to_string(), kind, class: widget.class().name().text(), name: widget.name().text(), text, within, at, size });
            within = self.shown.len() as i32 - 1;
        }
        let mut below = Vec::new();
        for path in ["WidgetTree.RootWidget", "NamedSlotBindings", "DisplayedWidget", "EntryWidgetPool.ActiveWidgets"] {
            if let Ok(value) = read::path(widget, path) {
                objects_in(&value, &mut below);
            }
        }
        if let Ok(slots) = read::path(widget, "Slots") {
            let mut held = Vec::new();
            objects_in(&slots, &mut held);
            // (A switcher shows one of its children alone.)
            let active = read::path(widget, "ActiveWidgetIndex").ok().and_then(|v| v.as_u64()).map(|n| n as usize);
            let shown = held.iter().enumerate().filter(|(i, _)| active.is_none_or(|a| a == *i));
            for (_, slot) in shown {
                if let Ok(value) = read::path(*slot, "Content") {
                    objects_in(&value, &mut below);
                }
            }
        }
        for one in below {
            self.look(one, within, depth + 1);
        }
    }
}

/// Every text and button shown.
pub fn shown() -> Vec<Shown> {
    let told = TOLD.iter().filter_map(|(name, kind)| objects::class(name).map(|c| (c, *kind))).collect();
    let user = objects::class("UserWidget");
    let mut walk = Walk { shown: Vec::new(), looked: 0, told, user };
    for widget in user.map(objects::of_class).unwrap_or_default() {
        let on_screen = call::call(widget, "IsInViewport", &Map::new()).is_ok_and(|f| f.answers()["return"] == true);
        if on_screen {
            walk.look(widget, -1, 0);
        }
    }
    walk.shown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shown_widget_is_told_by_its_reference() {
        let one = Shown { reference: "1.2.3".into(), kind: "text", class: "TextBlock".into(), name: "T".into(), text: "Start".into(), within: -1, at: [1.0, 2.0], size: [3.0, 4.0] };
        let told = serde_json::to_value(one).unwrap();
        assert_eq!(told["ref"], "1.2.3");
        assert_eq!(told["at"][1], 2.0);
    }

    #[test]
    fn nothing_is_shown_without_a_game() {
        assert!(shown().is_empty());
    }
}
