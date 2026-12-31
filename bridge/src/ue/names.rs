//! The engine's names (`FName`): a number for each distinct text, the texts in a pool of blocks.

use std::collections::HashMap;
use std::sync::Mutex;

use super::{at, symbols};

/// Where the pool's table of blocks begins.
const BLOCKS: usize = 0xd0;
/// `FNAME_Find`: do not add a name that is not there.
const FIND: u32 = 0;
/// `FNAME_Add`: add it.
const ADD: u32 = 1;

/// An `FName`: the text's place in the pool, and the number after it (0: none, else one more than what is shown).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Name {
    /// the text's place in the pool
    pub index: u32,
    /// the number after the text, plus one
    pub number: u32,
}

/// The texts read so far (a name never changes its text).
static READ: Mutex<Option<HashMap<u32, String>>> = Mutex::new(None);

impl Name {
    /// The name's text, as the engine shows it (`BP_Player_C`, `Pal_12`).
    pub fn text(self) -> String {
        let base = base(self.index);
        match self.number {
            0 => base,
            n => format!("{base}_{}", n - 1),
        }
    }

    /// The name as one word, the way the engine's functions take it.
    pub fn word(self) -> u64 {
        u64::from(self.index) | u64::from(self.number) << 32
    }

    /// The name for `text`: added to the engine's names when `add`, else `None`'s when it is not one of them.
    pub fn of(text: &str, add: bool) -> Name {
        let Some(known) = symbols::get() else { return Name::default() };
        let wide = wide(text);
        let mut name = Name::default();
        // SAFETY: the constructor's own signature, given room for a name and a string that ends in a NUL.
        unsafe {
            let make: unsafe extern "C" fn(*mut Name, *const u16, u32) = std::mem::transmute(known.name_from);
            make(&mut name, wide.as_ptr(), if add { ADD } else { FIND });
        }
        name
    }
}

/// `text` in UTF-16 with a NUL at its end, as the engine takes strings.
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The text at `index` of the pool, without the number.
fn base(index: u32) -> String {
    let Ok(mut read) = READ.lock() else { return String::new() };
    let read = read.get_or_insert_with(HashMap::new);
    if let Some(text) = read.get(&index) {
        return text.clone();
    }
    let Some(known) = symbols::get() else { return String::new() };
    // SAFETY: the pool is the engine's own, and a name's index always points at an entry of it: two bytes (the length above
    // six bits, whether it is wide in the lowest), then the text.
    let text = unsafe {
        let block: usize = at(known.names, BLOCKS + 8 * (index >> 16) as usize);
        if block == 0 {
            return String::new();
        }
        let entry = block + 2 * (index & 0xffff) as usize;
        let header: u16 = at(entry, 0);
        let length = usize::from(header >> 6);
        match header & 1 {
            0 => String::from_utf8_lossy(std::slice::from_raw_parts((entry + 2) as *const u8, length)).into_owned(),
            _ => String::from_utf16_lossy(&(0..length).map(|i| at::<u16>(entry, 2 + 2 * i)).collect::<Vec<_>>()),
        }
    };
    read.insert(index, text.clone());
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_one_word_and_a_string_ends_in_nul() {
        assert_eq!(Name { index: 5, number: 2 }.word(), 0x2_0000_0005);
        assert_eq!(wide("ab"), [97, 98, 0]);
        assert_eq!(std::mem::size_of::<Name>(), 8);
    }
}
