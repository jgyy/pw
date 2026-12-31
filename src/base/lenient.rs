//! Serde readers for the bridge's JSON, as forgiving as [`JsonExt`]: the models derive `Deserialize` with
//! `#[serde(default)]` (a field left out takes its default) and name one of these with `deserialize_with` on each
//! field, so that a field of another type than expected (a number sent as a float or a string, a flag as 0 or 1, a
//! list as null, an object as nothing at all) reads as its default instead of failing the whole answer. One odd field
//! never blanks the bot's view of the game.
//!
//! Scalars are read through `JsonExt` (`int`, `float`, `flag` ...); a nested model through [`Obj`], which reads an
//! object as the model and anything else as nothing.

use std::fmt;
use std::marker::PhantomData;

use serde::de::value::MapAccessDeserializer;
use serde::de::{DeserializeOwned, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use super::JsonExt;

/// A model read from a part of an answer: its default when that part is not an object at all.
pub fn model<T: DeserializeOwned + Default>(v: &Value) -> T {
    Obj::<T>::deserialize(v).ok().and_then(|o| o.0).unwrap_or_default()
}

/// The field as it came, whatever its type.
fn any<'de, D: Deserializer<'de>>(d: D) -> Result<Value, D::Error> {
    Value::deserialize(d)
}

/// A whole number, as [`JsonExt::int`] reads one (a float towards zero, a bool, a string of digits; 0 otherwise).
pub fn int<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
    Ok(any(d)?.int())
}

/// A whole number when it is one; `None` for null and anything else.
pub fn int_opt<'de, D: Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
    Ok(any(d)?.as_i64())
}

/// A number as a float (0.0 for anything that is not a number).
pub fn float<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    Ok(any(d)?.float())
}

/// The items of a list as they came (open JSON: event arguments); none for anything that is not a list.
pub fn any_list<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Value>, D::Error> {
    Ok(any(d)?.list().to_vec())
}

/// True only for `true` and numbers other than 0.
pub fn flag<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(any(d)?.flag())
}

/// A string; "" for anything that is not one.
pub fn string<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(any(d)?.s().to_string())
}

/// A pair of numbers sent as `[a, b]` (more items ignored); `None` for anything shorter.
pub fn pair<'de, D: Deserializer<'de>>(d: D) -> Result<Option<[f64; 2]>, D::Error> {
    Ok(match any(d)?.list() {
        [a, b, ..] => Some([a.float(), b.float()]),
        _ => None,
    })
}

/// What comes in place of a nested model: `Some` for an object read as `T`, `None` for null and anything else.
pub struct Obj<T>(pub Option<T>);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Obj<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(ObjVisitor::<T>(PhantomData)).map(Obj)
    }
}

/// The scalars that stand in for a model: each reads as nothing.
macro_rules! nothing_for_scalars {
    () => {
        fn visit_bool<E: serde::de::Error>(self, _: bool) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_i64<E: serde::de::Error>(self, _: i64) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_u64<E: serde::de::Error>(self, _: u64) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_f64<E: serde::de::Error>(self, _: f64) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_str<E: serde::de::Error>(self, _: &str) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
    };
}

/// Every item of a list read and dropped (it stands where something else was wanted).
fn drain_seq<'de, A: SeqAccess<'de>>(mut seq: A) -> Result<(), A::Error> {
    while seq.next_element::<IgnoredAny>()?.is_some() {}
    Ok(())
}

/// Reads an object as `T` and anything else as `None`.
struct ObjVisitor<T>(PhantomData<T>);

impl<'de, T: Deserialize<'de>> Visitor<'de> for ObjVisitor<T> {
    type Value = Option<T>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("an object (or anything, read as nothing)")
    }

    nothing_for_scalars!();

    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
        drain_seq(seq)?;
        Ok(None)
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
        T::deserialize(MapAccessDeserializer::new(map)).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A field default other than zero.
    fn two() -> i64 {
        2
    }

    #[derive(Debug, Default, PartialEq, Deserialize)]
    #[serde(default)]
    struct Spot {
        #[serde(deserialize_with = "int")]
        x: i64,
        #[serde(deserialize_with = "string")]
        kind: String,
        #[serde(default = "two", deserialize_with = "int")]
        w: i64,
    }

    #[test]
    fn what_comes_in_another_shape_reads_as_a_default() {
        assert_eq!(model::<Spot>(&json!({"x": 2.7, "kind": 5, "extra": {"ignored": true}})), Spot { x: 2, kind: String::new(), w: 2 });
        assert_eq!(model::<Spot>(&json!({"x": "4", "w": null})), Spot { x: 4, kind: String::new(), w: 0 });
        for odd in [json!(null), json!("a spot"), json!([1, [2]]), json!(3), json!(true)] {
            assert_eq!(model::<Spot>(&odd), Spot::default());
            assert!(Obj::<Spot>::deserialize(&odd).unwrap().0.is_none());
        }
        assert_eq!(Obj::<Spot>::deserialize(&json!({"x": 1})).unwrap().0.map(|s| s.x), Some(1));
    }
}
