//! The engine's values as JSON.
//!
//! An object is `{ref, class, name}` (its properties are asked for by path), a structure an object of its fields, an
//! enumeration's number its name, a text or string itself. What cannot be told is null.

use serde_json::{json, Map, Value};

use super::fields::{self, Field, Kind};
use super::names::Name;
use super::objects::{self, Array, Object};
use super::{at, symbols};

/// How deep structures within structures are told.
const DEPTH: usize = 6;
/// How many items of a row, a set or a map are told.
const MOST: usize = 4096;

/// What the bot is told of an object.
pub fn object(o: Object) -> Value {
    json!({ "ref": o.reference().to_string(), "class": o.class().name().text(), "name": o.name().text() })
}

/// The string at `addr` (an `FString`).
///
/// # Safety
/// `addr` must be a string of the engine's.
pub unsafe fn string(addr: usize) -> String {
    let chars: Array = at(addr, 0);
    let count = (chars.count.max(1) - 1) as usize;
    String::from_utf16_lossy(&(0..count).map(|i| at::<u16>(chars.data, 2 * i)).collect::<Vec<_>>())
}

/// The text at `addr` (an `FText`), as it is shown.
///
/// # Safety
/// `addr` must be a text of the engine's; on the main thread.
pub unsafe fn text(addr: usize) -> String {
    let Some(known) = symbols::get() else { return String::new() };
    if at::<usize>(addr, 0) == 0 {
        return String::new();
    }
    let shown: unsafe extern "C" fn(usize) -> usize = std::mem::transmute(known.text_string);
    string(shown(addr))
}

/// A whole number of `size` bytes at `addr`.
///
/// # Safety
/// `addr` must hold one.
pub unsafe fn integer(addr: usize, size: usize, signed: bool) -> i64 {
    match (size, signed) {
        (1, true) => at::<i8>(addr, 0).into(),
        (1, false) => at::<u8>(addr, 0).into(),
        (2, true) => at::<i16>(addr, 0).into(),
        (2, false) => at::<u16>(addr, 0).into(),
        (4, true) => at::<i32>(addr, 0).into(),
        (4, false) => at::<u32>(addr, 0).into(),
        _ => at(addr, 0),
    }
}

/// Whether entry `i` of a set or map is in use: its bit in the array of bits at `bits` (four words in place, or more elsewhere).
///
/// # Safety
/// `bits` must be a `TBitArray` of the engine's of more than `i` bits.
unsafe fn in_use(bits: usize, i: usize) -> bool {
    let elsewhere: usize = at(bits, 0x10);
    let words = if elsewhere != 0 { elsewhere } else { bits };
    at::<u32>(words, 4 * (i / 32)) >> (i % 32) & 1 == 1
}

/// The places of the entries of the set or map at `addr`, each `size` bytes.
///
/// # Safety
/// `addr` must be a set or a map of the engine's.
unsafe fn entries(addr: usize, size: usize) -> Vec<usize> {
    let all: Array = at(addr, 0);
    (0..all.count.max(0) as usize).filter(|i| in_use(addr + 0x10, *i)).take(MOST).map(|i| all.data + size * i).collect()
}

/// One value of `field`'s kind at `addr`.
///
/// # Safety
/// `addr` must hold such a value, live; on the main thread.
unsafe fn one(field: &Field, addr: usize, depth: usize) -> Value {
    match &field.kind {
        Kind::Bool(byte, mask) => (at::<u8>(addr, usize::from(*byte)) & mask != 0).into(),
        Kind::Int(size, signed) => integer(addr, *size, *signed).into(),
        Kind::Float => f64::from(at::<f32>(addr, 0)).into(),
        Kind::Double => at::<f64>(addr, 0).into(),
        Kind::Enum(size, of) => {
            let number = integer(addr, *size, false);
            fields::enum_names(*of).into_iter().find(|(_, n)| *n == number).map_or(number.into(), |(name, _)| name.into())
        }
        Kind::Name => at::<Name>(addr, 0).text().into(),
        Kind::Str => string(addr).into(),
        Kind::Text => text(addr).into(),
        Kind::Object => Object::new(at(addr, 0)).filter(|o| !o.gone()).map_or(Value::Null, object),
        Kind::Weak => weak(addr).map_or(Value::Null, object),
        Kind::Soft => {
            // (A weak reference, then the path: the package's name, the asset's, and what is inside it.)
            let (package, asset): (Name, Name) = (at(addr, 0x10), at(addr, 0x18));
            match package.index {
                0 => Value::Null,
                _ => format!("{}.{}", package.text(), asset.text()).into(),
            }
        }
        Kind::Struct(of) if depth < DEPTH => structure(*of, addr, depth + 1),
        Kind::Array(inner) if depth < DEPTH => {
            let all: Array = at(addr, 0);
            (0..(all.count.max(0) as usize).min(MOST)).map(|i| value(inner, all.data + inner.size * i, depth + 1)).collect::<Vec<_>>().into()
        }
        Kind::Set(inner, size) if depth < DEPTH => entries(addr, *size).into_iter().map(|e| value(inner, e, depth + 1)).collect::<Vec<_>>().into(),
        Kind::Map(key, held, size) if depth < DEPTH => {
            // (Pairs, not an object: a key may be a structure.)
            entries(addr, *size).into_iter().map(|e| json!([value(key, e, depth + 1), value(held, e + held.place, depth + 1)])).collect::<Vec<_>>().into()
        }
        _ => Value::Null,
    }
}

/// The object a weak reference at `addr` names, if it is still there: its place among the objects and its serial number.
///
/// # Safety
/// `addr` must be an `FWeakObjectPtr`.
unsafe fn weak(addr: usize) -> Option<Object> {
    let (index, serial): (i32, i32) = (at(addr, 0), at(addr, 4));
    let known = symbols::get()?;
    let object = objects::nth(index).filter(|_| serial != 0)?;
    let chunk: usize = at(at(known.objects, 0x10), 8 * (index as usize >> 16));
    let held: i32 = at(chunk, 0x18 * (index as usize & 0xffff) + 0x10);
    (held == serial && !object.gone()).then_some(object)
}

/// The value of `field` at `addr`: one, or a row of them.
///
/// # Safety
/// As [`one`].
unsafe fn value(field: &Field, addr: usize, depth: usize) -> Value {
    match field.row {
        1 => one(field, addr, depth),
        n => (0..n).map(|i| one(field, addr + field.size * i, depth)).collect::<Vec<_>>().into(),
    }
}

/// The structure of type `of` at `addr`.
///
/// # Safety
/// As [`one`].
unsafe fn structure(of: Object, addr: usize, depth: usize) -> Value {
    Value::Object(fields::all(of).iter().map(|f| (f.name.clone(), value(f, addr + f.place, depth))).collect())
}

/// The value of `field` within the structure at `base`.
///
/// # Safety
/// `base` must be a live structure that has that field; on the main thread.
pub unsafe fn field(field: &Field, base: usize) -> Value {
    value(field, base + field.place, 0)
}

/// The value at the end of `path` from `from`: names of properties with dots between them, through objects and
/// structures (`CharacterMovement.MaxWalkSpeed`), `[n]` for an item of a row. Empty: the object itself. A path that ends
/// early (nothing there) is null; a name no such thing has is an error.
pub fn path(from: Object, path: &str) -> Result<Value, String> {
    let (mut of, mut base, mut steps) = (from.class(), from.0, path.split('.').filter(|s| !s.is_empty()).peekable());
    if steps.peek().is_none() {
        return Ok(object(from));
    }
    while let Some(step) = steps.next() {
        let (name, item) = match step.strip_suffix(']').and_then(|s| s.split_once('[')) {
            Some((name, n)) => (name, Some(n.parse::<usize>().map_err(|_| format!("not a number in {step}"))?)),
            None => (step, None),
        };
        let all = fields::all(of);
        let found = all.iter().find(|f| f.name.eq_ignore_ascii_case(name)).ok_or_else(|| format!("{} has no {name}", of.name().text()))?;
        // SAFETY: `base` is a live object or a structure within one, described by `of`.
        unsafe {
            let mut place = base + found.place;
            let mut held = found.clone();
            if let Some(i) = item {
                (place, held) = match found.kind.clone() {
                    Kind::Array(inner) => {
                        let items: Array = at(place, 0);
                        if i >= items.count.max(0) as usize {
                            return Ok(Value::Null);
                        }
                        (items.data + inner.size * i, *inner)
                    }
                    _ if i < found.row => (place + found.size * i, Field { row: 1, ..held }),
                    _ => return Ok(Value::Null),
                };
            }
            if steps.peek().is_none() {
                return Ok(value(&held, place, 0));
            }
            (of, base) = match &held.kind {
                Kind::Struct(inner) => (*inner, place),
                Kind::Object | Kind::Weak => {
                    let next = if held.kind == Kind::Weak { weak(place) } else { Object::new(at(place, 0)).filter(|o| !o.gone()) };
                    match next {
                        Some(o) => (o.class(), o.0),
                        None => return Ok(Value::Null),
                    }
                }
                _ => return Err(format!("{name} holds nothing with a name")),
            };
        }
    }
    Ok(Value::Null)
}

/// What a class (or structure) and its bases have: for people (`palbot inspect`).
pub fn describe(of: Object) -> Value {
    let mut levels = Vec::new();
    let mut next = Some(of);
    while let Some(class) = next {
        let properties: Map<String, Value> = fields::own(class).iter().map(|f| (f.name.clone(), f.told().into())).collect();
        let functions: Map<String, Value> =
            if class.class().name().text().ends_with("Class") { fields::functions(class).into_iter().map(|f| (f.name().text(), super::call::signature(f).into())).collect() } else { Map::new() };
        levels.push(json!({ "class": class.name().text(), "properties": properties, "functions": functions }));
        next = fields::base(class);
    }
    levels.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read_by_their_size() {
        let bytes = [0xffu8, 0xff, 0xff, 0xff, 0, 0, 0, 0];
        let addr = bytes.as_ptr() as usize;
        // SAFETY: eight bytes of the test's own.
        unsafe {
            assert_eq!(integer(addr, 1, true), -1);
            assert_eq!(integer(addr, 1, false), 255);
            assert_eq!(integer(addr, 4, true), -1);
            assert_eq!(integer(addr, 8, true), 0xffff_ffff);
        }
    }

    #[test]
    fn entries_in_use_are_told_by_their_bits() {
        // Four words in place, no memory elsewhere, then the number of bits.
        let bits: [u32; 8] = [0b101, 0, 0, 0, 0, 0, 3, 128];
        let addr = bits.as_ptr() as usize;
        // SAFETY: a bit array of the test's own.
        unsafe { assert!(in_use(addr, 0) && !in_use(addr, 1) && in_use(addr, 2)) };
    }

    #[test]
    fn a_string_ends_before_its_nul() {
        let wide = crate::ue::names::wide("Pal");
        let array = Array { data: wide.as_ptr() as usize, count: wide.len() as i32, room: wide.len() as i32 };
        // SAFETY: a string of the test's own, laid out as the engine's.
        unsafe { assert_eq!(string(&raw const array as usize), "Pal") };
    }
}
