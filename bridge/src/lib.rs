#![deny(warnings)]
#![deny(missing_docs)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::missing_docs_in_private_items)]
//! The in-game half of `palbot`: a library inserted into the macOS build of Palworld (`DYLD_INSERT_LIBRARIES`).
//!
//! It makes no decisions. It lets the bot (the Rust program in `../src`) see the game and act in it, through a small
//! HTTP server on `127.0.0.1` (port 15542 unless `PALBOT_PORT` says otherwise):
//!
//! - `mac`: how the library gets a foot in the game: the executable's symbol table (it is not stripped), and the one
//!   hook there is, the engine's tick in the virtual table of the game's engine class;
//! - `ue`: Unreal's own reflection: objects are found by class, their properties read by name, their functions called
//!   by name;
//! - `ask`: what the bot can ask for: objects, values and functions, the shown widgets, and the player's keys;
//! - `jobs` hands each request to the game's main thread, `server` answers it.
//!
//! There is no way through it to write a property, and it refuses the functions the game keeps for its developers
//! (`ue::call::refused`): what the bot does, the game's own rules allow.

pub(crate) mod ask;
pub(crate) mod jobs;
pub(crate) mod log;
pub(crate) mod mac;
pub(crate) mod server;
pub(crate) mod ue;

/// The name of the game's executable.
const GAME: &str = "Palworld";

/// Whether this process is the game (the crash reporter it starts inherits the library but leaves it idle).
pub(crate) fn is_game() -> bool {
    std::env::current_exe().is_ok_and(|p| p.file_name().is_some_and(|n| n == GAME))
}

/// Runs `f`, turning a panic into `fallback` (a panic must never unwind into the game's C++ frames).
pub(crate) fn guard<T>(what: &str, fallback: T, f: impl FnOnce() -> T) -> T {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(v) => v,
        Err(e) => {
            let msg = e.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| e.downcast_ref::<String>().cloned()).unwrap_or_default();
            crate::log!("panic in {what}: {msg}");
            fallback
        }
    }
}
