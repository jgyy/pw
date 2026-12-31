//! The engine's objects: found by class, told apart by a reference that is checked before each use.
//!
//! The bot holds on to objects between its requests, and the engine may have let go of one meanwhile. A [`Ref`] names an
//! object by its place in the engine's array of objects, its address and its name: only while all three still agree is it
//! the same object.

use std::collections::HashMap;
use std::sync::Mutex;

use super::names::{wide, Name};
use super::{at, symbols};

/// `UObjectBase`: its flags, its place among the objects, its class, its name.
const FLAGS: usize = 0x8;
/// See [`FLAGS`].
const INDEX: usize = 0xc;
/// See [`FLAGS`].
const CLASS: usize = 0x10;
/// See [`FLAGS`].
const NAME: usize = 0x18;
/// `UStruct`: the chain of its bases and how many they are (less one).
const BASES: usize = 0x30;
/// See [`BASES`].
const BASES_COUNT: usize = 0x38;
/// `UClass::ClassDefaultObject`.
const DEFAULT_OBJECT: usize = 0x110;
/// `FUObjectArray`: its table of chunks and the number of its objects.
const CHUNKS: usize = 0x10;
/// See [`CHUNKS`].
const COUNT: usize = 0x24;
/// The size of an entry of the array.
const ENTRY: usize = 0x18;
/// Objects that are not live ones: class defaults (`0x10`), archetypes (`0x20`), those being destroyed (`0x8000`,
/// `0x10000`), garbage (`0x2000_0000`, `0x4000_0000`).
const NOT_LIVE: u32 = 0x10 | 0x20 | 0x8000 | 0x1_0000 | 0x2000_0000 | 0x4000_0000;
/// Objects that are gone or going (as above, without the class defaults).
const GONE: u32 = 0x8000 | 0x1_0000 | 0x2000_0000 | 0x4000_0000;

/// An object of the engine's (its address: never null).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Object(pub usize);

/// A `TArray` of the engine's.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct Array {
    /// where its items are
    pub data: usize,
    /// how many they are
    pub count: i32,
    /// how many it has room for
    pub room: i32,
}

/// The classes found by name so far.
static CLASSES: Mutex<Option<HashMap<String, Ref>>> = Mutex::new(None);

impl Object {
    /// The object at `addr` (None for null).
    pub fn new(addr: usize) -> Option<Object> {
        (addr != 0).then_some(Object(addr))
    }

    /// Its flags.
    fn flags(self) -> u32 {
        // SAFETY: a live object of the engine's.
        unsafe { at(self.0, FLAGS) }
    }

    /// Whether the engine is done with it.
    pub fn gone(self) -> bool {
        self.flags() & GONE != 0
    }

    /// Its class.
    pub fn class(self) -> Object {
        // SAFETY: a live object of the engine's always has a class.
        Object(unsafe { at(self.0, CLASS) })
    }

    /// Its name.
    pub fn name(self) -> Name {
        // SAFETY: a live object of the engine's.
        unsafe { at(self.0, NAME) }
    }

    /// Whether it is of `class` or of one derived from it.
    pub fn is(self, class: Object) -> bool {
        self.class().derives_from(class)
    }

    /// Whether this class (or structure) is `base` or derives from it: `base`'s own link stands in this one's chain of bases.
    pub fn derives_from(self, base: Object) -> bool {
        // SAFETY: both are structures of the engine's; the chain has one more entry than it says.
        unsafe {
            let (mine, theirs): (i32, i32) = (at(self.0, BASES_COUNT), at(base.0, BASES_COUNT));
            theirs <= mine && at::<usize>(at(self.0, BASES), 8 * theirs as usize) == base.0 + BASES
        }
    }

    /// The object of this class its functions without an owner are called on.
    pub fn default_object(self) -> Option<Object> {
        // SAFETY: called on classes alone.
        Object::new(unsafe { at(self.0, DEFAULT_OBJECT) })
    }

    /// What the bot is given to name it by.
    pub fn reference(self) -> Ref {
        // SAFETY: a live object of the engine's.
        Ref { index: unsafe { at(self.0, INDEX) }, addr: self.0, name: self.name().index }
    }
}

/// An object as the bot names it: `index.address.name`, checked before use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ref {
    /// its place in the engine's array
    index: i32,
    /// its address
    addr: usize,
    /// its name's place in the pool
    name: u32,
}

impl Ref {
    /// Reads `index.address.name`.
    pub fn parse(text: &str) -> Option<Ref> {
        let mut parts = text.split('.');
        let one = Ref { index: parts.next()?.parse().ok()?, addr: usize::from_str_radix(parts.next()?, 16).ok()?, name: parts.next()?.parse().ok()? };
        parts.next().is_none().then_some(one)
    }

    /// The object, if it is still there.
    pub fn object(self) -> Option<Object> {
        let object = nth(self.index)?;
        (object.0 == self.addr && object.name().index == self.name && !object.gone()).then_some(object)
    }
}

impl std::fmt::Display for Ref {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}.{:x}.{}", self.index, self.addr, self.name)
    }
}

/// How many places the engine's array of objects has in use.
pub fn count() -> i32 {
    // SAFETY: the array is the engine's own.
    symbols::get().map_or(0, |known| unsafe { at(known.objects, COUNT) })
}

/// The object at `index` of the engine's array.
pub fn nth(index: i32) -> Option<Object> {
    let known = symbols::get()?;
    if index < 0 || index >= count() {
        return None;
    }
    // SAFETY: inside the array, whose chunks hold 65,536 entries each.
    unsafe {
        let chunk: usize = at(at(known.objects, CHUNKS), 8 * (index as usize >> 16));
        Object::new(at(chunk, ENTRY * (index as usize & 0xffff)))
    }
}

/// The world being played.
pub fn world() -> Option<Object> {
    // SAFETY: the engine's own variable.
    symbols::get().and_then(|known| Object::new(unsafe { at(known.world, 0) }))
}

/// The first object named `text` of the class of classes (`only_classes`), or of any.
fn first(text: &str, only_classes: bool) -> Option<Object> {
    let known = symbols::get()?;
    let wide = wide(text);
    // SAFETY: each function is called with its own signature, on the main thread.
    unsafe {
        let class_class: unsafe extern "C" fn() -> usize = std::mem::transmute(known.class_class);
        let find: unsafe extern "C" fn(usize, *const u16, u32, u32, *const u16) -> usize = std::mem::transmute(known.find_first);
        Object::new(find(if only_classes { class_class() } else { 0 }, wide.as_ptr(), 0, 0, std::ptr::null()))
    }
}

/// The class named `name` (`PalPlayerController`, `BP_PlayerCharacter_C`), without the `U` or `A` of its C++ name.
pub fn class(name: &str) -> Option<Object> {
    let mut known = CLASSES.lock().ok()?;
    let known = known.get_or_insert_with(HashMap::new);
    if let Some(class) = known.get(name).and_then(|r| r.object()) {
        return Some(class);
    }
    let class = first(name, true)?;
    known.insert(name.to_string(), class.reference());
    Some(class)
}

/// Any object named `name` (a structure, an enumeration, an asset in memory).
pub fn named(name: &str) -> Option<Object> {
    first(name, false)
}

/// The live objects of `class` and of those derived from it.
pub fn of_class(class: Object) -> Vec<Object> {
    let Some(known) = symbols::get() else { return Vec::new() };
    let mut found = Array::default();
    // SAFETY: the function's own signature, given an empty array of the engine's, which it fills; the array's memory is the
    // engine's allocator's and is given back to it below.
    unsafe {
        let get: unsafe extern "C" fn(usize, *mut Array, bool, u32, u32) = std::mem::transmute(known.objects_of_class);
        get(class.0, &mut found, true, NOT_LIVE, 0);
        let all = (0..found.count.max(0) as usize).filter_map(|i| Object::new(at(found.data, 8 * i))).filter(|o| o.flags() & NOT_LIVE == 0).collect();
        super::call::free(found.data);
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reference_reads_back() {
        let one = Ref { index: 12, addr: 0x1_2345_6780, name: 99 };
        assert_eq!(one.to_string(), "12.123456780.99");
        assert_eq!(Ref::parse(&one.to_string()), Some(one));
        assert!(Ref::parse("12.zz.1").is_none() && Ref::parse("1.2").is_none() && Ref::parse("1.2.3.4").is_none());
        assert!(one.object().is_none(), "there is no engine here");
    }
}
