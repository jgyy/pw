//! What the bot can ask for, each answered on the game's main thread; a batch in one frame, in order.
//!
//! `ui`: the widgets shown; `input`: keys, the walk and the look; `fps`: the live frame-rate counter.

pub mod fps;
pub mod input;
pub mod ui;

use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::ue::objects::{self, Object};
use crate::ue::{call, fields, read, write};
use input::Input;

/// The most objects one search tells of, unless it says otherwise.
const MOST: usize = 2000;

/// One request.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    /// the live objects of a class, each with the values at some paths
    Find {
        /// the class (those derived from it too)
        class: String,
        /// the paths read of each
        #[serde(default)]
        get: Vec<String>,
        /// the functions without parameters called on each, their answers told
        #[serde(default)]
        ask: Vec<String>,
        /// only actors this near a place: its x, y and z, and how far from it
        near: Option<[f64; 4]>,
        /// the most told of
        most: Option<usize>,
    },
    /// values of one object
    Get {
        /// the object (see [`write::object`])
        of: Value,
        /// the paths read
        get: Vec<String>,
    },
    /// a function called
    Call {
        /// the object it is called on
        of: Value,
        /// its name
        function: String,
        /// its parameters by name
        #[serde(default)]
        args: Map<String, Value>,
    },
    /// what a class or structure is made of (`class`), or the class of an object (`of`)
    Describe {
        /// the object
        of: Option<Value>,
        /// the class, structure or enumeration by name
        class: Option<String>,
    },
    /// the texts and buttons shown
    Ui {},
    /// keys, the walk and the look
    Input(Vec<Input>),
}

/// The value at `path`, or null where the object has none.
fn told(of: Object, path: &str) -> Value {
    read::path(of, path).unwrap_or(Value::Null)
}

/// Whether an actor stands within `near` (a place's x, y and z, and how far from it).
fn within(actor: Object, near: [f64; 4]) -> bool {
    let Ok(at) = read::path(actor, "RootComponent.RelativeLocation") else { return false };
    let off = |axis: &str, i: usize| at[axis].as_f64().map(|v| v - near[i]);
    matches!((off("X", 0), off("Y", 1), off("Z", 2)), (Some(x), Some(y), Some(z)) if x * x + y * y + z * z <= near[3] * near[3])
}

/// What can be told of something by what it is made of.
#[derive(Debug, PartialEq)]
enum Shape {
    /// an enumeration: its names
    Enum,
    /// a class, a structure or a function: its properties and functions
    Struct,
    /// any other object: what its class is made of
    Thing,
}

impl Shape {
    /// That of an object whose class is called `class`.
    fn of(class: &str) -> Shape {
        match class {
            _ if class.ends_with("Enum") => Shape::Enum,
            _ if ["Class", "Struct", "Function"].iter().any(|kind| class.ends_with(kind)) => Shape::Struct,
            _ => Shape::Thing,
        }
    }
}

impl Op {
    /// Answers it (on the main thread).
    fn run(self) -> Result<Value, String> {
        match self {
            Op::Find { class, get, ask, near, most } => {
                let of = objects::class(&class).ok_or_else(|| format!("no class {class}"))?;
                let one = |o: Object| {
                    let mut all = read::object(o);
                    let values: Vec<Value> = get.iter().map(|p| told(o, p)).collect();
                    let answers: Vec<Value> = ask.iter().map(|f| call::call(o, f, &Map::new()).map_or(Value::Null, |f| f.answers()["return"].clone())).collect();
                    if let Some(all) = all.as_object_mut() {
                        all.insert("get".into(), values.into());
                        all.insert("ask".into(), answers.into());
                    }
                    all
                };
                Ok(objects::of_class(of).into_iter().filter(|o| near.is_none_or(|n| within(*o, n))).take(most.unwrap_or(MOST)).map(one).collect::<Vec<_>>().into())
            }
            Op::Get { of, get } => {
                let of = write::object(&of)?;
                get.iter().map(|p| read::path(of, p)).collect::<Result<Vec<_>, _>>().map(Value::from)
            }
            Op::Call { of, function, args } => call::call(write::object(&of)?, &function, &args).map(|f| f.answers()),
            Op::Describe { of, class } => {
                let what = match (of, class) {
                    (Some(of), _) => write::object(&of)?.class(),
                    (None, Some(name)) => objects::class(&name).or_else(|| objects::named(&name)).ok_or_else(|| format!("nothing is named {name}"))?,
                    _ => return Err("give one of `of` and `class`".into()),
                };
                match Shape::of(&what.class().name().text()) {
                    Shape::Enum => Ok(json!(fields::enum_names(what))),
                    Shape::Struct => Ok(read::describe(what)),
                    // (A thing that goes by that name: read as a class its memory leads round and round.)
                    Shape::Thing => Ok(read::describe(what.class())),
                }
            }
            Op::Ui {} => serde_json::to_value(ui::shown()).map_err(|e| e.to_string()),
            Op::Input(inputs) => input::send(inputs),
        }
    }
}

/// Answers a batch: each request's answer, or `{error}`.
pub fn run(batch: Vec<Op>) -> Vec<Value> {
    batch.into_iter().map(|op| crate::guard("op", Err("the bridge failed (see its log)".into()), || op.run()).unwrap_or_else(|e| json!({ "error": e }))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_has_a_make_up_of_its_own_is_read_as_such() {
        for class in ["Class", "BlueprintGeneratedClass", "WidgetBlueprintGeneratedClass", "ScriptStruct", "UserDefinedStruct", "Function"] {
            assert_eq!(Shape::of(class), Shape::Struct);
        }
        assert_eq!(Shape::of("UserDefinedEnum"), Shape::Enum);
        assert_eq!(Shape::of("PalPartnerSkillParameterComponent"), Shape::Thing);
    }

    #[test]
    fn requests_read_from_json() {
        let text = r#"[{"find":{"class":"PalCharacter","get":["Mesh"]}},{"get":{"of":"world","get":["a.b"]}},{"call":{"of":"1.2.3","function":"Jump"}},{"ui":{}},{"input":[{"tap":"F"}]}]"#;
        let batch: Vec<Op> = serde_json::from_str(text).unwrap();
        assert_eq!(batch.len(), 5);
        // (There is no engine here: the first four are errors or empty, and none brings the rest down.)
        let answers = run(batch);
        assert!(answers[0]["error"].as_str().unwrap().contains("PalCharacter"));
        assert_eq!(answers[3], json!([]));
        assert_eq!(answers[4], json!([]));
    }
}
