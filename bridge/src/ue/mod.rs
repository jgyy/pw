//! Unreal Engine's reflection, read and used from inside the game: the engine describes every class, property and
//! function of the game's by name, and that description is all the bridge needs.
//!
//! - `symbols`: the few engine functions and variables used, found by name in the executable;
//! - `names`, `objects`: the engine's names and its objects, each handed out with a [`objects::Ref`] that is checked before use;
//! - `fields`: what a class or structure is made of; `read` and `write`: its values to JSON and back;
//! - `call`: a function called by name.
//!
//! The layouts (offsets) are those of UE 5.1 as Apple's compiler lays them out, which packs a derived class's first
//! members into its base's padding: `FProperty` begins 4 bytes sooner than on Windows. Each was read off the game's own
//! code (version 1.1.1).
//!
//! Everything here runs on the game's main thread, between two ticks of the engine, where no object goes away.

pub mod call;
pub mod fields;
pub mod names;
pub mod objects;
pub mod read;
pub mod symbols;
pub mod write;

/// Reads a value of plain data at `addr + offset`.
///
/// # Safety
/// The place must lie in live memory of the engine's and hold a `T`.
pub unsafe fn at<T: Copy>(addr: usize, offset: usize) -> T {
    std::ptr::read_unaligned((addr + offset) as *const T)
}
