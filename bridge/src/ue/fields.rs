//! What a class, a structure or a function is made of: its properties, by name, each with its type and its place.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::at;
use super::names::Name;
use super::objects::Object;

/// `UStruct`: its base, its functions, its properties, the size of what it describes.
const SUPER: usize = 0x40;
/// See [`SUPER`].
const CHILDREN: usize = 0x48;
/// See [`SUPER`].
const PROPERTIES: usize = 0x50;
/// See [`SUPER`].
const SIZE: usize = 0x58;
/// `UField::Next`: the function after this one.
const NEXT_CHILD: usize = 0x28;
/// `UFunction::FunctionFlags`.
const FUNCTION_FLAGS: usize = 0xb0;
/// `FField`: its class, the next one, its name.
const FIELD_CLASS: usize = 0x8;
/// See [`FIELD_CLASS`].
const FIELD_NEXT: usize = 0x20;
/// See [`FIELD_CLASS`].
const FIELD_NAME: usize = 0x28;
/// `FProperty`: how many there are in a row, the size of one, its flags, its place in the structure.
const ROW: usize = 0x34;
/// See [`ROW`].
const ITEM_SIZE: usize = 0x38;
/// See [`ROW`].
const FLAGS: usize = 0x40;
/// See [`ROW`].
const PLACE: usize = 0x4c;
/// The first word a derived property adds: what it holds (a class, a structure, an inner property).
const FIRST: usize = 0x78;
/// The second such word.
const SECOND: usize = 0x80;
/// `UEnum::Names`: pairs of a name and its number.
const ENUM_NAMES: usize = 0x48;

/// `CPF_Parm`: a parameter of a function.
const PARAMETER: u64 = 0x80;
/// `CPF_OutParm`: one the function fills in.
const OUT: u64 = 0x100;
/// `CPF_ReturnParm`: what it answers.
const RETURN: u64 = 0x400;

/// What a property holds.
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// a truth value: the byte it is in, and the bit of it (all ones: the whole byte)
    Bool(u8, u8),
    /// a whole number: its size in bytes, and whether it can be negative
    Int(usize, bool),
    /// a fraction of 4 bytes
    Float,
    /// a fraction of 8 bytes
    Double,
    /// a number with names: its size, and the enumeration
    Enum(usize, Object),
    /// a name
    Name,
    /// a string
    Str,
    /// a text shown to the player
    Text,
    /// an object, or a class
    Object,
    /// an object that may be gone
    Weak,
    /// an object that may not be loaded: its path
    Soft,
    /// a structure
    Struct(Object),
    /// a row of values of any length
    Array(Box<Field>),
    /// a set of values, and the size of an entry
    Set(Box<Field>, usize),
    /// pairs of values: the key, the value, and the size of an entry
    Map(Box<Field>, Box<Field>, usize),
    /// anything else (delegates ...), by the name of its type
    Other(String),
}

/// A property of a structure or a parameter of a function.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// its name
    pub name: String,
    /// where it is, from the start of the structure
    pub place: usize,
    /// the size of one of its values
    pub size: usize,
    /// how many values there are in a row
    pub row: usize,
    /// its flags
    pub flags: u64,
    /// what it holds
    pub kind: Kind,
}

impl Field {
    /// Reads the property at `addr`.
    ///
    /// # Safety
    /// `addr` must be an `FProperty` of the engine's.
    unsafe fn read(addr: usize) -> Field {
        let size: i32 = at(addr, ITEM_SIZE);
        let size = size.max(0) as usize;
        let kind_name = at::<Name>(at(addr, FIELD_CLASS), 0).text();
        let object = |offset| Object::new(at(addr, offset));
        let other = || Kind::Other(kind_name.clone());
        let kind = match kind_name.as_str() {
            "BoolProperty" => Kind::Bool(at(addr, FIRST + 1), at(addr, FIRST + 3)),
            "Int8Property" | "Int16Property" | "IntProperty" | "Int64Property" => Kind::Int(size, true),
            "UInt16Property" | "UInt32Property" | "UInt64Property" => Kind::Int(size, false),
            "ByteProperty" => object(FIRST).map_or(Kind::Int(1, false), |e| Kind::Enum(1, e)),
            "EnumProperty" => object(SECOND).map_or_else(other, |e| Kind::Enum(size, e)),
            "FloatProperty" => Kind::Float,
            "DoubleProperty" => Kind::Double,
            "NameProperty" => Kind::Name,
            "StrProperty" => Kind::Str,
            "TextProperty" => Kind::Text,
            "ObjectProperty" | "ObjectPtrProperty" | "ClassProperty" | "ClassPtrProperty" | "InterfaceProperty" => Kind::Object,
            "WeakObjectProperty" => Kind::Weak,
            "SoftObjectProperty" | "SoftClassProperty" => Kind::Soft,
            "StructProperty" => object(FIRST).map_or_else(other, Kind::Struct),
            "ArrayProperty" => Kind::Array(Box::new(Field::read(at(addr, FIRST)))),
            "SetProperty" => Kind::Set(Box::new(Field::read(at(addr, FIRST))), at::<i32>(addr, 0x90).max(0) as usize),
            "MapProperty" => {
                let (key, mut value) = (Field::read(at(addr, FIRST)), Field::read(at(addr, SECOND)));
                value.place = at::<i32>(addr, 0x88).max(0) as usize;
                Kind::Map(Box::new(key), Box::new(value), at::<i32>(addr, 0x9c).max(0) as usize)
            }
            _ => other(),
        };
        let (place, row): (i32, i32) = (at(addr, PLACE), at(addr, ROW));
        Field { name: at::<Name>(addr, FIELD_NAME).text(), place: place.max(0) as usize, size, row: row.max(1) as usize, flags: at(addr, FLAGS), kind }
    }

    /// A field of `kind` at the start of its structure.
    #[cfg(test)]
    pub fn test(kind: Kind, size: usize) -> Field {
        Field { name: "F".into(), place: 0, size, row: 1, flags: 0, kind }
    }

    /// Whether it is what a function answers.
    pub fn is_return(&self) -> bool {
        self.flags & RETURN != 0
    }

    /// Whether a function fills it in (its answer is one such).
    pub fn is_out(&self) -> bool {
        self.flags & (OUT | RETURN) != 0
    }

    /// Whether it is a function's parameter (and not a variable of its own).
    pub fn is_parameter(&self) -> bool {
        self.flags & PARAMETER != 0
    }

    /// Its type in a word or two, for people.
    pub fn told(&self) -> String {
        let of = |o: &Object| o.name().text();
        let one = match &self.kind {
            Kind::Bool(..) => "bool".into(),
            Kind::Int(size, signed) => format!("{}{}", if *signed { "int" } else { "uint" }, size * 8),
            Kind::Float => "float".into(),
            Kind::Double => "double".into(),
            Kind::Enum(_, e) => of(e),
            Kind::Name => "name".into(),
            Kind::Str => "string".into(),
            Kind::Text => "text".into(),
            Kind::Object => "object".into(),
            Kind::Weak => "weak object".into(),
            Kind::Soft => "soft object".into(),
            Kind::Struct(s) => of(s),
            Kind::Array(inner) => format!("[{}]", inner.told()),
            Kind::Set(inner, _) => format!("{{{}}}", inner.told()),
            Kind::Map(key, value, _) => format!("{{{}: {}}}", key.told(), value.told()),
            Kind::Other(name) => name.clone(),
        };
        if self.row > 1 {
            format!("{one} x{}", self.row)
        } else {
            one
        }
    }
}

/// The fields of a structure, its bases' too.
pub type Fields = Arc<Vec<Field>>;

/// The fields read so far, by the structure's address and its name.
static READ: Mutex<Option<HashMap<(usize, Name), Fields>>> = Mutex::new(None);

/// The base of a class or structure.
pub fn base(of: Object) -> Option<Object> {
    // SAFETY: called on classes, structures and functions alone.
    Object::new(unsafe { at(of.0, SUPER) })
}

/// The properties a class or structure adds to its base's, or a function's parameters and variables.
pub fn own(of: Object) -> Vec<Field> {
    let mut fields = Vec::new();
    // SAFETY: called on classes, structures and functions alone, whose properties are a linked list.
    unsafe {
        let mut next: usize = at(of.0, PROPERTIES);
        while next != 0 {
            fields.push(Field::read(next));
            next = at(next, FIELD_NEXT);
        }
    }
    fields
}

/// Every property of a class or structure: its own first, then its base's.
pub fn all(of: Object) -> Fields {
    let key = (of.0, of.name());
    if let Some(known) = READ.lock().ok().and_then(|r| r.as_ref().and_then(|r| r.get(&key).cloned())) {
        return known;
    }
    let mut fields = own(of);
    let mut up = base(of);
    while let Some(one) = up {
        fields.extend(own(one));
        up = base(one);
    }
    let fields = Arc::new(fields);
    if let Ok(mut read) = READ.lock() {
        read.get_or_insert_with(HashMap::new).insert(key, fields.clone());
    }
    fields
}

/// The size of what a class, structure or function describes.
pub fn size(of: Object) -> usize {
    // SAFETY: called on classes, structures and functions alone.
    unsafe { at::<i32>(of.0, SIZE) }.max(0) as usize
}

/// The functions a class adds to its base's.
pub fn functions(of: Object) -> Vec<Object> {
    let mut all = Vec::new();
    // SAFETY: called on classes alone, whose functions are a linked list.
    unsafe {
        let mut next = Object::new(at(of.0, CHILDREN));
        while let Some(one) = next {
            all.push(one);
            next = Object::new(at(one.0, NEXT_CHILD));
        }
    }
    all
}

/// A function's flags.
pub fn function_flags(of: Object) -> u32 {
    // SAFETY: called on functions alone.
    unsafe { at(of.0, FUNCTION_FLAGS) }
}

/// The names of an enumeration's numbers, without the enumeration's own name before them.
pub fn enum_names(of: Object) -> Vec<(String, i64)> {
    // SAFETY: called on enumerations alone: an array of a name (8 bytes) and a number (8 bytes) each.
    unsafe {
        let (data, count): (usize, i32) = (at(of.0, ENUM_NAMES), at(of.0, ENUM_NAMES + 8));
        (0..count.max(0) as usize)
            .map(|i| {
                let text = at::<Name>(data, 16 * i).text();
                (text.rsplit("::").next().unwrap_or(&text).to_string(), at(data, 16 * i + 8))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A field that holds `kind`.
    fn field(kind: Kind, flags: u64) -> Field {
        Field { name: "F".into(), place: 0, size: 4, row: 1, flags, kind }
    }

    #[test]
    fn a_type_is_told_in_a_word() {
        assert_eq!(field(Kind::Int(4, true), 0).told(), "int32");
        assert_eq!(field(Kind::Array(Box::new(field(Kind::Str, 0))), 0).told(), "[string]");
        assert_eq!(Field { row: 3, ..field(Kind::Bool(0, 1), 0) }.told(), "bool x3");
    }

    #[test]
    fn a_parameter_is_told_by_its_flags() {
        assert!(field(Kind::Float, PARAMETER | OUT | RETURN).is_return());
        assert!(field(Kind::Float, PARAMETER | OUT).is_out() && !field(Kind::Float, PARAMETER).is_out());
        assert!(!field(Kind::Float, 0).is_parameter());
    }
}
