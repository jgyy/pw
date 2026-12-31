//! JSON as the engine's values: what a function's parameters are filled with.
//!
//! Memory a value needs (a string's letters, a row's items) is the engine's allocator's, so that the engine may keep,
//! grow or free it as its own.

use serde_json::Value;

use super::call::allocate;
use super::fields::{self, Field, Kind};
use super::names::{wide, Name};
use super::objects::{self, Array, Object, Ref};
use super::symbols;

/// Writes a value of plain data at `addr`.
///
/// # Safety
/// `addr` must be writable memory with room for a `T`.
unsafe fn put<T>(addr: usize, value: T) {
    std::ptr::write_unaligned(addr as *mut T, value);
}

/// The object a value names: `{ref}` or the reference itself, `class:NAME`, `default:NAME` (the object of a class its
/// functions without an owner are called on), `first:NAME` (the first live object of a class), `named:NAME`, or `world`.
pub fn object(value: &Value) -> Result<Object, String> {
    let text = value.as_str().or_else(|| value.get("ref").and_then(Value::as_str)).ok_or_else(|| format!("not an object: {value}"))?;
    let class = |name: &str| objects::class(name).ok_or_else(|| format!("no class {name}"));
    match text.split_once(':') {
        Some(("class", name)) => class(name),
        Some(("default", name)) => class(name)?.default_object().ok_or_else(|| format!("{name} has no default object")),
        Some(("first", name)) => objects::of_class(class(name)?).into_iter().next().ok_or_else(|| format!("there is no {name}")),
        Some(("named", name)) => objects::named(name).ok_or_else(|| format!("nothing is named {name}")),
        _ if text == "world" => objects::world().ok_or_else(|| "there is no world".to_string()),
        _ => Ref::parse(text).ok_or_else(|| format!("not a reference: {text}"))?.object().ok_or_else(|| format!("gone: {text}")),
    }
}

/// Puts a string at `addr` (an `FString`).
///
/// # Safety
/// `addr` must be zeroed memory with room for one; on the main thread.
pub unsafe fn string(addr: usize, text: &str) {
    if text.is_empty() {
        return;
    }
    let letters = wide(text);
    let data = allocate(2 * letters.len());
    std::ptr::copy_nonoverlapping(letters.as_ptr(), data as *mut u16, letters.len());
    put(addr, Array { data, count: letters.len() as i32, room: letters.len() as i32 });
}

/// Puts `value` at `addr`, as `field` holds it; what is null is left as it is.
///
/// # Safety
/// `addr` must be memory with room for the field's values, initialised as the engine does; on the main thread.
pub unsafe fn field(field: &Field, addr: usize, value: &Value) -> Result<(), String> {
    if value.is_null() {
        return Ok(());
    }
    let wrong = || format!("{} takes a {}, not {value}", field.name, field.told());
    match &field.kind {
        Kind::Bool(byte, mask) => {
            let place = (addr + usize::from(*byte)) as *mut u8;
            let on = value.as_bool().ok_or_else(wrong)?;
            *place = if on { *place | (if *mask == 0xff { 1 } else { *mask }) } else { *place & !mask };
        }
        Kind::Int(size, _) => integer(addr, *size, value.as_i64().ok_or_else(wrong)?),
        Kind::Float => put(addr, value.as_f64().ok_or_else(wrong)? as f32),
        Kind::Double => put(addr, value.as_f64().ok_or_else(wrong)?),
        Kind::Enum(size, of) => {
            let number = match value.as_str() {
                Some(name) => fields::enum_names(*of).into_iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, n)| n),
                None => value.as_i64(),
            };
            integer(addr, *size, number.ok_or_else(wrong)?);
        }
        Kind::Name => put(addr, Name::of(value.as_str().ok_or_else(wrong)?, true)),
        Kind::Str => string(addr, value.as_str().ok_or_else(wrong)?),
        Kind::Text => text(addr, value.as_str().ok_or_else(wrong)?),
        Kind::Object => put(addr, object(value)?.0),
        Kind::Struct(of) => {
            for (name, held) in value.as_object().ok_or_else(wrong)? {
                let all = fields::all(*of);
                let inner = all.iter().find(|f| f.name.eq_ignore_ascii_case(name)).ok_or_else(|| format!("{} has no {name}", of.name().text()))?;
                self::field(inner, addr + inner.place, held)?;
            }
        }
        Kind::Array(inner) => {
            let items = value.as_array().ok_or_else(wrong)?;
            if !items.is_empty() {
                let data = allocate(inner.size * items.len());
                put(addr, Array { data, count: items.len() as i32, room: items.len() as i32 });
                for (i, item) in items.iter().enumerate() {
                    self::field(inner, data + inner.size * i, item)?;
                }
            }
        }
        _ => return Err(format!("{} ({}) cannot be given", field.name, field.told())),
    }
    Ok(())
}

/// Puts a whole number of `size` bytes at `addr`.
///
/// # Safety
/// As [`put`].
unsafe fn integer(addr: usize, size: usize, number: i64) {
    match size {
        1 => put(addr, number as u8),
        2 => put(addr, number as u16),
        4 => put(addr, number as u32),
        _ => put(addr, number),
    }
}

/// Puts a text at `addr` (an `FText`).
///
/// # Safety
/// `addr` must be memory with room for one; on the main thread.
unsafe fn text(addr: usize, shown: &str) {
    let Some(known) = symbols::get() else { return };
    let mut from = Array::default();
    string(&raw mut from as usize, shown);
    // (An `FText` is answered through the memory its caller names in `x8`: a structure returned by value, three words here.)
    let make: unsafe extern "C" fn(*const Array) -> [usize; 3] = std::mem::transmute(known.text_from);
    put(addr, make(&from));
    super::call::free(from.data);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A field that holds `kind`.
    fn field_of(kind: Kind, size: usize) -> Field {
        Field::test(kind, size)
    }

    #[test]
    fn plain_values_are_written_as_the_engine_reads_them() {
        let mut room = [0u8; 8];
        let addr = room.as_mut_ptr() as usize;
        // SAFETY: eight bytes of the test's own.
        unsafe {
            field(&field_of(Kind::Float, 4), addr, &1.5.into()).unwrap();
            assert_eq!(super::super::at::<f32>(addr, 0), 1.5);
            field(&field_of(Kind::Int(4, true), 4), addr, &(-2).into()).unwrap();
            assert_eq!(super::super::at::<i32>(addr, 0), -2);
            assert!(field(&field_of(Kind::Int(4, true), 4), addr, &"x".into()).unwrap_err().contains("takes a int32"));
        }
    }

    #[test]
    fn a_bit_is_set_and_cleared_among_its_neighbours() {
        let mut room = [0b1000u8; 1];
        let addr = room.as_mut_ptr() as usize;
        // SAFETY: a byte of the test's own.
        unsafe {
            field(&field_of(Kind::Bool(0, 0b10), 1), addr, &true.into()).unwrap();
            assert_eq!(super::super::at::<u8>(addr, 0), 0b1010);
            field(&field_of(Kind::Bool(0, 0b1000), 1), addr, &false.into()).unwrap();
            assert_eq!(super::super::at::<u8>(addr, 0), 0b10);
        }
    }

    #[test]
    fn what_is_no_object_is_refused() {
        assert!(object(&5.into()).is_err() && object(&"nonsense".into()).is_err() && object(&"class:X".into()).is_err());
    }
}
